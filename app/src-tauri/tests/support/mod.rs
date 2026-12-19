//! What the engine's test files share: the library's own test signals, the repository's
//! captured files, scratch folders, and recordings made from rows through the library's real
//! writer. Each test file is its own crate and uses part of this.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use open_eno::packet::MICROVOLTS_PER_COUNT;
use open_eno::record::RecordingWriter;

/// The library's own test signals (`tests/common/signals.rs` of the repository). Its
/// `use super::fixture` finds the function below. The functions it marks for the library's
/// `analysis` feature are included through this crate's own empty feature of that name.
#[allow(unexpected_cfgs)]
#[path = "../../../../tests/common/signals.rs"]
pub mod signals;

/// Bytes of a captured file in the repository's `tests/fixtures/`.
pub fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// A new empty directory in the system temp directory, named `oe-app-<name>-<process id>-<n>`,
/// removed with everything in it on drop (as the library's `tests/common/temp.rs`).
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(name: &str) -> TempDir {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "oe-app-{name}-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl std::ops::Deref for TempDir {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The rows as the headset's ordinary packets: per row 20 bytes, `62 53`, the counter
/// (`first_counter` plus the row number, wrapping) as two bytes big-endian, then for each
/// channel the count `round(µV / MICROVOLTS_PER_COUNT)` as three bytes big-endian two's
/// complement followed by the tag `0x10 + channel`.
pub fn packets(rows: &[[f64; 4]], first_counter: u16) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(rows.len() * 20);
    for (n, row) in rows.iter().enumerate() {
        let counter = first_counter.wrapping_add(n as u16);
        bytes.extend_from_slice(&[0x62, 0x53]);
        bytes.extend_from_slice(&counter.to_be_bytes());
        for (channel, microvolts) in row.iter().enumerate() {
            let count = (microvolts / MICROVOLTS_PER_COUNT).round() as i32;
            bytes.extend_from_slice(&count.to_be_bytes()[1..]);
            bytes.push(0x10 + channel as u8);
        }
    }
    bytes
}

/// A recording folder `dir` holding `bytes`, written through the library's writer 400 bytes
/// at a time, each read 0.08 s after the one before.
pub fn recording(dir: &Path, bytes: &[u8]) {
    const STARTED: f64 = 1_795_000_000.0;
    let mut writer = RecordingWriter::create(dir, None, STARTED).unwrap();
    for (k, part) in bytes.chunks(400).enumerate() {
        writer.write(part, STARTED + 0.08 * (k + 1) as f64);
    }
    writer.close().unwrap();
}

/// The lines the library's analyzer gives for `rows` pushed in one call from sample 0, as
/// JSON values: the independent path the engine's lines are compared with.
pub fn direct(
    rows: &[[f64; 4]],
    config: open_eno::analysis::pipeline::Config,
) -> Vec<serde_json::Value> {
    open_eno::analysis::pipeline::Analyzer::new(config)
        .push(0, rows)
        .unwrap()
        .iter()
        .map(|line| serde_json::to_value(line).unwrap())
        .collect()
}

pub mod app;
pub mod demo;
pub mod session;
