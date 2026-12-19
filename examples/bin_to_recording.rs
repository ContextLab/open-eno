//! Write a recording folder from a file of captured bytes.
//!
//!     cargo run --example bin_to_recording -- <capture.bin> <folder>
//!
//! The bytes go to a `RecordingWriter` 400 at a time, as if each read had
//! arrived 0.1 s after the one before, in a recording with no participant
//! label that started at Unix time 0.0. The folder then holds what a live
//! recording of the same bytes would: `raw.bin`, `meta.json`, `markers.jsonl`,
//! `clock.jsonl` and `recording.bdf`. Nothing is read from a headset.
//!
//! `scripts/analysis/reference.py` reads such a folder; the two analysis
//! fixtures `worn_cues_40s.json` and `desk_6min.json` in
//! `tests/fixtures/analysis/` are made this way.

use open_eno::record::RecordingWriter;
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: bin_to_recording <capture.bin> <folder>";
/// Bytes given to the writer in one call: 20 packets.
const BYTES_PER_WRITE: usize = 400;
/// Seconds between one call and the next.
const SECONDS_PER_WRITE: f64 = 0.1;

fn run(capture: &Path, folder: &Path) -> std::io::Result<u64> {
    let bytes = std::fs::read(capture)?;
    let mut writer = RecordingWriter::create(folder, None, 0.0)?;
    for (i, part) in bytes.chunks(BYTES_PER_WRITE).enumerate() {
        writer.write(part, i as f64 * SECONDS_PER_WRITE);
    }
    Ok(writer.close()?.samples)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [capture, folder] = args.as_slice() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match run(Path::new(capture), Path::new(folder)) {
        Ok(samples) => {
            println!("{samples} samples written to {folder}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("bin_to_recording: {e}");
            ExitCode::FAILURE
        }
    }
}
