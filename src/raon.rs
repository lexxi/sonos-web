//! USB driver for the 16C0:05DC "DAB USB Dongle" (Raontech demodulator).
//!
//! Register sequences ported from hradio/omri-usb raontunerinput.cpp
//! (Copyright (C) 2018 IRT GmbH, LGPL 2.1).

use std::thread::sleep;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use rusb::{DeviceHandle, GlobalContext};

const VENDOR_ID: u16 = 0x16C0;
const PRODUCT_ID: u16 = 0x05DC;
const EP_OUT: u8 = 0x02;
const EP_IN: u8 = 0x82;
const TIMEOUT: Duration = Duration::from_secs(1);

const PAGE_COMM: u8 = 0x04;
const PAGE_FM: u8 = 0x06;
const PAGE_HOST: u8 = 0x07;
const PAGE_DD: u8 = 0x09;
const PAGE_FIC: u8 = 0x0A;
const PAGE_MSC1: u8 = 0x0C;
const PAGE_RF: u8 = 0x0F;

/// MSC memory threshold set in `init`.
const MSC_CHUNK: usize = 2048;

#[rustfmt::skip]
pub const CHANNELS: [&str; 41] = [
    "5A", "5B", "5C", "5D", "6A", "6B", "6C", "6D", "7A", "7B", "7C", "7D", "8A", "8B", "8C", "8D",
    "9A", "9B", "9C", "9D", "10A", "10N", "10B", "10C", "10D", "11A", "11N", "11B", "11C", "11D",
    "12A", "12N", "12B", "12C", "12D", "13A", "13B", "13C", "13D", "13E", "13F",
];

/// ADC clock type per channel: 0 = 8 MHz, 1 = 8.192 MHz, 3 = 9.6 MHz.
#[rustfmt::skip]
const ADC_CLK_TYPE: [usize; 41] = [
    1, 3, 1, 3, 1, 3, 1, 1, 0, 1, 1, 1, 0, 1, 1, 0, 1, 0, 1, 3, 1, 1, 1, 0, 1, 3, 1, 1, 1, 0, 1, 0,
    0, 1, 0, 1, 1, 0, 1, 0, 1,
];

/// Synthesiser registers 0xE8..0xEE per ADC clock type (type 2 is unsupported by the chip).
#[rustfmt::skip]
const ADC_CLK_SYN: [[u8; 7]; 4] = [
    [0x08, 0x01, 0x13, 0x25, 0x06, 0x7D, 0xB4],
    [0x06, 0x01, 0x0F, 0x27, 0x07, 0x60, 0xB8],
    [0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF],
    [0x0C, 0x01, 0x1F, 0x27, 0x06, 0xE1, 0xB8],
];

/// (COMM 0x6A, FM 0x3C..0x3F, FM 0x40..0x43) per ADC clock type.
#[rustfmt::skip]
const ADC_CLK_DEMOD: [(u8, [u8; 4], [u8; 4]); 4] = [
    (0x01, [0x4B, 0x37, 0x89, 0x41], [0x8F, 0xC2, 0xF5, 0x00]),
    (0x01, [0x00, 0x00, 0x00, 0x40], [0x00, 0x00, 0xF0, 0x00]),
    (0x01, [0xB5, 0x14, 0x41, 0x3A], [0x0D, 0x74, 0xDA, 0x00]),
    (0x31, [0x69, 0x03, 0x9D, 0x36], [0xCC, 0xCC, 0xCC, 0x00]),
];

#[rustfmt::skip]
const PLL_NF: [u32; 41] = [
    0x38F3D55, 0x3982800, 0x3A112AA, 0x3A9FD55, 0x3B3BD55, 0x3BCA800, 0x3C592AA, 0x3CE7D55,
    0x3D82800, 0x3E112AA, 0x3E9FD55, 0x3F2E800, 0x3FCA800, 0x40592AA, 0x40E7D55, 0x4176800,
    0x42112AA, 0x429FD55, 0x432E800, 0x43BD2AA, 0x44592AA, 0x4466800, 0x44E7D55, 0x4576800,
    0x46052AA, 0x469FD55, 0x46AD2AA, 0x472E800, 0x47BD2AA, 0x484BD55, 0x48E7D55, 0x48F52AA,
    0x4976800, 0x4A052AA, 0x4A93D55, 0x4B22800, 0x4BB12AA, 0x4C3FD55, 0x4CC2800, 0x4D512AA,
    0x4DDFD55,
];

#[rustfmt::skip]
const INIT_OFDM: &[(u8, u8)] = &[
    (0x12, 0x04), (0x13, 0x72), (0x14, 0x63), (0x15, 0x64), (0x16, 0x6C), (0x38, 0x01),
    (0x1A, 0xB4), (0x20, 0x5B), (0x25, 0x09), (0x44, 0x09), (0x46, 0xA0), (0x47, 0x0F),
    (0x48, 0xB8), (0x49, 0x0B), (0x54, 0x58), (0x55, 0x06), (0x56, 0x10), (0x59, 0x51),
    (0x5A, 0x1C), (0x6D, 0x00), (0x8B, 0x34), (0x6A, 0x1C), (0x6B, 0x2D), (0x85, 0x32),
    (0x8D, 0x0C), (0x8E, 0x01), (0x33, 0x02), (0x53, 0x06), (0x6F, 0x03), (0xBA, 0x08),
];

#[rustfmt::skip]
const INIT_OFDM_2: &[(u8, u8)] = &[
    (0x3C, 0x4B), (0x3D, 0x37), (0x3E, 0x89), (0x3F, 0x41), (0x40, 0x8F), (0x41, 0xC2),
    (0x42, 0xF5), (0x43, 0x00), (0x94, 0x08), (0x98, 0x05), (0x99, 0x03), (0x9B, 0xCF),
    (0x9C, 0x10), (0x9D, 0x1C), (0x9F, 0x32), (0xA0, 0x90), (0xA2, 0xA0), (0xA3, 0x08),
    (0xA4, 0x01), (0xA8, 0xF6), (0xA9, 0x89), (0xAA, 0x0C), (0xAB, 0x32), (0xAC, 0x14),
    (0xAD, 0x09), (0xAE, 0xFF), (0xEB, 0x6B), (0x93, 0x10), (0x94, 0x29), (0xA2, 0x50),
    (0xA4, 0x02), (0xAF, 0x01),
];

#[rustfmt::skip]
const INIT_RF: &[(u8, u8)] = &[
    (0x27, 0x96), (0x2B, 0x88), (0x2D, 0xEC), (0x2E, 0xB0), (0x31, 0x04), (0x34, 0xF8),
    (0x35, 0x14), (0x3A, 0x62), (0x3B, 0x74), (0x3C, 0xA8), (0x43, 0x36), (0x44, 0x70),
    (0x46, 0x07), (0x49, 0x1F), (0x4A, 0x50), (0x4B, 0x80), (0x53, 0x20), (0x55, 0xD6),
    (0x5A, 0x83), (0x60, 0x13), (0x6B, 0x85), (0x6E, 0x88), (0x6F, 0x78), (0x72, 0xF0),
    (0x73, 0xCA), (0x77, 0x80), (0x78, 0x47), (0x84, 0x80), (0x85, 0x90), (0x86, 0x80),
    (0x87, 0x98), (0x8A, 0xF6), (0x8B, 0x80), (0x8C, 0x75), (0x8F, 0xF9), (0x90, 0x91),
    (0x93, 0x2D), (0x94, 0x23), (0x99, 0x77), (0x9A, 0x2D), (0x9B, 0x1E), (0x9C, 0x47),
    (0x9D, 0x3A), (0x9E, 0x03), (0x9F, 0x1E), (0xA0, 0x22), (0xA1, 0x33), (0xA2, 0x51),
    (0xA3, 0x36), (0xA4, 0x0C), (0xAE, 0x37), (0xB5, 0x9B), (0xBD, 0x45), (0xBE, 0x68),
    (0xBF, 0x5C), (0xC0, 0x33), (0xC1, 0xCA), (0xC2, 0x43), (0xC3, 0x90), (0xC4, 0xEC),
    (0xC5, 0x17), (0xC6, 0xDA), (0xC7, 0x41), (0xC8, 0x49), (0xC9, 0xBC), (0xCA, 0x3A),
    (0xCB, 0x20), (0xCC, 0x43), (0xCD, 0xA6), (0xCE, 0x4C), (0xCF, 0x1F), (0xD0, 0x8D),
    (0xD1, 0x3D), (0xD2, 0xDF), (0xD3, 0xA4), (0xD4, 0x30), (0xD5, 0x00), (0xD6, 0x41),
    (0xD7, 0x81), (0xD8, 0xD0), (0xD9, 0x00), (0xDA, 0x00), (0xDB, 0x41), (0xDC, 0x6D),
    (0xDD, 0xAC), (0xDE, 0x39), (0xDF, 0x4E), (0xE0, 0x43), (0xE1, 0xA0), (0xE2, 0x4C),
    (0xE3, 0x1D), (0xE4, 0x99), (0xE5, 0x3B), (0xE6, 0x00), (0xE7, 0x0D), (0xA5, 0x00),
    (0xE9, 0x41), (0xAE, 0x77), (0xE9, 0x51), (0x37, 0x3B), (0x39, 0x2C),
];

/// Result of polling the sub-channel buffer.
pub enum Msc {
    Data(Vec<u8>),
    Empty,
    /// The chip buffer overflowed; the stream has a gap.
    Overrun,
}

pub fn channel_index(name: &str) -> Option<usize> {
    CHANNELS.iter().position(|c| c.eq_ignore_ascii_case(name))
}

pub struct Raon {
    handle: DeviceHandle<GlobalContext>,
}

impl Raon {
    pub fn open() -> Result<Self> {
        let handle = rusb::open_device_with_vid_pid(VENDOR_ID, PRODUCT_ID)
            .context("stick not found or not accessible (USB 16C0:05DC)")?;
        // not every backend supports or needs this; the device has a single configuration
        let _ = handle.set_active_configuration(1);
        handle.claim_interface(0).context("cannot claim the USB interface")?;
        Ok(Self { handle })
    }

    /// Opens the stick, initialises it and tunes `channel` (e.g. "5C").
    pub fn open_tuned(channel: &str) -> Result<Self> {
        let index = channel_index(channel).with_context(|| format!("unknown channel {channel}"))?;
        let tuner = Self::open()?;
        tuner.init()?;
        tuner.tune(index)?;
        Ok(tuner)
    }

    fn write(&self, data: &[u8]) -> Result<()> {
        self.handle.write_bulk(EP_OUT, data, TIMEOUT)?;
        Ok(())
    }

    fn read(&self, size: usize) -> Result<Vec<u8>> {
        // Ask for whole 64-byte packets so a longer reply cannot overflow.
        let mut buffer = vec![0; size.div_ceil(64) * 64];

        let len = self
            .handle
            .read_bulk(EP_IN, &mut buffer, TIMEOUT)
            .with_context(|| format!("USB read timeout/error, requested {size} bytes"))?;

        buffer.truncate(len);
        Ok(buffer)
    }

    fn read_timeout(&self, size: usize, timeout: Duration) -> Result<Vec<u8>> {
        let mut buffer = vec![0; size.div_ceil(64) * 64];

        let len = self
            .handle
            .read_bulk(EP_IN, &mut buffer, timeout)
            .with_context(|| {
                format!(
                    "USB read timeout/error, requested {size} bytes, timeout {} ms",
                    timeout.as_millis()
                )
            })?;

        buffer.truncate(len);
        Ok(buffer)
    }

    fn raw(&self, out: &[u8], size: usize) -> Result<Vec<u8>> {
        self.write(out)
            .with_context(|| format!("USB write failed: {:02X?}", out))?;

        self.read(size)
            .with_context(|| format!("after command {:02X?}", out))
    }

    fn power_on(&self) -> Result<()> {
        const POWER_TIMEOUT: Duration = Duration::from_secs(2);
        const CMD: [u8; 4] = [0x10, 0x00, 0x00, 0x01];

        // Some yonghx/ATOTO bridges need a short settling period after USB
        // enumeration before the first IN transfer succeeds.
        sleep(Duration::from_millis(500));

        let mut last_error = None;

        for attempt in 1..=5 {
            self.write(&CMD)
                .with_context(|| format!("USB write failed while powering on DAB dongle (attempt {attempt})"))?;

            match self.read_timeout(4, POWER_TIMEOUT) {
                Ok(reply) if reply.first().copied() == Some(0x90) => return Ok(()),
                Ok(reply) => {
                    last_error = Some(anyhow::anyhow!(
                        "unexpected power-on reply on attempt {attempt}: {:02X?}",
                        reply
                    ));
                }
                Err(err) => {
                    last_error = Some(err.context(format!(
                        "waiting for DAB dongle power-on reply (attempt {attempt})"
                    )));
                }
            }

            sleep(Duration::from_millis(500));
        }

        Err(last_error.unwrap_or_else(|| anyhow::anyhow!("DAB dongle power-on failed")))
    }

    fn set(&self, reg: u8, val: u8) -> Result<()> {
        self.write(&[0x21, 0x00, 0x00, 0x02, reg, val])
            .with_context(|| format!("set register {reg:02X}={val:02X}"))?;

        // After the dongle is powered on, every SPI register write is
        // acknowledged by the MCU with one byte 0xA1. Drain it immediately,
        // otherwise the next register read would consume the stale ACK.
        let ack = self
            .read(1)
            .with_context(|| format!("waiting for ACK after set {reg:02X}={val:02X}"))?;

        if ack.first().copied() != Some(0xA1) {
            bail!(
                "unexpected register write ACK after {reg:02X}={val:02X}: {:02X?}",
                ack
            );
        }

        Ok(())
    }

    fn get(&self, reg: u8) -> Result<u8> {
        let reply = self
            .raw(&[0x22, 0x00, 0x01, 0x00, reg], 5)
            .with_context(|| format!("read register {reg:02X}"))?;

        if reply.len() < 5 {
            bail!("short reply to register read {reg:02X}: {:02X?}", reply);
        }

        if reply[0] != 0xA2 {
            bail!("unexpected register read reply for {reg:02X}: {:02X?}", reply);
        }

        Ok(reply[4])
    }

    fn page(&self, page: u8) -> Result<()> {
        self.set(0x03, page)
    }

    fn set_all(&self, pairs: &[(u8, u8)]) -> Result<()> {
        pairs.iter().try_for_each(|&(reg, val)| self.set(reg, val))
    }

    fn power_up(&self) -> Result<bool> {
        for _ in 0..100 {
            self.page(PAGE_HOST)?;
            self.set(0x7D, 0x06)?;
            if self.get(0x7D)? == 0x06 {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn set_adc_clock(&self, clk_type: usize) -> Result<bool> {
        const KEEP: [u8; 7] = [0x40, 0x50, 0, 0, 0, 0, 0]; // bits retained from the register defaults
        self.page(PAGE_RF)?;
        for (i, val) in ADC_CLK_SYN[clk_type].iter().enumerate() {
            self.set(0xE8 + i as u8, KEEP[i] | val)?;
        }
        for _ in 0..10 {
            if self.get(0x15)? & 0x01 != 0 {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub fn init(&self) -> Result<()> {
        // ATOTO/yonghx sequence: power the bridge/DAB chip first, then test
        // the register interface.
        self.power_on()?;

        if !self.power_up()? {
            bail!("power-up failed: chip did not echo register 0x7D");
        }

        self.page(PAGE_RF)?; // power type, 1.8 V IO
        self.set_all(&[(0x54, 0x1C), (0x52, 0x07), (0x30, 0xF4), (0x2F, 0x71)])?;

        self.set_adc_clock(0)?;

        self.page(PAGE_FM)?;
        self.set_all(&[(0x07, 0x08), (0x05, 0x17), (0x06, 0x10), (0x0A, 0x00)])?;

        self.page(PAGE_COMM)?;
        self.set_all(&[
            (0x10, 0x91), (0xE1, 0x00), (0x35, 0x7B), (0x3B, 0x3C), (0x36, 0x68), (0x3A, 0x44),
            (0x3C, 0x20), (0x3D, 0x0B), (0x3D, 0x09), (0xA6, 0x30), (0xAA, 0x01), (0xAF, 0x07),
        ])?;

        self.page(PAGE_HOST)?;
        self.set_all(&[(0x10, 0x00), (0x13, 0x16), (0x14, 0x00), (0x19, 0x0A)])?;
        for reg in 0xF0..=0xF8 {
            self.set(reg, 0x00)?;
        }
        self.set(0xFB, 0xFF)?;

        self.page(PAGE_FM)?;
        self.set_all(INIT_OFDM)?;
        self.page(PAGE_COMM)?;
        self.set(0x6A, 0x01)?;
        self.page(PAGE_FM)?;
        self.set_all(INIT_OFDM_2)?;

        self.page(PAGE_DD)?; // FEC
        self.set_all(&[
            (0x80, 0x80), (0x81, 0xFF), (0x87, 0x07), (0x45, 0xA1), (0xDD, 0xD0), (0x39, 0x07),
            (0xE6, 0x10), (0xA5, 0xA0),
        ])?;
        self.set(0x46, 0x00)?; // reset FIC memory
        self.set_all(&[(0x09, 0x00), (0x0B, 0x00)])?; // interrupt pads

        self.page(PAGE_HOST)?;
        self.set_all(&[(0x28, 0x01), (0x2A, 0x13)])?;
        self.set(0x29, 0x08)?; // stream disable
        self.set_all(&[(0x77, 0x14), (0x04, 0x28), (0x0C, 0xF5)])?; // host interface

        self.page(PAGE_RF)?;
        self.set_all(INIT_RF)?;
        if (self.get(0x10)?, self.get(0x11)?) != (0xFF, 0xFF) {
            self.set_all(&[
                (0x2C, 0x48), (0x47, 0xE0), (0x35, 0x04), (0x2A, 0x05), (0x2D, 0x8C), (0x61, 0x25),
            ])?;
        } else {
            self.set_all(&[
                (0x2C, 0xC8), (0x47, 0xB0), (0x35, 0x04), (0x2A, 0x07), (0x2D, 0xEC), (0x61, 0x2A),
            ])?;
        }
        self.page(PAGE_RF)?;
        self.set(0x6B, 0xC5)?;

        // Do not power on again here; the bridge was already powered before
        // the register initialisation. Echo/version are optional and omitted
        // because this ATOTO firmware does not answer them reliably.

        self.page(PAGE_DD)?;
        self.set_all(&[(0x56, 0x08), (0x57, 0x00)])?; // MSC threshold 2048
        self.set_all(&[(0x46, 0x14), (0x46, 0x16)])?; // FIC memory
        Ok(())
    }

    /// Tunes the channel with the given index into `CHANNELS`.
    pub fn tune(&self, index: usize) -> Result<()> {
        let clk_type = ADC_CLK_TYPE[index];
        if !self.set_adc_clock(clk_type)? {
            bail!("ADC clock synth did not lock, frequency not set");
        }
        let (comm_6a, fm_3c, fm_40) = ADC_CLK_DEMOD[clk_type];
        self.page(PAGE_COMM)?;
        self.set(0x6A, comm_6a)?;
        self.page(PAGE_FM)?;
        for (i, &val) in fm_3c.iter().enumerate() {
            self.set(0x3C + i as u8, val)?;
        }
        self.set(0x54, 0x58)?;
        for (i, &val) in fm_40.iter().enumerate() {
            self.set(0x40 + i as u8, val)?;
        }

        let nf = PLL_NF[index];
        self.page(PAGE_RF)?;
        self.set_all(&[
            (0x23, (nf >> 22) as u8),
            (0x24, (nf >> 14) as u8),
            (0x25, (nf >> 5) as u8),
            (0x26, ((nf & 0x3F) << 2 | 1) as u8),
        ])?;
        sleep(Duration::from_millis(500));
        self.set(0x20, 0x00)?;

        self.soft_reset()?;
        self.soft_reset()
    }

    fn soft_reset(&self) -> Result<()> {
        self.page(PAGE_FM)?;
        self.set(0x10, 0x48)?;
        self.set(0x10, 0xC9)
    }

    /// Returns (OFDM lock, FEC lock).
    pub fn lock_status(&self) -> Result<(bool, bool)> {
        self.page(PAGE_DD)?;
        let ofdm = self.get(0x37)? & 0x01 != 0;
        let fec = self.get(0xFB)? & 0x03 == 0x03;
        Ok((ofdm, fec))
    }

    /// Waits until OFDM and FEC are both locked; false on timeout.
    pub fn wait_lock(&self, timeout: Duration) -> Result<bool> {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if self.lock_status()? == (true, true) {
                return Ok(true);
            }
            sleep(Duration::from_millis(100));
        }
        Ok(false)
    }

    /// Returns the pending FIBs (32 bytes each); empty if none are ready.
    pub fn read_fic(&self) -> Result<Vec<[u8; 32]>> {
        self.page(PAGE_DD)?;
        if self.get(0x33)? & 0x01 == 0 {
            return Ok(Vec::new());
        }
        self.page(PAGE_FIC)?;
        let data = self.raw(&[0x22, 0x00, 0x80, 0x01, 0x10], 388)?;
        self.page(PAGE_DD)?;
        self.set(0x35, 0x01)?;
        let body = data.get(4..).unwrap_or_default();
        Ok(body.chunks_exact(32).map(|fib| fib.try_into().unwrap()).collect())
    }

    pub fn open_subchannel(&self, subch_id: u8) -> Result<()> {
        self.page(PAGE_DD)?;
        self.set_all(&[(0x48, 0x00), (0x48, 0x05)])?; // clear and set up MSC memory
        self.set(0x35, 0x70)?; // clear MSC1 interrupt status
        self.page(PAGE_HOST)?;
        self.set(0x62, 0x00)?;
        self.page(PAGE_DD)?;
        self.set(0x3A, 0x80 | subch_id)
    }

    pub fn close_subchannel(&self, subch_id: u8) -> Result<()> {
        self.page(PAGE_DD)?;
        self.set(0x35, 0x70)?;
        self.page(PAGE_HOST)?;
        self.set(0x62, 0x00)?;
        self.page(PAGE_DD)?;
        self.set(0x3A, subch_id)
    }

    /// Polls the buffer of the open sub-channel.
    pub fn read_msc(&self) -> Result<Msc> {
        self.page(PAGE_DD)?;
        let status = self.get(0x33)?;
        if status & 0x01 != 0 {
            self.set(0x35, 0x01)?; // FIC pending: acknowledge, the audio path does not need it
        }
        if status & 0x60 != 0 {
            self.set_all(&[(0x48, 0x00), (0x48, 0x05), (0x35, 0x04)])?;
            return Ok(Msc::Overrun);
        }
        if status & 0x10 == 0 {
            return Ok(Msc::Empty);
        }
        self.page(PAGE_MSC1)?;
        let mut data = self.raw(&[0x22, 0x00, 0x00, 0x08, 0x10], 4 + MSC_CHUNK)?;
        self.page(PAGE_DD)?;
        self.set(0x35, 0x04)?;
        data.drain(..data.len().min(4));
        Ok(Msc::Data(data))
    }
}
