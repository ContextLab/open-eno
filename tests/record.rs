//! Tests for the recording folder, using real captured bytes.

mod common;

use common::fixture;
use common::temp::TempDir;
use open_eno::packet::Decoder;
use open_eno::record::{Marker, Meta, RecordingWriter};
use std::path::Path;

const FILES: [&str; 4] = ["raw.bin", "meta.json", "markers.jsonl", "clock.jsonl"];
const STARTED: f64 = 1_795_000_000.25;

/// Writes the fixture in 400-byte pieces with marks after pieces 10 and 40.
/// Returns the sample numbers the decoder had reached at the marks.
fn record(dir: &Path, bytes: &[u8], close: bool) -> (Vec<u64>, Option<Meta>) {
    let mut writer = RecordingWriter::create(dir, Some("P01"), STARTED).unwrap();
    let mut decoder = Decoder::new();
    let mut reached = Vec::new();
    for (i, piece) in bytes.chunks(400).enumerate() {
        if i == 10 || i == 40 {
            let label = if i == 10 { "first" } else { "second" };
            let returned = writer.mark(label, STARTED + 1.0 + i as f64);
            reached.push(decoder.samples());
            assert_eq!(returned, decoder.samples());
        }
        writer.write(piece, STARTED + 0.5 + i as f64 * 0.1);
        decoder.push(piece);
    }
    let meta = if close {
        Some(writer.close().unwrap())
    } else {
        drop(writer);
        None
    };
    (reached, meta)
}

fn read_meta(dir: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(dir.join("meta.json")).unwrap()).unwrap()
}

#[test]
fn closed_recording_has_the_files_and_the_bytes() {
    let input = fixture("start_6s.bin");
    let dir = TempDir::new("record-full");
    let (reached, meta) = record(&dir, &input, true);

    for name in FILES {
        assert!(dir.join(name).is_file(), "{name} missing");
    }
    assert!(dir.join("recording.bdf").is_file(), "recording.bdf missing");
    assert_eq!(std::fs::read(dir.join("raw.bin")).unwrap(), input);

    let on_disk = read_meta(&dir);
    assert_eq!(on_disk["finished"], true);
    assert_eq!(on_disk["samples"], 1409);
    assert_eq!(on_disk["lost"], 0);
    assert_eq!(on_disk["format"], "open-eno-recording");
    assert_eq!(on_disk["version"], 1);
    assert_eq!(on_disk["device"], "enophone");
    assert_eq!(on_disk["sample_rate"], 250.0);
    assert_eq!(
        on_disk["channels"],
        serde_json::json!(["A2", "A1", "C4", "C3"])
    );
    assert_eq!(on_disk["participant"], "P01");
    assert_eq!(on_disk["started_unix"], STARTED);
    let meta = meta.unwrap();
    assert!(meta.finished);
    assert_eq!(meta.samples, 1409);
    assert_eq!(meta.lost, 0);
    assert_eq!(meta.participant.as_deref(), Some("P01"));

    let text = std::fs::read_to_string(dir.join("markers.jsonl")).unwrap();
    let markers: Vec<Marker> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(markers.len(), 2);
    assert_eq!(markers[0].label, "first");
    assert_eq!(markers[1].label, "second");
    assert_eq!(markers[0].sample, reached[0]);
    assert_eq!(markers[1].sample, reached[1]);
    assert!(markers[0].sample < markers[1].sample);
    assert_eq!(markers[0].unix_time, STARTED + 11.0);

    // About one clock line a second, plus the end.
    let text = std::fs::read_to_string(dir.join("clock.jsonl")).unwrap();
    let lines: Vec<serde_json::Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines[0]["sample"], 0);
    let samples: Vec<u64> = lines
        .iter()
        .map(|l| l["sample"].as_u64().unwrap())
        .collect();
    assert!(samples.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(samples[1], 250);
    assert_eq!(*samples.last().unwrap(), 1409);
    let times: Vec<f64> = lines
        .iter()
        .map(|l| l["unix_time"].as_f64().unwrap())
        .collect();
    assert!(times.windows(2).all(|w| w[0] <= w[1]));
    assert!(times[0] > STARTED);
}

#[test]
fn marker_before_any_sample_is_sample_zero() {
    let dir = TempDir::new("record-zero");
    let mut writer = RecordingWriter::create(&dir, None, STARTED).unwrap();
    assert_eq!(writer.mark("early", STARTED), 0);
    let meta = writer.close().unwrap();
    assert_eq!(meta.samples, 0);
    assert_eq!(meta.participant, None);
}

#[test]
fn second_create_fails_and_changes_nothing() {
    let dir = TempDir::new("record-twice");
    record(&dir, &fixture("start_6s.bin"), true);
    let before: Vec<Vec<u8>> = FILES
        .iter()
        .map(|n| std::fs::read(dir.join(n)).unwrap())
        .collect();
    let err = RecordingWriter::create(&dir, Some("other"), 5.0)
        .err()
        .unwrap();
    assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
    let after: Vec<Vec<u8>> = FILES
        .iter()
        .map(|n| std::fs::read(dir.join(n)).unwrap())
        .collect();
    assert_eq!(before, after);
}

#[test]
fn a_lone_bdf_file_also_refuses_and_nothing_is_created() {
    let dir = TempDir::new("record-bdf");
    std::fs::write(dir.join("recording.bdf"), b"x").unwrap();
    let err = RecordingWriter::create(&dir, None, 1.0).err().unwrap();
    assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(std::fs::read_dir(&*dir).unwrap().count(), 1);
}

#[test]
fn create_makes_missing_parent_folders() {
    let dir = TempDir::new("record-parents");
    let inner = dir.join("a").join("b");
    let writer = RecordingWriter::create(&inner, None, 1.0).unwrap();
    writer.close().unwrap();
    assert!(inner.join("meta.json").is_file());
}

#[test]
fn recording_dropped_without_close_keeps_every_byte() {
    let input = fixture("start_6s.bin");
    let dir = TempDir::new("record-dropped");
    record(&dir, &input, false);
    assert_eq!(read_meta(&dir)["finished"], false);
    assert_eq!(std::fs::read(dir.join("raw.bin")).unwrap(), input);
}
