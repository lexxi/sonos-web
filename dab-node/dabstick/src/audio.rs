//! AAC decoding (fdk-aac) and playback on the default output device (rodio).

use std::num::NonZero;
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use fdk_aac::dec::{Decoder, Transport};
use rodio::buffer::SamplesBuffer;
use rodio::{DeviceSinkBuilder, MixerDeviceSink, Player};

use crate::dabplus::Format;

/// Audio held back before playback starts. The stick delivers data in bursts of up to
/// half a second, so less than that would leave gaps.
const PREBUFFER: Duration = Duration::from_millis(1000);

pub struct AudioOutput {
    _sink: Option<MixerDeviceSink>,
    player: Option<Player>,
    decoder: Option<(Format, Decoder)>,
    pcm: Vec<i16>,
    /// Audio queued since playback was last paused for buffering.
    buffered: Duration,
    playing: bool,
    pub decode_errors: u64,
    pub decoded_aus: u64,
    pub pcm_samples: u64,
    pub decoded_seconds: f64,
}

impl AudioOutput {
    pub fn new() -> Result<Self> {
        let mut sink = DeviceSinkBuilder::open_default_sink().context("cannot open audio output")?;
        sink.log_on_drop(false);
        let player = Player::connect_new(sink.mixer());
        player.pause();
        Ok(Self {
            _sink: Some(sink),
            player: Some(player),
            decoder: None,
            pcm: vec![0; 8192],
            buffered: Duration::ZERO,
            playing: false,
            decode_errors: 0,
            decoded_aus: 0,
            pcm_samples: 0,
            decoded_seconds: 0.0,
        })
    }

    /// Decode AAC without opening an audio device.
    pub fn new_headless() -> Self {
        Self {
            _sink: None,
            player: None,
            decoder: None,
            pcm: vec![0; 8192],
            buffered: Duration::ZERO,
            playing: false,
            decode_errors: 0,
            decoded_aus: 0,
            pcm_samples: 0,
            decoded_seconds: 0.0,
        }
    }

    /// Linear volume, 1.0 = unchanged.
    pub fn set_volume(&self, volume: f32) {
        if let Some(player) = &self.player {
            player.set_volume(volume);
        }
    }

    /// Decodes one access unit and queues it for playback.
    pub fn push(&mut self, format: Format, au: &[u8]) -> Result<()> {
        if self.decoder.as_ref().is_none_or(|(current, _)| *current != format) {
            let mut decoder = Decoder::new(Transport::Raw);
            decoder
                .config_raw(&format.audio_specific_config())
                .map_err(|e| anyhow!("AAC decoder rejected the stream configuration: {e}"))?;
            self.decoder = Some((format, decoder));
        }
        let decoder = &mut self.decoder.as_mut().unwrap().1;
        if decoder.fill(au).is_err() || decoder.decode_frame(&mut self.pcm).is_err() {
            self.decode_errors += 1;
            return Ok(());
        }
        let info = decoder.stream_info();
        let (channels, rate) = (info.numChannels as u16, info.sampleRate as u32);
        let count = decoder.decoded_frame_size().min(self.pcm.len());
        let (Some(channels_nz), Some(rate_nz)) = (NonZero::new(channels), NonZero::new(rate)) else {
            self.decode_errors += 1;
            return Ok(());
        };
        self.decoded_aus += 1;
        self.pcm_samples += count as u64;
        self.decoded_seconds +=
            count as f64 / f64::from(channels) / f64::from(rate);

        let Some(player) = &self.player else {
            return Ok(());
        };

        let samples: Vec<f32> = self.pcm[..count].iter().map(|&s| f32::from(s) / 32768.0).collect();

        if self.playing && player.empty() {
            // ran dry: buffer up again instead of stuttering
            player.pause();
            self.playing = false;
            self.buffered = Duration::ZERO;
        }
        self.buffered +=
            Duration::from_secs_f64(count as f64 / f64::from(channels) / f64::from(rate));
        player.append(SamplesBuffer::new(channels_nz, rate_nz, samples));
        if !self.playing && self.buffered >= PREBUFFER {
            player.play();
            self.playing = true;
        }
        Ok(())
    }
}
