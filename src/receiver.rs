//! Background receiver for user interfaces: owns the stick and the audio output, takes
//! commands and reports events.

use std::path::PathBuf;
use std::sync::mpsc::{self, TryRecvError};
use std::thread::{self, JoinHandle, sleep};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::audio::AudioOutput;
use crate::dabplus::{Format, Stats, SuperframeDecoder};
use crate::fic::Ensemble;
use crate::pad::{PadDecoder, Slide};
use crate::collect_ensemble;
use crate::raon::{CHANNELS, Msc, Raon, channel_index};

const LOCK_TIMEOUT: Duration = Duration::from_secs(5);
const SCAN_LOCK_TIMEOUT: Duration = Duration::from_millis(1500);
const LIST_TIMEOUT: Duration = Duration::from_secs(15);
const STATS_INTERVAL: Duration = Duration::from_secs(1);

/// A station found by a scan; enough to tune it again later.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Station {
    pub channel: String,
    pub ensemble: String,
    pub sid: u32,
    pub label: String,
}

/// Settings kept between runs.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub stations: Vec<Station>,
    pub volume: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self { stations: Vec::new(), volume: 1.0 }
    }
}

impl Config {
    fn path() -> Option<PathBuf> {
        Some(dirs::config_dir()?.join("dabstick").join("config.json"))
    }

    /// Loads the saved settings; defaults if there are none or they are unreadable.
    pub fn load() -> Self {
        Self::path()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::path().context("no configuration directory on this system")?;
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(&path, serde_json::to_vec_pretty(self)?)
            .with_context(|| format!("cannot write {}", path.display()))
    }
}

pub enum Command {
    Scan,
    Play(Station),
    Stop,
    /// Linear volume, 1.0 = unchanged.
    Volume(f32),
}

pub enum Event {
    ScanProgress { channel: &'static str, done: usize, found: usize },
    ScanFinished(Vec<Station>),
    Tuning(Station),
    Playing { station: Station, bitrate: u16 },
    Format(Format),
    Text(String),
    Slide(Slide),
    /// Reception counters since the station started, sent about once a second.
    Reception(Stats),
    Stopped,
    Error(String),
}

/// Handle to the receiver thread. Dropping it stops playback and releases the stick.
pub struct Receiver {
    commands: Option<mpsc::Sender<Command>>,
    pub events: mpsc::Receiver<Event>,
    thread: Option<JoinHandle<()>>,
}

impl Receiver {
    /// Starts the thread. `notify` is called after every event, e.g. to request a repaint.
    pub fn spawn(volume: f32, notify: impl Fn() + Send + 'static) -> Self {
        let (command_tx, command_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        let worker = Worker {
            commands: command_rx,
            events: event_tx,
            notify: Box::new(notify),
            tuner: None,
            volume,
        };
        let thread = thread::spawn(move || worker.run());
        Self { commands: Some(command_tx), events: event_rx, thread: Some(thread) }
    }

    pub fn send(&self, command: Command) {
        if let Some(commands) = &self.commands {
            let _ = commands.send(command);
        }
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        self.commands = None; // disconnects the channel, which ends the thread
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Worker {
    commands: mpsc::Receiver<Command>,
    events: mpsc::Sender<Event>,
    notify: Box<dyn Fn() + Send>,
    /// Opened and initialised on first use; dropped after an error so a replug recovers.
    tuner: Option<Raon>,
    volume: f32,
}

/// How a long-running activity ended.
enum Outcome {
    Finished,
    /// Interrupted by a command that still has to be carried out.
    Interrupted(Command),
    /// The user interface is gone.
    Shutdown,
}

impl Worker {
    fn run(mut self) {
        let mut pending = None;
        loop {
            let command = match pending.take() {
                Some(command) => command,
                None => match self.commands.recv() {
                    Ok(command) => command,
                    Err(_) => return,
                },
            };
            let outcome = match command {
                Command::Scan => self.scan(),
                Command::Play(station) => self.play(station),
                Command::Stop => Ok(Outcome::Finished),
                Command::Volume(volume) => {
                    self.volume = volume;
                    Ok(Outcome::Finished)
                }
            };
            match outcome {
                Ok(Outcome::Finished) => {}
                Ok(Outcome::Interrupted(command)) => pending = Some(command),
                Ok(Outcome::Shutdown) => return,
                Err(error) => {
                    self.tuner = None;
                    self.emit(Event::Error(format!("{error:#}")));
                }
            }
        }
    }

    fn emit(&self, event: Event) {
        let _ = self.events.send(event);
        (self.notify)();
    }

    fn open_tuner(&mut self) -> Result<()> {
        if self.tuner.is_none() {
            let tuner = Raon::open()?;
            tuner.init()?;
            self.tuner = Some(tuner);
        }
        Ok(())
    }

    /// Checks for a command that ends the current activity. Volume changes are absorbed.
    fn interruption(&mut self, audio: Option<&AudioOutput>) -> Option<Outcome> {
        loop {
            match self.commands.try_recv() {
                Ok(Command::Volume(volume)) => {
                    self.volume = volume;
                    if let Some(audio) = audio {
                        audio.set_volume(volume);
                    }
                }
                Ok(Command::Stop) => return Some(Outcome::Finished),
                Ok(command) => return Some(Outcome::Interrupted(command)),
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => return Some(Outcome::Shutdown),
            }
        }
    }

    fn scan(&mut self) -> Result<Outcome> {
        self.open_tuner()?;
        let mut stations = Vec::new();
        for (index, channel) in CHANNELS.iter().copied().enumerate() {
            if let Some(outcome) = self.interruption(None) {
                self.emit(Event::Stopped);
                return Ok(outcome);
            }
            self.emit(Event::ScanProgress { channel, done: index, found: stations.len() });
            let tuner = self.tuner.as_ref().unwrap();
            tuner.tune(index)?;
            if !tuner.wait_lock(SCAN_LOCK_TIMEOUT)? {
                continue;
            }
            let ensemble = collect_ensemble(tuner, LIST_TIMEOUT)?;
            stations.extend(ensemble.stations().into_iter().map(|service| Station {
                channel: channel.to_string(),
                ensemble: ensemble.label.clone(),
                sid: service.sid,
                label: service.label.clone(),
            }));
        }
        self.emit(Event::ScanFinished(stations));
        Ok(Outcome::Finished)
    }

    fn play(&mut self, station: Station) -> Result<Outcome> {
        self.open_tuner()?;
        self.emit(Event::Tuning(station.clone()));
        let index = channel_index(&station.channel)
            .with_context(|| format!("unknown channel {}", station.channel))?;
        let tuner = self.tuner.as_ref().unwrap();
        tuner.tune(index)?;
        if !tuner.wait_lock(LOCK_TIMEOUT)? {
            bail!("no signal on channel {}", station.channel);
        }
        let (subch_id, bitrate) = find_subchannel(tuner, station.sid)
            .with_context(|| format!("{} not found on channel {}", station.label, station.channel))?;

        let mut audio = AudioOutput::new()?;
        audio.set_volume(self.volume);
        let mut decoder = SuperframeDecoder::new(bitrate);
        let mut pad = PadDecoder::new();
        let mut announced = None;
        self.emit(Event::Playing { station, bitrate });

        self.tuner.as_ref().unwrap().open_subchannel(subch_id)?;
        let mut last_stats = Instant::now();
        let outcome = loop {
            if let Some(outcome) = self.interruption(Some(&audio)) {
                break Ok(outcome);
            }
            let data = match self.tuner.as_ref().unwrap().read_msc() {
                Ok(Msc::Data(data)) => data,
                Ok(Msc::Empty) => {
                    sleep(Duration::from_millis(20));
                    continue;
                }
                Ok(Msc::Overrun) => {
                    decoder.resync();
                    continue;
                }
                Err(error) => break Err(error),
            };
            for au in decoder.feed(&data) {
                let Some(format) = decoder.format else { continue };
                if announced != Some(format) {
                    announced = Some(format);
                    self.emit(Event::Format(format));
                }
                audio.push(format, &au)?;
                let event = pad.feed(&au);
                if let Some(text) = event.text {
                    self.emit(Event::Text(text));
                }
                if let Some(slide) = event.slide {
                    self.emit(Event::Slide(slide));
                }
            }
            if last_stats.elapsed() >= STATS_INTERVAL {
                last_stats = Instant::now();
                self.emit(Event::Reception(decoder.stats));
            }
        };
        if outcome.is_ok() {
            self.tuner.as_ref().unwrap().close_subchannel(subch_id)?;
        }
        self.emit(Event::Stopped);
        outcome
    }
}

/// Reads station information until the sub-channel of `sid` is known.
fn find_subchannel(tuner: &Raon, sid: u32) -> Result<(u8, u16)> {
    let mut ensemble = Ensemble::default();
    let start = Instant::now();
    while start.elapsed() < LIST_TIMEOUT {
        let fibs = tuner.read_fic()?;
        if fibs.is_empty() {
            sleep(Duration::from_millis(20));
            continue;
        }
        for fib in &fibs {
            ensemble.feed(fib);
        }
        let component = ensemble.services.get(&sid).and_then(|service| service.primary_audio());
        if let Some(component) = component
            && let Some(subchannel) = ensemble.subchannels.get(&component.subch_id)
            && subchannel.bitrate > 0
        {
            return Ok((component.subch_id, subchannel.bitrate));
        }
    }
    bail!("station information did not arrive")
}
