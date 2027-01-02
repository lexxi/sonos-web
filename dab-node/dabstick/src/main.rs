use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};

use dabstick::audio::AudioOutput;
use dabstick::collect_ensemble;
use dabstick::dabplus::SuperframeDecoder;
use dabstick::fic::{ASCTY_DAB_PLUS, Ensemble, Service};
use dabstick::pad::{PadDecoder, Slide};
use dabstick::raon::{CHANNELS, Msc};
use dabstick::tuner::{Driver, Tuner};

const LOCK_TIMEOUT: Duration = Duration::from_secs(5);
const LIST_TIMEOUT: Duration = Duration::from_secs(15);

/// DAB+ radio for the 16C0:05DC "DAB USB Dongle".
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// USB driver backend (highlevel: C2W firmware level 10)
    #[arg(long, global = true, value_enum, default_value = "lowlevel")]
    driver: Driver,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List the stations on one channel
    Stations {
        /// Band III channel, e.g. 5C
        #[arg(short, long, default_value = "5C")]
        channel: String,
    },
    /// Search all Band III channels for stations
    Scan,
    /// Play a station
    Play {
        /// Part of the station name, or its SId in hex
        station: String,
        /// Band III channel, e.g. 5C
        #[arg(short, long, default_value = "5C")]
        channel: String,
        /// Directory for slideshow images
        #[arg(long, default_value = "slides")]
        slides: PathBuf,
        /// Stop after this many seconds
        #[arg(short = 't', long)]
        seconds: Option<f64>,
        /// Decode audio without opening a playback device
        #[arg(long)]
        no_audio: bool,
        /// Write raw S16LE PCM (48000 Hz, stereo) to stdout; diagnostics go to stderr
        #[arg(long, conflicts_with = "no_audio")]
        pcm_stdout: bool,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Stations { channel } => stations(cli.driver, &channel),
        Command::Scan => scan(cli.driver),
        Command::Play { station, channel, slides, seconds, no_audio, pcm_stdout } => {
            play(cli.driver, &station, &channel, &slides, seconds, no_audio, pcm_stdout)
        }
    }
}

fn print_ensemble(channel: &str, ensemble: &Ensemble) {
    let eid = ensemble.eid.map_or("????".to_string(), |eid| format!("{eid:04X}"));
    let label = if ensemble.label.is_empty() { "(no label)" } else { &ensemble.label };
    println!("{}  {label}  EId {eid}", channel.to_uppercase());
    if !ensemble.complete() {
        println!("warning: station list incomplete when the timeout hit");
    }
    println!("{:<9}{:<18}{:<6}{:>6}  {:>5}  Protection", "SId", "Station", "Type", "kbit/s", "SubCh");
    let mut services: Vec<&Service> = ensemble.services.values().collect();
    services.sort_by_key(|s| s.label.to_lowercase());
    for service in services {
        let Some(component) = service.primary_audio().or(service.components.first()) else {
            println!("{:<9X}{:<18}data (packet mode)", service.sid, service.label);
            continue;
        };
        let kind = match (component.audio, component.type_code) {
            (true, ASCTY_DAB_PLUS) => "DAB+",
            (true, _) => "DAB",
            (false, _) => "data",
        };
        let (bitrate, protection) = ensemble
            .subchannels
            .get(&component.subch_id)
            .map_or((0, "?"), |subch| (subch.bitrate, subch.protection.as_str()));
        println!(
            "{:<9X}{:<18}{:<6}{:>6}  {:>5}  {}",
            service.sid, service.label, kind, bitrate, component.subch_id, protection
        );
    }
}

fn stations(driver: Driver, channel: &str) -> Result<()> {
    let tuner = Tuner::open_tuned(driver, channel)?;
    if !tuner.wait_lock(LOCK_TIMEOUT)? {
        bail!("no signal lock on {} within 5 s", channel.to_uppercase());
    }
    let ensemble = collect_ensemble(&tuner, LIST_TIMEOUT)?;
    print_ensemble(channel, &ensemble);
    Ok(())
}

fn scan(driver: Driver) -> Result<()> {
    let tuner = Tuner::open(driver)?;
    let mut found = 0;
    for (index, channel) in CHANNELS.iter().enumerate() {
        eprint!("\rscanning {channel:<4}");
        tuner.tune(index)?;
        if !tuner.wait_lock(Duration::from_millis(1500))? {
            continue;
        }
        let ensemble = collect_ensemble(&tuner, LIST_TIMEOUT)?;
        if matches!(driver, Driver::HighLevel) && ensemble.eid.is_none() {
            continue;
        }
        eprint!("\r             \r");
        print_ensemble(channel, &ensemble);
        println!();
        found += 1;
    }
    eprint!("\r             \r");
    println!("{found} channel(s) with a signal");
    Ok(())
}

/// Matches by hexadecimal SId or by case-insensitive part of the label.
fn find_station<'a>(ensemble: &'a Ensemble, wanted: &str) -> Result<&'a Service> {
    let stations = ensemble.stations();
    let needle = wanted.to_lowercase();
    let mut matches: Vec<&Service> = stations
        .iter()
        .copied()
        .filter(|s| format!("{:X}", s.sid).eq_ignore_ascii_case(wanted))
        .collect();
    if matches.is_empty() {
        matches = stations
            .iter()
            .copied()
            .filter(|s| s.label.to_lowercase().contains(&needle))
            .collect();
    }
    if let Some(exact) = matches.iter().find(|s| s.label.to_lowercase() == needle) {
        return Ok(exact);
    }
    if let [single] = matches[..] {
        return Ok(single);
    }
    let (problem, listed) = if matches.is_empty() { ("no", stations) } else { ("ambiguous", matches) };
    let names: Vec<&str> = listed.iter().map(|s| s.label.as_str()).collect();
    bail!("{problem} match for {wanted:?}; stations: {}", names.join(", "))
}

fn save_slide(directory: &Path, slide: &Slide) -> Result<PathBuf> {
    std::fs::create_dir_all(directory)
        .with_context(|| format!("cannot create {}", directory.display()))?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let path = directory.join(format!("{stamp}_{:04X}.{}", slide.transport_id, slide.extension));
    std::fs::write(&path, &slide.data).with_context(|| format!("cannot write {}", path.display()))?;
    Ok(path)
}

fn play(
    driver: Driver,
    station: &str,
    channel: &str,
    slides: &Path,
    seconds: Option<f64>,
    no_audio: bool,
    pcm_stdout: bool,
) -> Result<()> {
    // Preserve the usual CLI output, but keep stdout exclusively binary in PCM mode.
    let mut log: Box<dyn Write> = if pcm_stdout {
        Box::new(io::stderr())
    } else {
        Box::new(io::stdout())
    };

    let tuner = Tuner::open_tuned(driver, channel)?;
    if !tuner.wait_lock(LOCK_TIMEOUT)? {
        bail!("no signal lock on {} within 5 s", channel.to_uppercase());
    }
    let ensemble = collect_ensemble(&tuner, LIST_TIMEOUT)?;
    let service = find_station(&ensemble, station)?;
    let component = service.primary_audio().context("station has no audio")?;
    let subch_id = component.subch_id;
    let bitrate = ensemble.subchannels.get(&subch_id).context("sub-channel not described")?.bitrate;
    writeln!(log, "{}: sub-channel {subch_id}, {bitrate} kbit/s", service.label)?;

    let stop = Arc::new(AtomicBool::new(false));
    let handler_stop = stop.clone();
    ctrlc::set_handler(move || handler_stop.store(true, Ordering::Relaxed))?;

    let mut audio = if pcm_stdout {
        writeln!(log, "output: raw PCM S16LE, 48000 Hz, stereo (stdout)")?;
        AudioOutput::new_pcm_writer(BufWriter::with_capacity(16 * 1024, io::stdout()))
    } else if no_audio {
        writeln!(log, "output: headless (PCM discarded)")?;
        AudioOutput::new_headless()
    } else {
        AudioOutput::new()?
    };
    let mut decoder = SuperframeDecoder::new(bitrate);
    let mut pad = PadDecoder::new();
    let mut announced = None;
    let mut overruns = 0u32;

    tuner.open_subchannel(subch_id, bitrate)?;
    let start = Instant::now();
    let result = (|| -> Result<()> {
        while !stop.load(Ordering::Relaxed)
            && seconds.is_none_or(|limit| start.elapsed().as_secs_f64() < limit)
        {
            let data = match tuner.read_msc()? {
                Msc::Data(data) => data,
                Msc::Empty => {
                    sleep(tuner.poll_interval());
                    continue;
                }
                Msc::Overrun => {
                    overruns += 1;
                    decoder.resync();
                    continue;
                }
            };
            for au in decoder.feed(&data) {
                let Some(format) = decoder.format else { continue };
                if announced != Some(format) {
                    announced = Some(format);
                    writeln!(log, "audio: {format}")?;
                }
                audio.push(format, &au)?;
                let event = pad.feed(&au);
                if let Some(text) = event.text {
                    writeln!(log, "text: {text}")?;
                }
                if let Some(slide) = event.slide {
                    let path = save_slide(slides, &slide)?;
                    writeln!(log, "slide: {} ({} bytes) {}", path.display(), slide.data.len(), slide.name)?;
                }
            }
        }
        Ok(())
    })();
    // leave the chip idle even if the loop failed
    let closed = tuner.close_subchannel(subch_id);
    let elapsed = start.elapsed();
    let flushed = audio.flush_pcm();

    let stats = decoder.stats;
    writeln!(log,
        "done: {} superframes, {} bytes corrected, {} uncorrectable codewords, {} bad AUs, \
         {} decode errors, {overruns} overruns",
        stats.superframes, stats.corrected, stats.uncorrectable, stats.bad_aus, audio.decode_errors
    )?;
    writeln!(log,
        "PCM: {} decoded AUs, {} samples, {:.3} s audio",
        audio.decoded_aus, audio.pcm_samples, audio.decoded_seconds
    )?;
    writeln!(log, "Elapsed: {:.3} s", elapsed.as_secs_f64())?;

    result.and(closed).and(flushed)
}
