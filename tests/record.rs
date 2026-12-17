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

/// A symbolic link named `name` in `dir` that points at a new file outside
/// it holding `contents` (which also names it); returns the file's path.
#[cfg(unix)]
fn plant_link(dir: &Path, outside: &Path, name: &str, contents: &[u8]) -> std::path::PathBuf {
    let victim = outside.join(format!("victim-{}", String::from_utf8_lossy(contents)));
    assert!(!victim.exists());
    std::fs::write(&victim, contents).unwrap();
    let link = dir.join(name);
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(&victim, &link).unwrap();
    assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
    victim
}

#[cfg(unix)]
#[test]
fn a_symlink_named_like_a_temporary_file_is_not_followed() {
    let input = fixture("start_6s.bin");
    let dir = TempDir::new("record-symlink");
    let outside = TempDir::new("record-symlink-outside");

    // Planted before the recording is created.
    let first = plant_link(&dir, &outside, "meta.json.tmp", b"keep me 1");
    let mut writer = RecordingWriter::create(&dir, Some("P01"), STARTED).unwrap();
    assert_eq!(std::fs::read(&first).unwrap(), b"keep me 1");
    let meta = dir.join("meta.json");
    assert!(meta.symlink_metadata().unwrap().file_type().is_file());
    assert_eq!(read_meta(&dir)["finished"], false);
    assert!(dir.join("meta.json.tmp").symlink_metadata().is_err());

    // Planted again, for both temporary files, before the recording is closed.
    writer.write(&input, STARTED + 1.0);
    let second = plant_link(&dir, &outside, "meta.json.tmp", b"keep me 2");
    let third = plant_link(&dir, &outside, "recording.bdf.tmp", b"keep me 3");
    let closed = writer.close().unwrap();
    assert_eq!(std::fs::read(&first).unwrap(), b"keep me 1");
    assert_eq!(std::fs::read(&second).unwrap(), b"keep me 2");
    assert_eq!(std::fs::read(&third).unwrap(), b"keep me 3");

    assert!(meta.symlink_metadata().unwrap().file_type().is_file());
    let on_disk: Meta = serde_json::from_slice(&std::fs::read(&meta).unwrap()).unwrap();
    assert_eq!(on_disk, closed);
    assert!(on_disk.finished);
    assert_eq!(on_disk.samples, 1409);

    let bdf = dir.join("recording.bdf");
    assert!(bdf.symlink_metadata().unwrap().file_type().is_file());
    let direct = outside.join("direct.bdf");
    let rec = open_eno::replay::read_recording(&dir).unwrap();
    open_eno::bdf::write_bdf(&direct, &rec).unwrap();
    assert_eq!(
        std::fs::read(&bdf).unwrap(),
        std::fs::read(&direct).unwrap()
    );
    assert_eq!(common::bdf::read_bdf(&bdf).real_len(250.0), 1409);
    for name in ["meta.json.tmp", "recording.bdf.tmp"] {
        assert!(dir.join(name).symlink_metadata().is_err(), "{name} left");
    }
}

#[test]
fn clock_jsonl_has_no_lines_for_lost_samples() {
    // 40 real packets with counters 30000 apart: 1,170,001 sample positions,
    // 40 of them received. A line for every 250 positions would be 4681
    // lines from 800 bytes.
    let bytes = fixture("worn_cues_40s.bin");
    let mut input = Vec::new();
    for n in 0..40usize {
        let mut packet = bytes[worn_at(n)..worn_at(n + 1)].to_vec();
        packet[2..4].copy_from_slice(&((n as u32 * 30000 % 65536) as u16).to_be_bytes());
        input.extend_from_slice(&packet);
    }
    let dir = TempDir::new("record-clock-gaps");
    let mut writer = RecordingWriter::create(&dir, None, STARTED).unwrap();
    for (i, piece) in input.chunks(100).enumerate() {
        writer.write(piece, STARTED + 1.0 + 0.02 * i as f64);
    }
    // The export is refused (too many lost samples); the clock file is whole.
    assert!(writer.close().is_err());

    let text = std::fs::read_to_string(dir.join("clock.jsonl")).unwrap();
    let lines: Vec<serde_json::Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let samples: Vec<u64> = lines
        .iter()
        .map(|l| l["sample"].as_u64().unwrap())
        .collect();
    // At most one line for each sample received, and the one at the end.
    assert!(samples.len() <= 41, "{} lines", samples.len());
    assert_eq!(samples[0], 0);
    assert_eq!(*samples.last().unwrap(), 39 * 30000 + 1);
    assert!(samples.windows(2).all(|w| w[0] < w[1]));
    // Every line but the last is at a sample that arrived: n x 30000.
    for &sample in &samples[..samples.len() - 1] {
        assert_eq!(sample % 30000, 0, "line at lost sample {sample}");
    }
    let times: Vec<f64> = lines
        .iter()
        .map(|l| l["unix_time"].as_f64().unwrap())
        .collect();
    assert!(times.windows(2).all(|w| w[0] <= w[1]));

    let rec = open_eno::replay::read_recording(&dir).unwrap();
    assert_eq!(rec.data.len(), 40);
    let replay = open_eno::replay::replay(&dir, false, 25).unwrap();
    assert!(replay.clock_error().is_none());
    assert_eq!(replay.map(|c| c.data.len()).sum::<usize>(), 40);
}

#[test]
fn a_clock_line_due_at_a_lost_sample_goes_to_the_next_sample_received() {
    // Packets 249..252 of the stream are missing, so sample 250, where the
    // second clock line belongs, never arrived: the line is at 252.
    let bytes = fixture("worn_cues_40s.bin");
    let mut input = bytes[..worn_at(249)].to_vec();
    input.extend_from_slice(&bytes[worn_at(252)..worn_at(1100)]);
    let dir = TempDir::new("record-clock-shift");
    let mut writer = RecordingWriter::create(&dir, None, STARTED).unwrap();
    for (i, piece) in input.chunks(400).enumerate() {
        writer.write(piece, STARTED + 1.0 + 0.08 * i as f64);
    }
    let meta = writer.close().unwrap();
    assert_eq!((meta.samples, meta.lost), (1100, 3));
    let text = std::fs::read_to_string(dir.join("clock.jsonl")).unwrap();
    let samples: Vec<u64> = text
        .lines()
        .map(|l| {
            serde_json::from_str::<serde_json::Value>(l).unwrap()["sample"]
                .as_u64()
                .unwrap()
        })
        .collect();
    assert_eq!(samples, [0, 252, 500, 750, 1000, 1100]);
}

/// Everything under `dir`, as sorted (relative path, contents) pairs;
/// directories have `None`. Links are not followed.
fn tree(dir: &Path) -> Vec<(String, Option<Vec<u8>>)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Option<Vec<u8>>)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.strip_prefix(root).unwrap().display().to_string();
            if path.symlink_metadata().unwrap().is_dir() {
                out.push((name, None));
                walk(root, &path, out);
            } else {
                out.push((name, Some(std::fs::read(&path).unwrap())));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

#[test]
fn a_directory_named_like_a_temporary_file_is_left_alone_and_the_recording_closes() {
    let input = fixture("start_6s.bin");
    let dir = TempDir::new("record-tmp-dirs");

    // One in the way before the recording is created: an empty directory.
    std::fs::create_dir(dir.join("meta.json.tmp")).unwrap();
    let mut writer = RecordingWriter::create(&dir, Some("P01"), STARTED).unwrap();
    assert_eq!(read_meta(&dir)["finished"], false);
    assert!(dir.join("meta.json.tmp").is_dir());

    // And before it is closed: directories with something in them.
    writer.write(&input, STARTED + 1.0);
    for name in ["meta.json.tmp", "recording.bdf.tmp"] {
        let inside = dir.join(name).join("inner");
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::write(inside.join("kept.txt"), name.as_bytes()).unwrap();
    }
    let before = [
        tree(&dir.join("meta.json.tmp")),
        tree(&dir.join("recording.bdf.tmp")),
    ];
    assert_eq!(before[0].len(), 2);

    let closed = writer.close().unwrap();
    assert!(closed.finished);
    assert_eq!(closed.samples, 1409);
    assert_eq!(closed.bdf_not_written, None);
    let on_disk: Meta = serde_json::from_slice(&std::fs::read(dir.join("meta.json")).unwrap())
        .expect("meta.json is whole");
    assert_eq!(on_disk, closed);
    assert_eq!(
        common::bdf::read_bdf(&dir.join("recording.bdf")).real_len(250.0),
        1409
    );

    // The directories and what they hold are as they were, and nothing else
    // was left behind.
    let after = [
        tree(&dir.join("meta.json.tmp")),
        tree(&dir.join("recording.bdf.tmp")),
    ];
    assert_eq!(after, before);
    let mut names: Vec<String> = std::fs::read_dir(&*dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "clock.jsonl",
            "markers.jsonl",
            "meta.json",
            "meta.json.tmp",
            "raw.bin",
            "recording.bdf",
            "recording.bdf.tmp"
        ]
    );
}

#[cfg(unix)]
#[test]
fn a_link_to_a_directory_named_like_a_temporary_file_is_removed_not_entered() {
    let input = fixture("start_6s.bin");
    let dir = TempDir::new("record-tmp-dir-links");
    let outside = TempDir::new("record-tmp-dir-links-outside");
    std::fs::write(outside.join("kept.txt"), b"keep me").unwrap();
    let before = tree(&outside);

    let mut writer = RecordingWriter::create(&dir, None, STARTED).unwrap();
    writer.write(&input, STARTED + 1.0);
    for name in ["meta.json.tmp", "recording.bdf.tmp"] {
        std::os::unix::fs::symlink(&*outside, dir.join(name)).unwrap();
    }
    let closed = writer.close().unwrap();
    assert!(read_meta(&dir)["finished"] == true);
    assert_eq!(closed.bdf_not_written, None);
    assert!(dir.join("recording.bdf").is_file());
    assert_eq!(tree(&outside), before);
    for name in ["meta.json.tmp", "recording.bdf.tmp"] {
        assert!(dir.join(name).symlink_metadata().is_err(), "{name} left");
    }
}
