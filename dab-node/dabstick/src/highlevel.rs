//! High-level USB protocol for the ATOTO C2W, firmware level 10.
//! Command layouts are documented in docs/dab-node-atoto-protocol.md.

use std::cell::{Cell, RefCell};
use std::thread::sleep;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use rusb::{DeviceHandle, GlobalContext};

use crate::raon::{CHANNELS, Msc};

const VENDOR_ID: u16 = 0x16c0;
const PRODUCT_ID: u16 = 0x05dc;
const EP_OUT: u8 = 0x02;
const EP_IN: u8 = 0x82;
const WRITE_TIMEOUT: Duration = Duration::from_secs(2);
const READ_TIMEOUT: Duration = Duration::from_secs(4);
const STOP_TIMEOUT: Duration = Duration::from_secs(8);
pub const POLL_INTERVAL: Duration = Duration::from_millis(10);
const FIC_SIZE: usize = 384;
const MAX_FIC_BATCH: usize = 8;

// Indexed in exactly the same order as raon::CHANNELS, in kHz.
#[rustfmt::skip]
const FREQUENCIES: [u32; CHANNELS.len()] = [
    174928, 176640, 178352, 180064, 181936, 183648, 185360, 187072,
    188928, 190640, 192352, 194064, 195936, 197648, 199360, 201072,
    202928, 204640, 206352, 208064, 209936, 210096, 211648, 213360,
    215072, 216928, 217088, 218640, 220352, 222064, 223936, 224096,
    225648, 227360, 229072, 230784, 232496, 234208, 235776, 237488,
    239200,
];

#[derive(Debug, PartialEq, Eq)]
struct Status {
    msc: usize,
    fic: usize,
}

impl Status {
    fn parse(reply: &[u8]) -> Result<Self> {
        ensure!(reply.len() == 12 && reply[0] == 0xc6, "invalid status reply");
        Ok(Self {
            msc: usize::from(u16::from_le_bytes([reply[2], reply[3]])),
            fic: usize::from(u16::from_le_bytes([reply[4], reply[5]])),
        })
    }
}

fn tune_command(khz: u32) -> [u8; 6] {
    let mut cmd = [0x48, 0, 0, 0, 0, 0];
    cmd[2..6].copy_from_slice(&khz.to_le_bytes());
    cmd
}

fn service_command(khz: u32, bitrate: u16, subch: u8) -> [u8; 10] {
    let mut cmd = [0x49, 0, 0, 0, 0, 0, 0, 0, subch, 1];
    cmd[2..6].copy_from_slice(&khz.to_le_bytes());
    cmd[6..8].copy_from_slice(&bitrate.to_le_bytes());
    cmd
}

fn payload(reply: &[u8], opcode: u8, size: usize) -> Result<&[u8]> {
    ensure!(
        reply.len() == size + 4
            && reply[0] == opcode
            && usize::from(u16::from_le_bytes([reply[2], reply[3]])) == size,
        "invalid reply to command 0x{:02x}: expected {} payload bytes, received {} total bytes",
        opcode & 0x7f,
        size,
        reply.len()
    );
    Ok(&reply[4..])
}

// DAB FIB CRC-16: polynomial 0x1021, initial and final XOR 0xffff.
fn valid_fib(fib: &[u8; 32]) -> bool {
    let mut crc = 0xffffu16;
    for &byte in &fib[..30] {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    (crc ^ 0xffff) == u16::from_be_bytes([fib[30], fib[31]])
}

pub struct HighLevel {
    handle: DeviceHandle<GlobalContext>,
    frequency: Cell<Option<u32>>,
    tune_ack: Cell<bool>,
    pending_fibs: RefCell<Vec<[u8; 32]>>,
    cif_size: Cell<usize>,
    audio_active: Cell<bool>,
}

impl HighLevel {
    pub fn open() -> Result<Self> {
        let handle = rusb::open_device_with_vid_pid(VENDOR_ID, PRODUCT_ID)
            .context("stick not found or not accessible (USB 16C0:05DC)")?;
        // As with Raon, some backends do not need or support setting configuration.
        if handle.active_configuration()? != 1 {
            handle.set_active_configuration(1)?;
        }
        handle.claim_interface(0).context("cannot claim USB interface 0")?;
        sleep(Duration::from_secs(1));

        let tuner = Self {
            handle,
            frequency: Cell::new(None),
            tune_ack: Cell::new(false),
            pending_fibs: RefCell::new(Vec::new()),
            cif_size: Cell::new(0),
            audio_active: Cell::new(false),
        };
        ensure!(
            tuner.control(&[0x00, 0, 0, 0], 4)? == [0x80, b'D', b'A', b'B'],
            "high-level echo failed"
        );
        let version = tuner.control(&[0x01, 0, 0, 0], 4)?;
        let identity = tuner.control(&[0x02, 0, 0, 0], 4)?;
        ensure!(
            identity == [0x82, b'C', b'2', b'W'] && version[3] == 10,
            "high-level backend requires C2W firmware level 10; identity={identity:02x?}, firmware={}",
            version[3]
        );
        let version_again = tuner.control(&[0x01, 0, 0, 0], 4)?;
        ensure!(version_again == version, "firmware version changed during initialization");
        tuner.stream(false)?;
        eprintln!("driver: highlevel (C2W, firmware level {})", version[3]);
        Ok(tuner)
    }

    fn xfer(&self, cmd: &[u8], capacity: usize, timeout: Duration) -> Result<Vec<u8>> {
        let opcode = cmd[0];
        let written = self.handle.write_bulk(EP_OUT, cmd, WRITE_TIMEOUT)
            .with_context(|| format!("USB write failed for command 0x{opcode:02x}"))?;
        ensure!(written == cmd.len(), "short USB write for command 0x{opcode:02x}");
        let mut reply = vec![0; capacity];
        let received = self.handle.read_bulk(EP_IN, &mut reply, timeout)
            .with_context(|| format!("USB read failed for command 0x{opcode:02x}"))?;
        reply.truncate(received);
        ensure!(
            reply.first() == Some(&(opcode | 0x80)),
            "unexpected reply to 0x{opcode:02x}: {:02x?}",
            reply.get(..reply.len().min(16)).unwrap_or_default()
        );
        Ok(reply)
    }

    fn control_with_timeout(&self, cmd: &[u8], expected: usize, timeout: Duration)
        -> Result<Vec<u8>>
    {
        let reply = self.xfer(cmd, 64, timeout)?;
        ensure!(
            reply.len() == expected,
            "command 0x{:02x}: expected {expected} reply bytes, received {}",
            cmd[0], reply.len()
        );
        Ok(reply)
    }

    fn control(&self, cmd: &[u8], expected: usize) -> Result<Vec<u8>> {
        self.control_with_timeout(cmd, expected, READ_TIMEOUT)
    }

    fn stream(&self, enable: bool) -> Result<()> {
        let reply = self.control(&[0x43, 0, 0, u8::from(enable), 0], 4)?;
        ensure!(reply[1] == 0, "stream command failed: {reply:02x?}");
        Ok(())
    }

    fn tune_frequency(&self, khz: u32) -> Result<bool> {
        self.stream(false)?;
        let reply = self.control(&tune_command(khz), 5)?;
        Ok(reply[1] == 1)
    }

    pub fn tune(&self, index: usize) -> Result<()> {
        ensure!(!self.audio_active.get(), "close audio before tuning");
        let khz = *FREQUENCIES.get(index).context("invalid channel index")?;
        self.frequency.set(None);
        self.tune_ack.set(false);
        self.pending_fibs.borrow_mut().clear();
        let ack = self.tune_frequency(khz)?;
        self.frequency.set(Some(khz));
        self.tune_ack.set(ack);
        Ok(())
    }

    fn status(&self) -> Result<Status> {
        Status::parse(&self.control(&[0x46, 0, 0, 0], 12)?)
    }

    fn read_fic_frame(&self) -> Result<Vec<u8>> {
        let reply = self.xfer(&[0x44, 0, 0x80, 0x01], 4 + FIC_SIZE, READ_TIMEOUT)?;
        Ok(payload(&reply, 0xc4, FIC_SIZE)?.to_vec())
    }

    // Read the advertised complete FIC frames. Do not accumulate unused FIC
    // indefinitely while streaming MSC.
    fn drain_fic(&self, available: usize, keep: bool) -> Result<Vec<[u8; 32]>> {
        let mut fibs = Vec::new();
        for _ in 0..(available / FIC_SIZE).min(MAX_FIC_BATCH) {
            let frame = self.read_fic_frame()?;
            if keep {
                for chunk in frame.chunks_exact(32) {
                    let fib: [u8; 32] = chunk.try_into().unwrap();
                    if valid_fib(&fib) {
                        fibs.push(fib);
                    }
                }
            }
        }
        Ok(fibs)
    }

    /// The tune ACK alone is not proof of reception. Confirm at least one
    /// valid FIB and save it for the station-list parser.
    pub fn wait_lock(&self, timeout: Duration) -> Result<bool> {
        let khz = self.frequency.get().context("no channel tuned")?;
        let start = Instant::now();
        if !self.pending_fibs.borrow().is_empty() {
            return Ok(true);
        }
        while start.elapsed() < timeout {
            if !self.tune_ack.get() {
                sleep(Duration::from_millis(100));
                if start.elapsed() >= timeout {
                    break;
                }
                self.tune_ack.set(self.tune_frequency(khz)?);
                if !self.tune_ack.get() {
                    continue;
                }
            }
            let fibs = self.drain_fic(self.status()?.fic, true)?;
            if !fibs.is_empty() {
                self.pending_fibs.borrow_mut().extend(fibs);
                return Ok(true);
            }
            sleep(POLL_INTERVAL);
        }
        Ok(false)
    }

    pub fn read_fic(&self) -> Result<Vec<[u8; 32]>> {
        let mut fibs = self.pending_fibs.take();
        if fibs.is_empty() {
            fibs = self.drain_fic(self.status()?.fic, true)?;
        }
        Ok(fibs)
    }

    pub fn open_subchannel(&self, subch_id: u8, bitrate: u16) -> Result<()> {
        ensure!(!self.audio_active.get(), "audio already active");
        let khz = self.frequency.get().context("no channel tuned")?;
        ensure!(subch_id < 64 && bitrate > 0, "invalid sub-channel or bitrate");
        let size = usize::from(bitrate) * 3;
        ensure!(u16::try_from(size).is_ok(), "MSC frame too large");

        // Match the validated 0x49 / 0x43 sequence. Mark the device active
        // before selecting audio so partially completed starts get cleaned up.
        self.pending_fibs.borrow_mut().clear();
        self.audio_active.set(true);
        let result = (|| -> Result<()> {
            let reply = self.control(&service_command(khz, bitrate, subch_id), 5)?;
            ensure!(reply[1] == 0, "service selection failed: {reply:02x?}");
            self.stream(true)
        })();
        if let Err(err) = result {
            if let Err(cleanup) = self.close_subchannel() {
                eprintln!("high-level start cleanup: {cleanup:#}");
            }
            return Err(err);
        }
        self.cif_size.set(size);
        Ok(())
    }

    pub fn read_msc(&self) -> Result<Msc> {
        let size = self.cif_size.get();
        ensure!(self.audio_active.get() && size > 0, "audio is not active");
        let status = self.status()?;
        self.drain_fic(status.fic, false)?;
        if status.msc < size {
            return Ok(Msc::Empty);
        }

        let [lo, hi] = (size as u16).to_le_bytes();
        let reply = self.xfer(&[0x40, 0, lo, hi], size + 4, READ_TIMEOUT)?;
        Ok(Msc::Data(payload(&reply, 0xc0, size)?.to_vec()))
    }

    pub fn close_subchannel(&self) -> Result<()> {
        if !self.audio_active.replace(false) {
            return Ok(());
        }
        self.cif_size.set(0);
        // Attempt both shutdown commands even if the first fails.
        let stream_off = self.stream(false);
        let stop = self.control_with_timeout(&[0x58, 0, 0, 0], 2, STOP_TIMEOUT)
            .and_then(|reply| {
                if reply[1] != 0 {
                    bail!("stop audio failed: {reply:02x?}");
                }
                Ok(())
            });
        stream_off.and(stop)
    }
}

impl Drop for HighLevel {
    fn drop(&mut self) {
        if self.audio_active.get() {
            if let Err(err) = self.close_subchannel() {
                eprintln!("high-level shutdown: {err:#}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raon::channel_index;

    #[test]
    fn known_channel_and_service_commands() {
        let khz = FREQUENCIES[channel_index("6A").unwrap()];
        assert_eq!(tune_command(khz), [0x48, 0, 0xb0, 0xc6, 2, 0]);
        assert_eq!(
            service_command(khz, 72, 11),
            [0x49, 0, 0xb0, 0xc6, 2, 0, 0x48, 0, 11, 1]
        );
        assert_eq!(FREQUENCIES[channel_index("6D").unwrap()], 187072);
        assert_eq!(FREQUENCIES[channel_index("13F").unwrap()], 239200);
    }

    #[test]
    fn status_and_payload_lengths() {
        assert_eq!(
            Status::parse(&[0xc6, 0, 0xd8, 0, 0x80, 1, 0, 0, 30, 0, 0, 0]).unwrap(),
            Status { msc: 216, fic: 384 }
        );
        assert!(Status::parse(&[0xc6, 0]).is_err());
        assert_eq!(payload(&[0xc0, 0, 2, 0, 9, 8], 0xc0, 2).unwrap(), &[9, 8]);
        assert!(payload(&[0xc0, 0, 3, 0, 9, 8], 0xc0, 2).is_err());
        assert!(payload(&[0xc0, 0, 2, 0, 9], 0xc0, 2).is_err());
    }

    #[test]
    fn fib_crc() {
        let mut fib = [0; 32];
        fib[30..].copy_from_slice(&[0xd5, 0xba]);
        assert!(valid_fib(&fib));
        fib[0] ^= 1;
        assert!(!valid_fib(&fib));
    }
}
