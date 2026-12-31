//! Receiver for the 16C0:05DC "DAB USB Dongle": driver, DAB/DAB+ decoding and playback.

pub mod audio;
pub mod dabplus;
pub mod fic;
pub mod highlevel;
pub mod pad;
pub mod raon;
pub mod receiver;
pub mod tuner;

use std::thread::sleep;
use std::time::{Duration, Instant};

use anyhow::Result;

use fic::Ensemble;
use tuner::FicSource;

/// Reads the station list of the tuned channel.
///
/// Returns once the list is complete and stayed so for one more repetition cycle, or when
/// `timeout` runs out; check `Ensemble::complete` to tell the two apart.
pub fn collect_ensemble(tuner: &impl FicSource, timeout: Duration) -> Result<Ensemble> {
    let mut ensemble = Ensemble::default();
    let start = Instant::now();
    let mut complete_since: Option<Instant> = None;
    while start.elapsed() < timeout {
        let fibs = tuner.read_fic()?;
        if fibs.is_empty() {
            sleep(Duration::from_millis(20));
            continue;
        }
        for fib in &fibs {
            ensemble.feed(fib);
        }
        if !ensemble.complete() {
            complete_since = None;
        } else if complete_since.get_or_insert_with(Instant::now).elapsed() > Duration::from_millis(1500) {
            break;
        }
    }
    Ok(ensemble)
}
