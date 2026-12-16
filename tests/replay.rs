//! Tests for reading a recording folder back, using real captured bytes.

mod common;

use common::temp::TempDir;
use common::{fixture, PushAll};
use open_eno::packet::{Decoder, Event};
use open_eno::record::RecordingWriter;
use open_eno::replay::{read_recording, replay, ReadError};
use std::path::Path;
use std::time::Instant;

const STARTED: f64 = 1_795_000_000.25;

fn write_recording(dir: &Path, bytes: &[u8]) {
    let mut writer = RecordingWriter::create(dir, Some("P01"), STARTED).unwrap();
    for (i, piece) in bytes.chunks(400).enumerate() {
        if i == 10 {
            writer.mark("first", STARTED + 1.0);
        }
        if i == 40 {
            writer.mark("second", STARTED + 4.0);
        }
        writer.write(piece, STARTED + 0.5 + i as f64 * 0.1);
    }
    writer.close().unwrap();
}

fn decoded_rows(bytes: &[u8]) -> Vec<[f64; 4]> {
    Decoder::new()
        .push_all(bytes.to_vec())
        .into_iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(s.microvolts),
            Event::Lost { .. } => None,
        })
        .collect()
}

#[test]
fn read_recording_returns_the_decoder_rows_and_both_markers() {
    let input = fixture("start_6s.bin");
    let dir = TempDir::new("replay-read");
    write_recording(&dir, &input);
    let rec = read_recording(&dir).unwrap();
    assert_eq!(rec.data.len(), 1409);
    assert_eq!(rec.data, decoded_rows(&input));
    assert_eq!(rec.markers.len(), 2);
    assert_eq!(rec.markers[0].label, "first");
    assert_eq!(rec.markers[1].label, "second");
    assert!(rec.markers[0].sample < rec.markers[1].sample);
    assert!(rec.lost_runs.is_empty());
    assert!(rec.meta.finished);
    assert_eq!(rec.meta.samples, 1409);
}

#[test]
fn read_recording_reports_lost_runs() {
    let input = common::damaged_capture();
    let dir = TempDir::new("replay-lost");
    write_recording(&dir, &input);
    let rec = read_recording(&dir).unwrap();
    let mut decoder = Decoder::new();
    let expected: Vec<(u64, u64)> = decoder
        .push(&input)
        .into_iter()
        .filter_map(|e| match e {
            Event::Lost { at_index, count } => Some((at_index, count)),
            Event::Sample(_) => None,
        })
        .collect();
    assert!(!expected.is_empty());
    assert_eq!(rec.lost_runs, expected);
    assert_eq!(rec.meta.lost, decoder.lost());
    assert_eq!(rec.data.len() as u64 + rec.meta.lost, decoder.samples());
}

#[test]
fn replay_without_waiting_yields_the_same_rows_in_chunks() {
    let input = fixture("start_6s.bin");
    let dir = TempDir::new("replay-fast");
    write_recording(&dir, &input);
    let replay = replay(&dir, false, 25).unwrap();
    assert_eq!(replay.meta().samples, 1409);
    assert_eq!(replay.markers().len(), 2);
    let chunks: Vec<_> = replay.collect();
    assert!(chunks.iter().all(|c| c.data.len() <= 25));
    assert!(chunks[..chunks.len() - 1]
        .iter()
        .all(|c| c.data.len() == 25));
    let rows: Vec<[f64; 4]> = chunks.iter().flat_map(|c| c.data.clone()).collect();
    assert_eq!(rows, decoded_rows(&input));
    assert!(chunks.windows(2).all(|w| w[0].time <= w[1].time));
    assert_eq!(chunks[0].first_sample, 0);
}

#[test]
fn realtime_replay_of_two_seconds_takes_about_two_seconds() {
    let input = fixture("start_6s.bin");
    let dir = TempDir::new("replay-realtime");
    write_recording(&dir, &input);
    let replay = replay(&dir, true, 25).unwrap();
    let started = Instant::now();
    // 20 chunks of 25 samples = 500 samples = 2 s at 250 Hz.
    let chunks: Vec<_> = replay.take(20).collect();
    let took = started.elapsed().as_secs_f64();
    assert_eq!(chunks.len(), 20);
    assert!((1.8..=2.6).contains(&took), "took {took} s");
}

#[test]
fn folder_without_meta_json_is_missing() {
    let dir = TempDir::new("replay-missing");
    std::fs::write(dir.join("raw.bin"), fixture("start_6s.bin")).unwrap();
    match read_recording(&dir) {
        Err(ReadError::Missing(p)) => assert!(p.ends_with("meta.json")),
        other => panic!("expected Missing, got {:?}", other.err()),
    }
    match replay(&dir, false, 25) {
        Err(ReadError::Missing(p)) => assert!(p.ends_with("meta.json")),
        other => panic!("expected Missing, got {:?}", other.err()),
    }
}

#[test]
fn damaged_meta_json_is_bad_meta() {
    let dir = TempDir::new("replay-badmeta");
    std::fs::write(dir.join("raw.bin"), b"").unwrap();
    std::fs::write(dir.join("meta.json"), b"{\"format\": \"something else\"}").unwrap();
    assert!(matches!(read_recording(&dir), Err(ReadError::BadMeta(_))));
}

/// Pieces of 400 bytes (20 packets, 0.08 s of samples) arrive 0.08 s apart.
fn write_paced(dir: &Path, bytes: &[u8], start: f64) {
    let mut writer = RecordingWriter::create(dir, None, start).unwrap();
    for (i, piece) in bytes.chunks(400).enumerate() {
        writer.write(piece, start + 0.08 * (i + 1) as f64);
    }
    writer.close().unwrap();
}

#[test]
fn damaged_capture_counts_lost_samples_in_positions() {
    let input = common::damaged_capture();
    let dir = TempDir::new("replay-damaged");
    write_recording(&dir, &input);
    let rec = read_recording(&dir).unwrap();
    assert_eq!(rec.meta.samples, 9996);
    assert_eq!(rec.meta.lost, 5);
    assert_eq!(rec.data.len(), 9991);
    assert_eq!(rec.lost_runs, vec![(1000, 3), (5000, 2)]);
}

#[test]
fn replayed_chunk_times_follow_clock_jsonl() {
    let input = fixture("start_6s.bin");
    let start = 1_795_000_100.0;
    let dir = TempDir::new("replay-clock");
    write_paced(&dir, &input, start);
    let chunks: Vec<_> = replay(&dir, false, 25).unwrap().collect();
    assert!(chunks.windows(2).all(|w| w[0].time <= w[1].time));
    for c in &chunks {
        let expected = start + c.first_sample as f64 / 250.0;
        assert!(
            (c.time - expected).abs() < 0.05,
            "chunk at sample {}: {} vs {}",
            c.first_sample,
            c.time,
            expected
        );
    }
    // The times come from the clock file, not from started_unix alone.
    let first = &chunks[0];
    assert!((first.time - start).abs() > 1e-9);
}

#[test]
fn replay_without_clock_jsonl_uses_nominal_times() {
    let input = fixture("start_6s.bin");
    let dir = TempDir::new("replay-noclock");
    write_paced(&dir, &input, STARTED);
    std::fs::remove_file(dir.join("clock.jsonl")).unwrap();
    let replay = replay(&dir, false, 25).unwrap();
    assert!(replay.clock_error().is_none());
    let chunks: Vec<_> = replay.collect();
    assert_eq!(chunks.len(), 57);
    for c in &chunks {
        assert_eq!(c.time, STARTED + c.first_sample as f64 / 250.0);
    }
}

/// A real failing read: `raw.bin` is a folder, which opens but cannot be read.
#[cfg(unix)]
#[test]
fn unreadable_raw_bin_is_an_error_not_a_clean_end() {
    let dir = TempDir::new("replay-readerr");
    write_recording(&dir, &fixture("start_6s.bin"));
    std::fs::remove_file(dir.join("raw.bin")).unwrap();
    std::fs::create_dir(dir.join("raw.bin")).unwrap();

    assert!(matches!(read_recording(&dir), Err(ReadError::Io(_))));

    let mut replay = replay(&dir, false, 25).unwrap();
    assert!(replay.read_error().is_none());
    assert!(replay.next().is_none());
    assert!(replay.read_error().is_some());
}

#[test]
fn clean_replay_has_no_read_error() {
    let dir = TempDir::new("replay-clean");
    write_recording(&dir, &fixture("start_6s.bin"));
    let mut replay = replay(&dir, false, 25).unwrap();
    while replay.next().is_some() {}
    assert!(replay.read_error().is_none());
}

#[test]
fn an_unclosed_recording_with_a_cut_short_clock_line_replays_every_row() {
    // As after a crash: the writer is never closed, and the last line of
    // clock.jsonl was cut short in the middle.
    let input = fixture("start_6s.bin");
    let dir = TempDir::new("replay-cut-clock");
    let mut writer = RecordingWriter::create(&dir, None, STARTED).unwrap();
    for (i, piece) in input.chunks(400).enumerate() {
        writer.write(piece, STARTED + 0.08 * (i + 1) as f64);
    }
    drop(writer);
    let clock = dir.join("clock.jsonl");
    let text = std::fs::read_to_string(&clock).unwrap();
    let whole_lines = text.lines().count();
    assert!(whole_lines >= 3, "{text}");
    let cut = &text[..text.len() - 1 - text.lines().last().unwrap().len() / 2];
    assert!(!cut.ends_with('\n'));
    std::fs::write(&clock, cut).unwrap();

    let expected = decoded_rows(&input);
    assert_eq!(expected.len(), 1409);
    let mut replay = replay(&dir, false, 25).unwrap();
    assert!(!replay.meta().finished);
    assert_eq!(
        replay.clock_error(),
        Some(format!("line {whole_lines}: cut short").as_str())
    );
    let chunks: Vec<_> = replay.by_ref().collect();
    assert!(replay.read_error().is_none());
    let rows: Vec<[f64; 4]> = chunks.iter().flat_map(|c| c.data.clone()).collect();
    assert_eq!(rows, expected);
    assert!(chunks.windows(2).all(|w| w[0].time <= w[1].time));
    // The lines before the cut still give the times.
    for c in &chunks {
        let nominal = STARTED + 0.08 + c.first_sample as f64 / 250.0;
        assert!((c.time - nominal).abs() < 0.2, "{} vs {nominal}", c.time);
    }

    let rec = read_recording(&dir).unwrap();
    assert_eq!(rec.data, expected);
}
