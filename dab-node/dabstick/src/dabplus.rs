//! DAB+ audio (ETSI TS 102 563): sub-channel bytes in, AAC access units out.
//!
//! A superframe spans five 24 ms logical frames and is protected by RS(120,110)
//! codewords interleaved across it.

use std::sync::LazyLock;

use crate::fic::crc16_ok;

const RS_PARITY: usize = 10;
const RS_LEN: usize = 120;

/// GF(2^8) with x^8 + x^4 + x^3 + x^2 + 1.
struct Gf {
    exp: [u8; 510],
    log: [u8; 256],
}

static GF: LazyLock<Gf> = LazyLock::new(|| {
    let mut gf = Gf { exp: [0; 510], log: [0; 256] };
    let mut x = 1u16;
    for i in 0..255 {
        gf.exp[i] = x as u8;
        gf.exp[i + 255] = x as u8;
        gf.log[usize::from(x)] = i as u8;
        x <<= 1;
        if x & 0x100 != 0 {
            x ^= 0x11D;
        }
    }
    gf
});

fn gf_mul(a: u8, b: u8) -> u8 {
    if a == 0 || b == 0 {
        return 0;
    }
    GF.exp[usize::from(GF.log[usize::from(a)]) + usize::from(GF.log[usize::from(b)])]
}

fn gf_div(a: u8, b: u8) -> u8 {
    if a == 0 {
        return 0;
    }
    GF.exp[usize::from(GF.log[usize::from(a)]) + 255 - usize::from(GF.log[usize::from(b)])]
}

/// Evaluates a polynomial given lowest coefficient first.
fn poly_eval(poly: &[u8], x: u8) -> u8 {
    poly.iter().rev().fold(0, |acc, &coeff| gf_mul(acc, x) ^ coeff)
}

/// Corrects a 120-byte codeword in place.
///
/// Returns the number of corrected bytes, or `None` if it is uncorrectable.
fn rs_correct(word: &mut [u8; RS_LEN]) -> Option<usize> {
    let mut syndromes = [0u8; RS_PARITY];
    for (i, syndrome) in syndromes.iter_mut().enumerate() {
        *syndrome = word.iter().fold(0, |acc, &byte| gf_mul(acc, GF.exp[i]) ^ byte);
    }
    if syndromes.iter().all(|&s| s == 0) {
        return Some(0);
    }

    // Berlekamp-Massey: error locator, lowest coefficient first
    let (mut locator, mut previous) = (vec![1u8], vec![1u8]);
    let (mut errors, mut shift, mut last_discrepancy) = (0usize, 1usize, 1u8);
    for n in 0..RS_PARITY {
        let mut discrepancy = syndromes[n];
        for i in 1..=errors.min(locator.len() - 1) {
            discrepancy ^= gf_mul(locator[i], syndromes[n - i]);
        }
        if discrepancy == 0 {
            shift += 1;
            continue;
        }
        let scale = gf_div(discrepancy, last_discrepancy);
        let mut update = locator.clone();
        update.resize(locator.len().max(previous.len() + shift), 0);
        for (i, &coeff) in previous.iter().enumerate() {
            update[i + shift] ^= gf_mul(scale, coeff);
        }
        if 2 * errors <= n {
            previous = locator;
            last_discrepancy = discrepancy;
            errors = n + 1 - errors;
            shift = 1;
        } else {
            shift += 1;
        }
        locator = update;
    }
    if errors > RS_PARITY / 2 {
        return None;
    }

    // Chien search over the 120 positions that exist in the shortened code
    let positions: Vec<usize> =
        (0..RS_LEN).filter(|&p| poly_eval(&locator, GF.exp[255 - p]) == 0).collect();
    if positions.len() != errors {
        return None;
    }

    // Forney: evaluator = syndromes * locator mod x^10
    let mut evaluator = [0u8; RS_PARITY];
    for (i, &s) in syndromes.iter().enumerate() {
        for (j, &coeff) in locator.iter().enumerate() {
            if i + j < RS_PARITY {
                evaluator[i + j] ^= gf_mul(s, coeff);
            }
        }
    }
    let derivative: Vec<u8> =
        (1..locator.len()).map(|i| if i % 2 == 1 { locator[i] } else { 0 }).collect();
    for &p in &positions {
        let x_inv = GF.exp[255 - p];
        let denominator = poly_eval(&derivative, x_inv);
        if denominator == 0 {
            return None;
        }
        let magnitude = gf_mul(GF.exp[p], gf_div(poly_eval(&evaluator, x_inv), denominator));
        word[RS_LEN - 1 - p] ^= magnitude;
    }
    Some(errors)
}

/// Checks the 16-bit Fire code over bytes 2..10 of a superframe.
fn firecode_ok(header: &[u8]) -> bool {
    if header.len() < 11 || (header[0] == 0 && header[1] == 0) {
        return false;
    }
    let mut crc = 0u16;
    for &byte in &header[2..11] {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { crc << 1 ^ 0x782F } else { crc << 1 };
        }
    }
    crc == u16::from_be_bytes([header[0], header[1]])
}

/// Audio parameters from the superframe header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    pub sbr: bool,
    pub stereo: bool,
    pub ps: bool,
    /// Output sample rate in Hz.
    pub sample_rate: u32,
    num_aus: usize,
}

impl Format {
    fn new(flags: u8) -> Self {
        let dac_48k = flags & 0x40 != 0;
        let sbr = flags & 0x20 != 0;
        let stereo = flags & 0x10 != 0;
        Self {
            sbr,
            stereo,
            ps: flags & 0x08 != 0 && sbr && !stereo,
            sample_rate: if dac_48k { 48000 } else { 32000 },
            num_aus: match (dac_48k, sbr) {
                (false, true) => 2,
                (true, true) => 3,
                (false, false) => 4,
                (true, false) => 6,
            },
        }
    }

    fn first_au(&self) -> usize {
        match self.num_aus {
            2 => 5,
            3 => 6,
            4 => 8,
            _ => 11,
        }
    }

    pub fn core_rate(&self) -> u32 {
        if self.sbr { self.sample_rate / 2 } else { self.sample_rate }
    }

    /// MPEG-4 AudioSpecificConfig with the 960-sample frame length flag set.
    pub fn audio_specific_config(&self) -> Vec<u8> {
        fn rate_index(rate: u32) -> u32 {
            match rate {
                48000 => 3,
                32000 => 5,
                24000 => 6,
                _ => 8, // 16000
            }
        }
        let channels = if self.stereo { 2 } else { 1 };
        let (mut bits, mut length) = (0u32, 0u32);
        let mut put = |value: u32, width: u32| {
            bits = bits << width | value;
            length += width;
        };
        if self.sbr {
            put(if self.ps { 29 } else { 5 }, 5); // explicit hierarchical SBR / PS signalling
            put(rate_index(self.core_rate()), 4);
            put(channels, 4);
            put(rate_index(self.sample_rate), 4);
            put(2, 5);
        } else {
            put(2, 5);
            put(rate_index(self.core_rate()), 4);
            put(channels, 4);
        }
        put(0b100, 3); // frameLengthFlag = 960, no core coder dependency, no extension
        let bytes = length.div_ceil(8);
        (bits << (bytes * 8 - length)).to_be_bytes()[4 - bytes as usize..].to_vec()
    }
}

impl std::fmt::Display for Format {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let codec = if self.ps {
            "HE-AAC v2"
        } else if self.sbr {
            "HE-AAC"
        } else {
            "AAC-LC"
        };
        let channels = if self.stereo || self.ps { "stereo" } else { "mono" };
        write!(f, "{codec}, {} Hz, {channels}", self.sample_rate)
    }
}

/// Reception counters of a `SuperframeDecoder`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub superframes: u64,
    pub corrected: u64,
    pub uncorrectable: u64,
    pub bad_aus: u64,
}

/// Finds superframes in the sub-channel byte stream and yields their access units.
pub struct SuperframeDecoder {
    /// Number of interleaved RS codewords.
    index: usize,
    size: usize,
    buffer: Vec<u8>,
    synced: bool,
    misses: u32,
    pub format: Option<Format>,
    pub stats: Stats,
}

impl SuperframeDecoder {
    pub fn new(bitrate: u16) -> Self {
        let index = usize::from(bitrate / 8);
        Self {
            index,
            size: index * RS_LEN,
            buffer: Vec::new(),
            synced: false,
            misses: 0,
            format: None,
            stats: Stats::default(),
        }
    }

    /// Drops buffered data after a gap in the stream.
    pub fn resync(&mut self) {
        self.buffer.clear();
        self.synced = false;
    }

    /// Returns the access units (without CRC) completed by this data.
    pub fn feed(&mut self, data: &[u8]) -> Vec<Vec<u8>> {
        self.buffer.extend_from_slice(data);
        let mut aus = Vec::new();
        let mut pos = 0;
        while self.buffer.len() - pos >= self.size {
            if !self.synced {
                if !firecode_ok(&self.buffer[pos..]) {
                    pos += 1;
                    continue;
                }
                self.synced = true;
                self.misses = 0;
            }
            let mut frame = self.buffer[pos..pos + self.size].to_vec();
            pos += self.size;
            self.correct(&mut frame);
            if !firecode_ok(&frame) {
                self.misses += 1;
                if self.misses >= 3 {
                    self.synced = false;
                }
                continue;
            }
            self.misses = 0;
            self.stats.superframes += 1;
            self.access_units(&frame, &mut aus);
        }
        self.buffer.drain(..pos);
        aus
    }

    fn correct(&mut self, frame: &mut [u8]) {
        let mut word = [0u8; RS_LEN];
        for i in 0..self.index {
            for (j, byte) in word.iter_mut().enumerate() {
                *byte = frame[j * self.index + i];
            }
            match rs_correct(&mut word) {
                Some(0) => {}
                Some(fixed) => {
                    for (j, &byte) in word.iter().enumerate() {
                        frame[j * self.index + i] = byte;
                    }
                    self.stats.corrected += fixed as u64;
                }
                None => self.stats.uncorrectable += 1,
            }
        }
    }

    fn access_units(&mut self, frame: &[u8], aus: &mut Vec<Vec<u8>>) {
        let format = Format::new(frame[2]);
        // 12-bit start addresses of AU 2..n follow the format byte
        let packed = frame[3..11].iter().fold(0u64, |acc, &b| acc << 8 | u64::from(b));
        let mut starts = vec![format.first_au()];
        for i in 0..format.num_aus - 1 {
            starts.push((packed >> (52 - 12 * i) & 0xFFF) as usize);
        }
        starts.push(self.index * (RS_LEN - RS_PARITY));
        if starts.windows(2).any(|pair| pair[1] <= pair[0]) {
            self.stats.bad_aus += format.num_aus as u64;
            return;
        }
        self.format = Some(format);
        for pair in starts.windows(2) {
            let au = &frame[pair[0]..pair[1]];
            if au.len() > 2 && crc16_ok(au) {
                aus.push(au[..au.len() - 2].to_vec());
            } else {
                self.stats.bad_aus += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode(message: &[u8; 110]) -> [u8; RS_LEN] {
        // generator polynomial with roots a^0..a^9, highest coefficient first
        let mut generator = vec![1u8];
        for i in 0..RS_PARITY {
            let mut next = vec![0u8; generator.len() + 1];
            for (j, &coeff) in generator.iter().enumerate() {
                next[j] ^= coeff;
                next[j + 1] ^= gf_mul(coeff, GF.exp[i]);
            }
            generator = next;
        }
        let mut remainder = [0u8; RS_LEN];
        remainder[..110].copy_from_slice(message);
        for i in 0..110 {
            let coeff = remainder[i];
            if coeff != 0 {
                for (j, &g) in generator.iter().enumerate() {
                    remainder[i + j] ^= gf_mul(g, coeff);
                }
            }
        }
        let mut word = [0u8; RS_LEN];
        word[..110].copy_from_slice(message);
        word[110..].copy_from_slice(&remainder[110..]);
        word
    }

    #[test]
    fn reed_solomon_corrects_up_to_five_errors() {
        let mut seed = 12345u32;
        let mut next = move || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 16) as usize
        };
        for trial in 0..300 {
            let mut message = [0u8; 110];
            message.iter_mut().for_each(|b| *b = next() as u8);
            let clean = encode(&message);
            let mut word = clean;
            assert_eq!(rs_correct(&mut word), Some(0));

            let count = trial % 6;
            let mut hit = Vec::new();
            while hit.len() < count {
                let pos = next() % RS_LEN;
                if !hit.contains(&pos) {
                    hit.push(pos);
                    word[pos] ^= (next() % 255 + 1) as u8;
                }
            }
            assert_eq!(rs_correct(&mut word), Some(count));
            assert_eq!(word, clean);
        }
    }

    #[test]
    fn reed_solomon_rejects_six_errors() {
        let clean = encode(&[0x5A; 110]);
        let mut word = clean;
        for pos in [3, 17, 40, 41, 88, 119] {
            word[pos] ^= 0xA7;
        }
        assert_ne!(rs_correct(&mut word).map(|_| word), Some(clean));
    }

    #[test]
    fn audio_specific_config_layout() {
        // HE-AAC 48 kHz stereo: AOT 5, core 24 kHz, stereo, ext 48 kHz, AOT 2, 960-sample frames
        assert_eq!(Format::new(0x70).audio_specific_config(), [0x2B, 0x11, 0x8A, 0x00]);
        // AAC-LC 48 kHz stereo
        assert_eq!(Format::new(0x50).audio_specific_config(), [0x11, 0x94]);
    }
}
