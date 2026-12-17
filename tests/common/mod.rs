#![allow(dead_code)]
pub mod bdf;
#[cfg(unix)]
pub mod pty_device;
pub mod signals;
pub mod temp;

use open_eno::packet::{Decoder, Event};
use std::path::PathBuf;

/// Bytes of a captured file in `tests/fixtures/`.
pub fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

pub trait PushAll {
    /// Push all bytes in one call and return the events.
    fn push_all(&mut self, bytes: Vec<u8>) -> Vec<Event>;
}

impl PushAll for Decoder {
    fn push_all(&mut self, bytes: Vec<u8>) -> Vec<Event> {
        self.push(&bytes)
    }
}

/// `worn_cues_40s.bin` with bytes removed: packets 1000..1003 and 30 bytes
/// from inside packet 5000. The first packet starts at byte 7; packet n is
/// sample n.
pub fn damaged_capture() -> Vec<u8> {
    let bytes = fixture("worn_cues_40s.bin");
    let at = |n: usize| 7 + 20 * n;
    let mut damaged = Vec::new();
    damaged.extend_from_slice(&bytes[..at(1000)]);
    damaged.extend_from_slice(&bytes[at(1003)..at(5000) + 4]);
    damaged.extend_from_slice(&bytes[at(5000) + 4 + 30..]);
    damaged
}
