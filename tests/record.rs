//! Tests for the recording folder, using real captured bytes.

mod common;

use common::fixture;
use common::temp::TempDir;
use open_eno::packet::Decoder;
use open_eno::record::{folder_changed, Marker, Meta, RecordingWriter};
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

/// Byte offset of packet `n` of `worn_cues_40s.bin` (packet n is sample n).
fn worn_at(n: usize) -> usize {
    7 + 20 * n
}

/// The decoder's rows for `bytes`, held packets released at the end.
fn all_rows(bytes: &[u8]) -> Vec<[f64; 4]> {
    let mut d = Decoder::new();
    let mut events = d.push(bytes);
    events.extend(d.finish());
    events
        .into_iter()
        .filter_map(|e| match e {
            open_eno::packet::Event::Sample(s) => Some(s.microvolts),
            open_eno::packet::Event::Lost { .. } => None,
        })
        .collect()
}

#[test]
fn a_short_recording_joined_mid_stream_keeps_every_sample() {
    // Starts inside packet 3000 of a stream and holds the next 100 whole
    // packets: fewer than the 250 the decoder holds back at a joined start.
    let bytes = fixture("worn_cues_40s.bin");
    let input = &bytes[worn_at(3000) + 5..worn_at(3101)];
    let dir = TempDir::new("record-short-joined");
    let mut writer = RecordingWriter::create(&dir, None, STARTED).unwrap();
    for (i, piece) in input.chunks(400).enumerate() {
        writer.write(piece, STARTED + 0.1 * (i + 1) as f64);
    }
    let meta = writer.close().unwrap();
    assert_eq!(meta.samples, 100);
    assert_eq!(meta.lost, 0);

    let expected = all_rows(input);
    assert_eq!(expected.len(), 100);
    let rec = open_eno::replay::read_recording(&dir).unwrap();
    assert_eq!(rec.data.len(), 100);
    assert_eq!(rec.data, expected);
    assert!(rec.lost_runs.is_empty());

    let replayed: Vec<[f64; 4]> = open_eno::replay::replay(&dir, false, 25)
        .unwrap()
        .flat_map(|c| c.data)
        .collect();
    assert_eq!(replayed, expected);

    // The BDF holds the 100 samples, then padding to a whole second.
    let bdf = common::bdf::read_bdf(&dir.join("recording.bdf"));
    assert_eq!(bdf.records, 1);
    assert_eq!(bdf.real_len(250.0), 100);
    for (ch, column) in bdf.data.iter().enumerate() {
        for (row, value) in expected.iter().enumerate() {
            let count = (value[ch] / open_eno::packet::MICROVOLTS_PER_COUNT).round() as i32;
            assert_eq!(column[row], count, "channel {ch} row {row}");
        }
    }

    // The clock file ends at the last sample position.
    let text = std::fs::read_to_string(dir.join("clock.jsonl")).unwrap();
    let last: serde_json::Value = serde_json::from_str(text.lines().last().unwrap()).unwrap();
    assert_eq!(last["sample"], 100);
}

#[test]
fn marks_in_the_first_second_of_a_joined_recording_get_their_sample() {
    // Joined inside packet 3000; a marker after 100, 200, 300 and 400 whole
    // packets. The first three fall while the decoder holds packets back.
    let bytes = fixture("worn_cues_40s.bin");
    let start = worn_at(3000) + 5;
    let dir = TempDir::new("record-joined-marks");
    let mut writer = RecordingWriter::create(&dir, None, STARTED).unwrap();
    writer.write(&bytes[start..worn_at(3001)], STARTED);
    let mut returned = Vec::new();
    for k in 0..4 {
        let from = worn_at(3001 + 100 * k);
        writer.write(&bytes[from..from + 2000], STARTED + 0.4 * (k + 1) as f64);
        returned.push(writer.mark(&format!("after {}", 100 * (k + 1)), STARTED + 1.0));
    }
    assert_eq!(returned, vec![100, 200, 300, 400]);
    let meta = writer.close().unwrap();
    assert_eq!(meta.samples, 400);

    let rec = open_eno::replay::read_recording(&dir).unwrap();
    let at: Vec<u64> = rec.markers.iter().map(|m| m.sample).collect();
    assert_eq!(at, vec![100, 200, 300, 400]);
    assert_eq!(rec.data.len(), 400);
    // Marker k sits on the packet that came right after it.
    let reference = all_rows(&bytes);
    for &sample in &at[..3] {
        assert_eq!(rec.data[sample as usize], reference[3001 + sample as usize]);
    }
}

#[test]
fn a_marker_at_the_start_is_at_sample_zero_whenever_it_is_placed() {
    // Something that held from the recording's first sample, written down
    // later: after 1000 bytes have been taken, the marker is still at 0.
    let bytes = fixture("worn_cues_40s.bin");
    let dir = TempDir::new("record-mark-at-start");
    let mut writer = RecordingWriter::create(&dir, None, STARTED).unwrap();
    writer.write(&bytes[..20_000], STARTED + 0.5);
    let reached = writer.mark("later", STARTED + 0.6);
    assert!(reached > 0);
    writer.mark_at_start("from the start", STARTED + 0.7);
    writer.write(&bytes[20_000..40_000], STARTED + 1.0);
    writer.close().unwrap();

    let rec = open_eno::replay::read_recording(&dir).unwrap();
    assert_eq!(
        rec.markers,
        vec![
            Marker {
                label: "later".into(),
                sample: reached,
                unix_time: STARTED + 0.6
            },
            Marker {
                label: "from the start".into(),
                sample: 0,
                unix_time: STARTED + 0.7
            },
        ]
    );
    // The export takes markers in any order.
    assert!(dir.join("recording.bdf").exists());
}

/// A writer with the whole fixture written, not yet closed.
fn written(dir: &Path) -> RecordingWriter {
    let mut writer = RecordingWriter::create(dir, Some("P01"), STARTED).unwrap();
    for (i, piece) in fixture("start_6s.bin").chunks(400).enumerate() {
        writer.write(piece, STARTED + 0.5 + i as f64 * 0.1);
    }
    writer
}

/// The names in `dir`, sorted.
fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn a_folder_swapped_for_another_folder_is_not_closed_into() {
    let tmp = TempDir::new("record-swap-dir");
    let dir = tmp.join("rec");
    let writer = written(&dir);
    let away = tmp.join("away");
    std::fs::rename(&dir, &away).unwrap();
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("theirs.txt"), "theirs").unwrap();
    let error = writer.close().unwrap_err();
    assert!(folder_changed(&error), "{error}");
    assert!(
        !error.to_string().contains(tmp.to_str().unwrap()),
        "{error}"
    );
    assert_eq!(names_in(&dir), ["theirs.txt"]);
    // The folder the recording was begun in holds a recording never closed.
    assert_eq!(read_meta(&away)["finished"], false);
    assert!(!away.join("recording.bdf").exists());
    assert!(!away.join("meta.json.tmp").exists());
}

#[cfg(unix)]
#[test]
fn a_folder_swapped_for_a_link_is_not_closed_into() {
    let tmp = TempDir::new("record-swap-link");
    let dir = tmp.join("rec");
    let writer = written(&dir);
    let away = tmp.join("away");
    std::fs::rename(&dir, &away).unwrap();
    // The name now leads back to the very same folder, through a link.
    std::os::unix::fs::symlink(&away, &dir).unwrap();
    let error = writer.close().unwrap_err();
    assert!(folder_changed(&error), "{error}");
    assert_eq!(read_meta(&away)["finished"], false);
    assert!(!away.join("recording.bdf").exists());
}

#[cfg(unix)]
#[test]
fn a_link_is_refused_as_a_recording_folder() {
    let tmp = TempDir::new("record-link-target");
    let outside = tmp.join("outside");
    std::fs::create_dir(&outside).unwrap();
    let dir = tmp.join("rec");
    std::os::unix::fs::symlink(&outside, &dir).unwrap();
    let error = RecordingWriter::create(&dir, None, STARTED).err().unwrap();
    assert!(error.to_string().contains("link"), "{error}");
    assert!(names_in(&outside).is_empty());
}

#[cfg(unix)]
#[test]
fn links_placed_under_the_closing_files_names_are_not_followed() {
    let tmp = TempDir::new("record-file-links");
    // What an ordinary close gives, to compare with.
    let plain = tmp.join("plain");
    written(&plain).close().unwrap();

    let outside = tmp.join("outside");
    std::fs::create_dir(&outside).unwrap();
    let dir = tmp.join("rec");
    let writer = written(&dir);
    for name in [
        "meta.json",
        "meta.json.tmp",
        "recording.bdf",
        "recording.bdf.tmp",
    ] {
        let target = outside.join(name);
        std::fs::write(&target, "theirs").unwrap();
        let _ = std::fs::remove_file(dir.join(name));
        std::os::unix::fs::symlink(&target, dir.join(name)).unwrap();
    }
    writer.close().unwrap();
    for name in [
        "meta.json",
        "meta.json.tmp",
        "recording.bdf",
        "recording.bdf.tmp",
    ] {
        assert_eq!(
            std::fs::read(outside.join(name)).unwrap(),
            b"theirs",
            "{name}"
        );
    }
    // The recording's own files took the names, with the bytes of an ordinary close.
    for name in [
        "meta.json",
        "recording.bdf",
        "raw.bin",
        "clock.jsonl",
        "markers.jsonl",
    ] {
        let meta = std::fs::symlink_metadata(dir.join(name)).unwrap();
        assert!(meta.file_type().is_file(), "{name}");
        assert_eq!(
            std::fs::read(dir.join(name)).unwrap(),
            std::fs::read(plain.join(name)).unwrap(),
            "{name}"
        );
    }
    assert_eq!(names_in(&dir), names_in(&plain));
}
