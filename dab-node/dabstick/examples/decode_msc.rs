use anyhow::{bail, Context, Result, anyhow};
use dabstick::dabplus::{Format, SuperframeDecoder};
use fdk_aac::dec::{Decoder, Transport};
use std::fs::File;
use std::io::{BufWriter, Write, Seek, SeekFrom};

fn wav_header(
    out: &mut impl Write,
    rate: u32,
    channels: u16,
    bytes: u32,
) -> Result<()> {
    out.write_all(b"RIFF")?;
    out.write_all(&(36 + bytes).to_le_bytes())?;
    out.write_all(b"WAVE")?;
    out.write_all(b"fmt ")?;
    out.write_all(&16u32.to_le_bytes())?;
    out.write_all(&1u16.to_le_bytes())?;
    out.write_all(&channels.to_le_bytes())?;
    out.write_all(&rate.to_le_bytes())?;
    out.write_all(
        &(rate * u32::from(channels) * 2).to_le_bytes()
    )?;
    out.write_all(&(channels * 2).to_le_bytes())?;
    out.write_all(&16u16.to_le_bytes())?;
    out.write_all(b"data")?;
    out.write_all(&bytes.to_le_bytes())?;
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();

    if args.len() != 4 {
        bail!("Usage: decode_msc INPUT.bin BITRATE OUTPUT.wav");
    }

    let bitrate: u16 = args[2].parse()?;

    if bitrate == 0 || bitrate % 8 != 0 {
        bail!("Invalid DAB+ bitrate");
    }

    let data = std::fs::read(&args[1])
        .context("Cannot read MSC file")?;

    let cif_size = usize::from(bitrate) * 3;

    println!("=== INPUT ===");
    println!("File: {}", args[1]);
    println!("Bitrate: {} kbit/s", bitrate);
    println!("Bytes: {}", data.len());
    println!("CIF size: {}", cif_size);
    println!("CIF blocks: {}", data.len() / cif_size);
    println!("Trailing bytes: {}", data.len() % cif_size);

    let mut sf = SuperframeDecoder::new(bitrate);
    let mut aac: Option<(Format, Decoder)> = None;
    let mut pcm = vec![0i16; 8192];

    let mut out = BufWriter::new(File::create(&args[3])?);
    out.write_all(&[0u8; 44])?;

    let mut wav_format: Option<(u32, u16)> = None;
    let mut pcm_bytes = 0u32;
    let mut au_count = 0u64;
    let mut decoded = 0u64;
    let mut decode_errors = 0u64;

    for block in data.chunks_exact(cif_size) {
        for au in sf.feed(block) {
            au_count += 1;

            let Some(format) = sf.format else {
                continue;
            };

            if aac.as_ref().is_none_or(
                |(current, _)| *current != format
            ) {
                println!("Audio format: {format}");

                let mut decoder = Decoder::new(Transport::Raw);

                decoder
                    .config_raw(&format.audio_specific_config())
                    .map_err(|e| anyhow!("AAC config error: {e}"))?;

                aac = Some((format, decoder));
            }

            let decoder = &mut aac.as_mut().unwrap().1;

            if decoder.fill(&au).is_err()
                || decoder.decode_frame(&mut pcm).is_err()
            {
                decode_errors += 1;
                continue;
            }

            let info = decoder.stream_info();
            let rate = info.sampleRate as u32;
            let channels = info.numChannels as u16;
            let count = decoder.decoded_frame_size()
                .min(pcm.len());

            if rate == 0 || channels == 0 || count == 0 {
                decode_errors += 1;
                continue;
            }

            match wav_format {
                None => {
                    wav_format = Some((rate, channels));
                    println!("PCM: {rate} Hz, {channels} channels");
                }
                Some(previous) if previous != (rate, channels) => {
                    bail!("PCM format changed during decoding");
                }
                _ => {}
            }

            for sample in &pcm[..count] {
                out.write_all(&sample.to_le_bytes())?;
            }

            pcm_bytes += (count * 2) as u32;
            decoded += 1;
        }
    }

    println!("\n=== DECODER STATISTICS ===");
    println!("Superframes: {}", sf.stats.superframes);
    println!("RS corrected bytes: {}", sf.stats.corrected);
    println!("RS uncorrectable: {}", sf.stats.uncorrectable);
    println!("Bad AUs: {}", sf.stats.bad_aus);
    println!("Valid AUs: {}", au_count);
    println!("Decoded AUs: {}", decoded);
    println!("AAC decode errors: {}", decode_errors);
    println!("PCM bytes: {}", pcm_bytes);

    let Some((rate, channels)) = wav_format else {
        bail!("No audio decoded");
    };

    out.seek(SeekFrom::Start(0))?;
    wav_header(&mut out, rate, channels, pcm_bytes)?;
    out.flush()?;

    let duration = f64::from(pcm_bytes)
        / (f64::from(rate) * f64::from(channels) * 2.0);

    println!("\n=== WAV OUTPUT ===");
    println!("File: {}", args[3]);
    println!("Duration: {:.3} seconds", duration);
    println!("Sample rate: {} Hz", rate);
    println!("Channels: {}", channels);

    Ok(())
}
