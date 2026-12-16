#![allow(dead_code)]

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
