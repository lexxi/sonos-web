//! Common CLI interface for the legacy register and high-level USB backends.

use std::time::Duration;

use anyhow::{Context, Result};
use clap::ValueEnum;

use crate::highlevel::{HighLevel, POLL_INTERVAL};
use crate::raon::{Msc, Raon, channel_index};

#[derive(Clone, Copy, Debug, Default, ValueEnum)]
pub enum Driver {
    #[default]
    #[value(name = "lowlevel")]
    LowLevel,
    #[value(name = "highlevel")]
    HighLevel,
}

/// Only the FIC-reading interface is shared with the existing GUI.
pub trait FicSource {
    fn read_fic(&self) -> Result<Vec<[u8; 32]>>;
}

impl FicSource for Raon {
    fn read_fic(&self) -> Result<Vec<[u8; 32]>> {
        Raon::read_fic(self)
    }
}

pub enum Tuner {
    LowLevel(Raon),
    HighLevel(HighLevel),
}

impl Tuner {
    pub fn open(driver: Driver) -> Result<Self> {
        match driver {
            Driver::LowLevel => {
                let tuner = Raon::open()?;
                tuner.init()?;
                Ok(Self::LowLevel(tuner))
            }
            Driver::HighLevel => Ok(Self::HighLevel(HighLevel::open()?)),
        }
    }

    pub fn open_tuned(driver: Driver, channel: &str) -> Result<Self> {
        let index = channel_index(channel).with_context(|| format!("unknown channel {channel}"))?;
        let tuner = Self::open(driver)?;
        tuner.tune(index)?;
        Ok(tuner)
    }

    pub fn tune(&self, index: usize) -> Result<()> {
        match self {
            Self::LowLevel(tuner) => tuner.tune(index),
            Self::HighLevel(tuner) => tuner.tune(index),
        }
    }

    pub fn wait_lock(&self, timeout: Duration) -> Result<bool> {
        match self {
            Self::LowLevel(tuner) => tuner.wait_lock(timeout),
            Self::HighLevel(tuner) => tuner.wait_lock(timeout),
        }
    }

    pub fn open_subchannel(&self, subch_id: u8, bitrate: u16) -> Result<()> {
        match self {
            Self::LowLevel(tuner) => tuner.open_subchannel(subch_id),
            Self::HighLevel(tuner) => tuner.open_subchannel(subch_id, bitrate),
        }
    }

    pub fn close_subchannel(&self, subch_id: u8) -> Result<()> {
        match self {
            Self::LowLevel(tuner) => tuner.close_subchannel(subch_id),
            Self::HighLevel(tuner) => tuner.close_subchannel(),
        }
    }

    pub fn read_msc(&self) -> Result<Msc> {
        match self {
            Self::LowLevel(tuner) => tuner.read_msc(),
            Self::HighLevel(tuner) => tuner.read_msc(),
        }
    }

    pub fn poll_interval(&self) -> Duration {
        match self {
            Self::LowLevel(_) => Duration::from_millis(20),
            Self::HighLevel(_) => POLL_INTERVAL,
        }
    }
}

impl FicSource for Tuner {
    fn read_fic(&self) -> Result<Vec<[u8; 32]>> {
        match self {
            Self::LowLevel(tuner) => tuner.read_fic(),
            Self::HighLevel(tuner) => tuner.read_fic(),
        }
    }
}
