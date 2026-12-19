//! The demo recordings of the screens' tests: synthesized from the library's test signals,
//! encoded as the headset's packets and written by the library's own writer. Nothing here is
//! committed; the folders are made under the test build's temporary folder.

use std::f64::consts::TAU;
use std::ops::Range;
use std::path::{Path, PathBuf};

use open_eno::packet::{Decoder, Event, Sample, MICROVOLTS_PER_COUNT};
use open_eno::record::RecordingWriter;

use super::{fixture, signals};

/// Samples in the demo: 300 s at 250 a second.
pub const SAMPLES: usize = 75_000;
/// The samples left out of the demo, as lost: seconds 251 to 280.
pub const LOST: Range<usize> = 62_500..70_000;
/// Monday 14 December 2026, 10:05 UTC.
pub const DEMO_START: f64 = 1_797_242_700.0;
/// Sunday 20 December 2026, 23:58 UTC.
pub const DEMO_LATE_START: f64 = 1_797_811_080.0;

/// The demo's rows in channel order A2, A1, C4, C3: noise with a lagged shared source times
/// 5, and on C4 and C3 a 6 Hz tone of amplitude 10, a 10 Hz tone of 20 (60 from second 200
/// to 240) and a 20 Hz tone of 30 from second 90 to 150 and otherwise 9 or 11 as the tens of
/// the second are even or odd.
pub fn rows() -> Vec<[f64; 4]> {
    let mut rows = signals::lagged_noise(1, SAMPLES);
    for (i, row) in rows.iter_mut().enumerate() {
        for value in row.iter_mut() {
            *value *= 5.0;
        }
        let s = i / 250;
        let t = i as f64 / 250.0;
        let alpha = if (200..240).contains(&s) { 60.0 } else { 20.0 };
        let beta = if (90..150).contains(&s) {
            30.0
        } else if (s / 10) % 2 == 0 {
            9.0
        } else {
            11.0
        };
        let tones = 10.0 * (TAU * 6.0 * t).sin()
            + alpha * (TAU * 10.0 * t).sin()
            + beta * (TAU * 20.0 * t).sin();
        row[2] += tones;
        row[3] += tones;
    }
    rows
}

/// `rows` as the headset's ordinary packets, the counter being the row's number (wrapping),
/// with the rows of `lost` left out: the inverse of the library's `parse_packet`.
pub fn encode(rows: &[[f64; 4]], lost: Range<usize>) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(rows.len() * 20);
    for (n, row) in rows.iter().enumerate() {
        if lost.contains(&n) {
            continue;
        }
        bytes.extend_from_slice(&[0x62, 0x53]);
        bytes.extend_from_slice(&(n as u16).to_be_bytes());
        for (channel, microvolts) in row.iter().enumerate() {
            let count = (microvolts / MICROVOLTS_PER_COUNT).round() as i32;
            bytes.extend_from_slice(&count.to_be_bytes()[1..]);
            bytes.push(0x10 + channel as u8);
        }
    }
    bytes
}

/// Every sample `decoder` gives for `bytes`.
pub fn decode_all(decoder: &mut Decoder, bytes: &[u8]) -> Vec<Sample> {
    let mut events = decoder.push(bytes);
    events.extend(decoder.finish());
    events
        .into_iter()
        .filter_map(|event| match event {
            Event::Sample(sample) => Some(sample),
            Event::Lost { .. } => None,
        })
        .collect()
}

/// A recording folder `dir` holding `bytes`, begun at `started`, written through the
/// library's writer 400 bytes at a time, each read 0.08 s after the one before.
pub fn write(dir: &Path, bytes: &[u8], started: f64) {
    let mut writer = RecordingWriter::create(dir, None, started).unwrap();
    for (k, part) in bytes.chunks(400).enumerate() {
        writer.write(part, started + 0.08 * (k + 1) as f64);
    }
    writer.close().unwrap();
}

/// The recording folders the screens' tests play.
pub struct Recordings {
    pub demo: PathBuf,
    pub demo_late: PathBuf,
    pub desk: PathBuf,
    /// The demo cut at second 120 into two recordings.
    pub demo_first: PathBuf,
    pub demo_second: PathBuf,
}

/// Write them all into `dir`.
pub fn write_all(dir: &Path) -> Recordings {
    let rows = rows();
    let bytes = encode(&rows, LOST);
    let made = Recordings {
        demo: dir.join("demo"),
        demo_late: dir.join("demo-late"),
        desk: dir.join("desk"),
        demo_first: dir.join("demo-first"),
        demo_second: dir.join("demo-second"),
    };
    write(&made.demo, &bytes, DEMO_START);
    write(&made.demo_late, &bytes, DEMO_LATE_START);
    write(&made.desk, &fixture("desk_6min.bin"), DEMO_START + 7200.0);
    let cut = 120 * 250;
    write(
        &made.demo_first,
        &encode(&rows[..cut], 0..0),
        DEMO_START + 14_400.0,
    );
    let lost = LOST.start - cut..LOST.end - cut;
    write(
        &made.demo_second,
        &encode(&rows[cut..], lost),
        DEMO_START + 14_550.0,
    );
    made
}
