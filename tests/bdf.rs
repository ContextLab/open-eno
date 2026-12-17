//! Tests for the BDF+ export, using real captured bytes. The file is read back
//! with the independent reader in `common/bdf.rs`.

mod common;

use common::bdf::{all_labels, read_bdf};
use common::temp::TempDir;
use common::{fixture, PushAll};
use open_eno::bdf::write_bdf;
use open_eno::packet::{Decoder, Event, MICROVOLTS_PER_COUNT};
use open_eno::record::RecordingWriter;
use open_eno::replay::read_recording;
use std::path::Path;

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

/// The decoder's microvolts for every sample position; lost ones repeat the
/// value before them (zero if none).
fn positions(bytes: &[u8]) -> Vec<[f64; 4]> {
    let mut rows: Vec<[f64; 4]> = Vec::new();
    for e in Decoder::new().push_all(bytes.to_vec()) {
        match e {
            Event::Sample(s) => rows.push(s.microvolts),
            Event::Lost { count, .. } => {
                let last = rows.last().copied().unwrap_or([0.0; 4]);
                rows.extend((0..count).map(|_| last));
            }
        }
    }
    rows
}

/// Checks the file against the decoder's microvolts; returns the largest
/// difference seen.
fn assert_values(path: &Path, expected: &[[f64; 4]]) -> f64 {
    let mut largest = 0.0f64;
    let bdf = read_bdf(path);
    assert_eq!(bdf.signals, 5);
    assert_eq!(bdf.spr, 250);
    for (ch, label) in ["EEG A2", "EEG A1", "EEG C4", "EEG C3"].iter().enumerate() {
        assert_eq!(&bdf.labels[ch], label);
        assert_eq!(bdf.dimensions[ch], "uV");
        let n = bdf.real_len(250.0);
        assert_eq!(n, expected.len());
        let physical = bdf.physical(ch);
        assert_eq!(physical.len(), bdf.records * 250);
        for (i, want) in expected.iter().enumerate() {
            let diff = (physical[i] - want[ch]).abs();
            largest = largest.max(diff);
            assert!(
                diff <= 1e-9,
                "signal {ch} sample {i}: {} vs {}",
                physical[i],
                want[ch]
            );
        }
    }
    assert_eq!(bdf.labels[4], "BDF Annotations");
    largest
}

#[test]
fn start_6s_exports_four_signals_and_both_markers() {
    let input = fixture("start_6s.bin");
    let dir = TempDir::new("bdf-start");
    write_recording(&dir, &input);
    let rec = read_recording(&dir).unwrap();
    let path = dir.join("export.bdf");
    write_bdf(&path, &rec).unwrap();

    let expected = positions(&input);
    assert_eq!(expected.len(), 1409);
    let largest = assert_values(&path, &expected);
    eprintln!("largest difference, start_6s: {largest:e} uV");

    let bdf = read_bdf(&path);
    assert_eq!(&bdf.header[..8], b"\xffBIOSEMI");
    assert_eq!(&bdf.header[192..197], b"BDF+C");
    assert_eq!(bdf.records, 6);
    let labels = all_labels(&bdf);
    for marker in &rec.markers {
        let at = marker.sample as f64 / 250.0;
        assert!(
            labels.contains(&(at, marker.label.clone())),
            "{} at {at} not in {labels:?}",
            marker.label
        );
    }
    assert_eq!(rec.markers.len(), 2);
    assert!(!labels.iter().any(|(_, t)| t.starts_with("lost")));
}

#[test]
fn exported_counts_are_stored_unchanged() {
    let input = fixture("start_6s.bin");
    let dir = TempDir::new("bdf-counts");
    write_recording(&dir, &input);
    let path = dir.join("export.bdf");
    write_bdf(&path, &read_recording(&dir).unwrap()).unwrap();
    let bdf = read_bdf(&path);
    let expected = positions(&input);
    for (ch, column) in bdf.data.iter().take(4).enumerate() {
        for (i, want) in expected.iter().enumerate() {
            let count = (want[ch] / MICROVOLTS_PER_COUNT).round() as i32;
            assert_eq!(column[i], count, "signal {ch} sample {i}");
        }
        // Padding repeats the last sample.
        assert!(column[expected.len()..]
            .iter()
            .all(|&v| v == column[expected.len() - 1]));
    }
}

#[test]
fn damaged_capture_exports_lost_annotations_and_every_position() {
    let input = common::damaged_capture();
    let dir = TempDir::new("bdf-damaged");
    write_recording(&dir, &input);
    let rec = read_recording(&dir).unwrap();
    let path = dir.join("export.bdf");
    write_bdf(&path, &rec).unwrap();

    let expected = positions(&input);
    assert_eq!(expected.len(), 9996);
    let largest = assert_values(&path, &expected);
    eprintln!("largest difference, damaged worn_cues: {largest:e} uV");

    let labels = all_labels(&read_bdf(&path));
    let lost: Vec<_> = labels
        .iter()
        .filter(|(_, t)| t.starts_with("lost"))
        .cloned()
        .collect();
    assert_eq!(
        lost,
        vec![(4.0, "lost 3".to_string()), (20.0, "lost 2".to_string())]
    );
    // Lost samples repeat the sample before them.
    let bdf = read_bdf(&path);
    for column in bdf.data.iter().take(4) {
        assert_eq!(column[1000], column[999]);
        assert_eq!(column[1002], column[999]);
        assert_eq!(column[5001], column[4999]);
    }
}

#[test]
fn recording_with_no_samples_gets_no_bdf_and_keeps_the_other_files() {
    let dir = TempDir::new("bdf-empty");
    RecordingWriter::create(&dir, None, STARTED)
        .unwrap()
        .close()
        .unwrap();
    assert!(!dir.join("recording.bdf").exists());
    assert!(!dir.join("recording.bdf.tmp").exists());
    for name in ["raw.bin", "meta.json", "markers.jsonl", "clock.jsonl"] {
        assert!(dir.join(name).is_file(), "{name} missing");
    }
    let rec = read_recording(&dir).unwrap();
    assert!(rec.meta.finished);
    assert_eq!(rec.meta.samples, 0);
    assert!(rec.data.is_empty());
}

#[test]
fn marker_before_any_sample_stays_in_markers_jsonl_and_gets_no_bdf() {
    let dir = TempDir::new("bdf-early");
    let mut writer = RecordingWriter::create(&dir, None, STARTED).unwrap();
    writer.mark("early", STARTED);
    writer.close().unwrap();
    assert!(!dir.join("recording.bdf").exists());
    assert!(!dir.join("recording.bdf.tmp").exists());
    let rec = read_recording(&dir).unwrap();
    assert_eq!(rec.markers.len(), 1);
    assert_eq!(rec.markers[0].label, "early");
}

#[test]
fn write_bdf_of_a_recording_with_no_samples_is_invalid_input_and_creates_nothing() {
    let dir = TempDir::new("bdf-direct-empty");
    let mut writer = RecordingWriter::create(&dir, None, STARTED).unwrap();
    writer.mark("early", STARTED);
    writer.close().unwrap();
    let rec = read_recording(&dir).unwrap();
    let out = dir.join("direct.bdf");
    let e = write_bdf(&out, &rec).unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::InvalidInput);
    assert!(e.to_string().contains("no samples"), "{e}");
    assert!(!out.exists());
}

#[test]
fn start_time_and_participant_are_in_the_header() {
    let dir = TempDir::new("bdf-header");
    write_recording(&dir, &fixture("start_6s.bin"));
    let header = read_bdf(&dir.join("recording.bdf")).header;
    let text = |a: usize, b: usize| String::from_utf8_lossy(&header[a..b]).trim().to_string();
    assert!(text(8, 88).starts_with("P01 "), "{}", text(8, 88));
    // 1_795_000_000 s after the epoch is 2026-11-18 11:06:40 UTC.
    assert_eq!(text(168, 176), "18.11.26");
    assert_eq!(text(176, 184), "11.06.40");
    assert!(text(88, 168).starts_with("Startdate 18-NOV-2026"));
}

#[test]
fn a_failed_export_leaves_the_other_files_whole() {
    let input = fixture("start_6s.bin");
    let dir = TempDir::new("bdf-failure");
    let mut writer = RecordingWriter::create(&dir, Some("P01"), STARTED).unwrap();
    writer.write(&input, STARTED + 1.0);
    // A folder where the export file belongs: it cannot be written.
    std::fs::create_dir(dir.join("recording.bdf")).unwrap();
    assert!(writer.close().is_err());
    assert_eq!(std::fs::read(dir.join("raw.bin")).unwrap(), input);
    let meta: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("meta.json")).unwrap()).unwrap();
    assert_eq!(meta["finished"], true);
    assert_eq!(meta["samples"], 1409);
    assert!(dir.join("markers.jsonl").is_file());
    assert!(dir.join("clock.jsonl").is_file());
    assert!(!dir.join("recording.bdf.tmp").exists());
    assert!(read_recording(&dir).is_ok());
}

#[test]
fn header_ranges_give_the_exact_microvolt_scale() {
    let dir = TempDir::new("bdf-ranges");
    write_recording(&dir, &fixture("start_6s.bin"));
    let bytes = std::fs::read(dir.join("recording.bdf")).unwrap();
    let signals = 5;
    // Per signal: label 16, transducer 80, dimension 8, then the four ranges.
    let widths = [16usize, 80, 8, 8, 8, 8, 8];
    let field = |f: usize, s: usize| -> String {
        let before: usize = widths[..f].iter().map(|w| w * signals).sum();
        let at = 256 + before + s * widths[f];
        String::from_utf8(bytes[at..at + widths[f]].to_vec()).unwrap()
    };
    for s in 0..4 {
        assert_eq!(field(3, s), "-46875  ", "physical minimum of signal {s}");
        assert_eq!(field(4, s), "46875   ", "physical maximum of signal {s}");
        assert_eq!(field(5, s), "-7864320", "digital minimum of signal {s}");
        assert_eq!(field(6, s), "7864320 ", "digital maximum of signal {s}");
    }
}

fn export_error(rec: &open_eno::replay::Recording, name: &str) -> std::io::Error {
    let dir = TempDir::new(name);
    write_bdf(&dir.join("x.bdf"), rec).unwrap_err()
}

#[test]
fn a_huge_samples_field_in_meta_json_is_refused_without_allocating() {
    let input = fixture("start_6s.bin");
    let dir = TempDir::new("bdf-huge-meta");
    write_recording(&dir, &input);
    let good = dir.join("good.bdf");
    write_bdf(&good, &read_recording(&dir).unwrap()).unwrap();
    assert_eq!(
        std::fs::read(&good).unwrap(),
        std::fs::read(dir.join("recording.bdf")).unwrap()
    );

    let text = std::fs::read_to_string(dir.join("meta.json")).unwrap();
    assert!(text.contains("\"samples\": 1409"));
    std::fs::write(
        dir.join("meta.json"),
        text.replace("\"samples\": 1409", "\"samples\": 1000000000000000"),
    )
    .unwrap();
    let rec = read_recording(&dir).unwrap();
    assert_eq!(rec.meta.samples, 1_000_000_000_000_000);
    let e = export_error(&rec, "bdf-huge-out");
    assert_eq!(e.kind(), std::io::ErrorKind::InvalidData);
}

#[test]
fn lost_runs_out_of_order_overlapping_or_past_the_end_are_refused() {
    let input = common::damaged_capture();
    let dir = TempDir::new("bdf-bad-runs");
    write_recording(&dir, &input);
    let rec = read_recording(&dir).unwrap();
    assert_eq!(rec.lost_runs, vec![(1000, 3), (5000, 2)]);
    let cases: [(&str, Vec<(u64, u64)>); 4] = [
        ("order", vec![(5000, 2), (1000, 3)]),
        ("overlap", vec![(1000, 3), (1001, 2)]),
        ("past", vec![(1000, 3), (5000, 2), (20000, 1)]),
        ("huge", vec![(1000, u64::MAX), (5000, 2)]),
    ];
    for (name, runs) in cases {
        let mut bad = rec.clone();
        bad.lost_runs = runs;
        let e = export_error(&bad, &format!("bdf-bad-{name}"));
        assert_eq!(e.kind(), std::io::ErrorKind::InvalidData, "{name}");
    }
}

#[test]
fn a_run_of_thousands_of_lost_samples_exports_correctly() {
    let bytes = fixture("worn_cues_40s.bin");
    let at = |n: usize| 7 + 20 * n;
    let whole = positions(&bytes);
    // 6000 whole packets removed in one stretch.
    let mut damaged = bytes[..at(1000)].to_vec();
    damaged.extend_from_slice(&bytes[at(7000)..]);
    let dir = TempDir::new("bdf-big-loss");
    write_recording(&dir, &damaged);
    let rec = read_recording(&dir).unwrap();
    assert_eq!(rec.lost_runs, vec![(1000, 6000)]);
    assert_eq!(rec.meta.samples as usize, whole.len());
    let bdf_path = dir.join("recording.bdf");
    let expected = positions(&damaged);
    assert_eq!(expected.len(), whole.len());
    assert_values(&bdf_path, &expected);
    let labels = all_labels(&read_bdf(&bdf_path));
    assert!(
        labels.contains(&(4.0, "lost 6000".to_string())),
        "{labels:?}"
    );
    let bdf = read_bdf(&bdf_path);
    assert!(bdf.data[0][1000..7000]
        .iter()
        .all(|&v| v == bdf.data[0][999]));
}

#[test]
fn full_scale_counts_export_and_read_back_as_stored() {
    // Real packets of worn_cues_40s.bin (600 of them, from byte 7), with two
    // sample words overwritten, their tag bytes kept: packet 100's first word
    // becomes 7f ff ff (count 8388607) and its second 80 00 00 (count
    // -8388608).
    let mut bytes = fixture("worn_cues_40s.bin");
    bytes.truncate(7 + 20 * 600);
    let packet = 7 + 20 * 100;
    bytes[packet + 4..packet + 7].copy_from_slice(&[0x7f, 0xff, 0xff]);
    bytes[packet + 8..packet + 11].copy_from_slice(&[0x80, 0x00, 0x00]);
    let dir = TempDir::new("bdf-full-scale");
    write_recording(&dir, &bytes);
    let rec = read_recording(&dir).unwrap();
    assert_eq!(rec.lost_runs, vec![]);
    let path = dir.join("recording.bdf");
    let bdf = read_bdf(&path);
    assert_eq!(bdf.data[0][100], 8_388_607);
    assert_eq!(bdf.data[1][100], -8_388_608);
    let physical = [bdf.physical(0)[100], bdf.physical(1)[100]];
    assert!((physical[0] - 8_388_607.0 * MICROVOLTS_PER_COUNT).abs() <= 1e-9);
    assert!((physical[1] + 8_388_608.0 * MICROVOLTS_PER_COUNT).abs() <= 1e-9);
    assert_values(&path, &positions(&bytes));
}

/// Records `bytes` in 400-byte pieces, placing `marks[i]` (labels) just
/// before piece `at[i]`, or after the last piece for `at[i] == usize::MAX`.
/// Returns the sample number each marker got.
fn record_with_marks(dir: &Path, bytes: &[u8], marks: &[(usize, String)]) -> Vec<u64> {
    let mut writer = RecordingWriter::create(dir, None, STARTED).unwrap();
    let mut placed = Vec::new();
    let pieces: Vec<&[u8]> = bytes.chunks(400).collect();
    for (i, piece) in pieces.iter().enumerate() {
        for (at, label) in marks {
            if *at == i {
                placed.push(writer.mark(label, STARTED + 1.0));
            }
        }
        writer.write(piece, STARTED + 0.5 + i as f64 * 0.1);
    }
    for (at, label) in marks {
        if *at == usize::MAX {
            placed.push(writer.mark(label, STARTED + 9.0));
        }
    }
    writer.close().unwrap();
    placed
}

#[test]
fn many_markers_in_one_second_overflow_into_later_and_extra_records() {
    // start_6s.bin: 1409 samples, 6 one-second records. Twelve markers at one
    // sample in the second second, and ten at the very end: more than one
    // record's 120 annotation bytes can hold.
    let bytes = fixture("start_6s.bin");
    let dir = TempDir::new("bdf-overflow");
    let mut marks: Vec<(usize, String)> = (0..12)
        .map(|k| (20, format!("cue {k:02} in second two")))
        .collect();
    marks.extend((0..10).map(|k| (usize::MAX, format!("end marker {k:02} at the end"))));
    let placed = record_with_marks(&dir, &bytes, &marks);
    assert!(placed[..12]
        .iter()
        .all(|&s| s == placed[0] && (250..500).contains(&s)));
    assert!(placed[12..].iter().all(|&s| s == 1409));

    let bdf = read_bdf(&dir.join("recording.bdf"));
    // More records than the 6 the data needs; each has the time-keeping
    // annotation first (checked by `all_labels`).
    assert!(bdf.records > 6, "{} records", bdf.records);
    let labels = all_labels(&bdf);
    for ((_, label), &sample) in marks.iter().zip(&placed) {
        let found: Vec<&(f64, String)> = labels.iter().filter(|(_, t)| t == label).collect();
        assert_eq!(found.len(), 1, "{label}");
        // Onsets are absolute, whichever record the annotation landed in.
        assert!((found[0].0 - sample as f64 / 250.0).abs() < 1e-6, "{label}");
    }
    assert!(labels.iter().any(|(_, t)| t == "padding"));
    // Some of the first twelve did not fit in their own record.
    let in_record = |r: usize| common::bdf::tals(&bdf.annotations[r]).len() - 1;
    let second = placed[0] as usize / 250;
    assert!(in_record(second) < 12);
    // The extra records hold padding: the last sample, repeated.
    let rows = positions(&bytes);
    let last = rows.last().unwrap();
    for (ch, column) in bdf.data.iter().enumerate() {
        let count = (last[ch] / MICROVOLTS_PER_COUNT).round() as i32;
        assert!(column[1409..].iter().all(|&v| v == count));
        assert_eq!(column.len(), 250 * bdf.records);
    }
}

#[test]
fn long_non_ascii_and_control_byte_labels() {
    // A label longer than MAX_LABEL_BYTES (80) is cut to at most 80 bytes at
    // a character boundary; 0x00, 0x14 and 0x15 become spaces; other text,
    // non-ASCII included, is kept as UTF-8. markers.jsonl keeps the label
    // as given.
    let cases: Vec<(String, String)> = vec![
        ("x".repeat(200), "x".repeat(80)),
        ("é".repeat(100), "é".repeat(40)),
        (
            format!("a{}", "é".repeat(100)),
            format!("a{}", "é".repeat(39)),
        ),
        ("🙂".repeat(30), "🙂".repeat(20)),
        (
            "Augen geöffnet – Ω".to_string(),
            "Augen geöffnet – Ω".to_string(),
        ),
        ("a\u{14}b\u{15}c\0d".to_string(), "a b c d".to_string()),
    ];
    let bytes = fixture("start_6s.bin");
    let dir = TempDir::new("bdf-labels");
    let marks: Vec<(usize, String)> = cases
        .iter()
        .enumerate()
        .map(|(k, (label, _))| (5 + 8 * k, label.clone()))
        .collect();
    record_with_marks(&dir, &bytes, &marks);

    let rec = read_recording(&dir).unwrap();
    let saved: Vec<&str> = rec.markers.iter().map(|m| m.label.as_str()).collect();
    let given: Vec<&str> = cases.iter().map(|(g, _)| g.as_str()).collect();
    assert_eq!(saved, given);

    let bdf = read_bdf(&dir.join("recording.bdf"));
    // An 80-byte label fills most of a record, so some land in a later
    // record than their own (onsets stay absolute): compare as sorted lists.
    let mut labels: Vec<String> = all_labels(&bdf)
        .into_iter()
        .map(|(_, t)| t)
        .filter(|t| t != "padding")
        .collect();
    let mut expected: Vec<String> = cases.iter().map(|(_, e)| e.clone()).collect();
    labels.sort();
    expected.sort();
    assert_eq!(labels, expected);
    assert!(labels
        .iter()
        .all(|l| l.len() <= open_eno::bdf::MAX_LABEL_BYTES));
}

/// Real packets of `worn_cues_40s.bin` (packet n starts at byte 7 + 20 n),
/// one for each of `counters`, with the two counter bytes overwritten.
fn packets_with_counters(counters: &[u16]) -> Vec<u8> {
    let bytes = fixture("worn_cues_40s.bin");
    let mut out = Vec::with_capacity(20 * counters.len());
    for (n, counter) in counters.iter().enumerate() {
        let mut packet = bytes[7 + 20 * n..7 + 20 * (n + 1)].to_vec();
        assert_eq!(&packet[..2], b"bS");
        packet[2..4].copy_from_slice(&counter.to_be_bytes());
        out.extend_from_slice(&packet);
    }
    out
}

/// The refusal inside an export error, if that is what it is.
fn too_many_lost(e: &std::io::Error) -> Option<&open_eno::bdf::TooManyLost> {
    e.get_ref()?.downcast_ref()
}

#[test]
fn counters_that_claim_huge_gaps_get_no_bdf_and_keep_the_raw_recording() {
    // 40 packets (0.16 s of data) whose counters go up by 30000 each time:
    // 39 gaps of 29999, 1,169,961 samples "lost". Exported by position that
    // is 4680 one-second records, 14.6 MB, from 800 bytes.
    let counters: Vec<u16> = (0..40u32).map(|i| (i * 30000 % 65536) as u16).collect();
    let input = packets_with_counters(&counters);
    assert_eq!(input.len(), 800);
    let lost = 39 * 29999;

    let dir = TempDir::new("bdf-huge-gaps");
    let mut writer = RecordingWriter::create(&dir, Some("P01"), STARTED).unwrap();
    writer.mark("before", STARTED + 0.5);
    for (i, piece) in input.chunks(400).enumerate() {
        writer.write(piece, STARTED + 1.0 + i as f64 * 0.1);
    }
    let e = writer.close().unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::InvalidData);
    let refusal = too_many_lost(&e).unwrap_or_else(|| panic!("not a TooManyLost: {e}"));
    assert_eq!(refusal.lost, lost);
    assert_eq!(refusal.received, 40);
    assert_eq!(refusal.limit, 10 * 40 + 60 * 250);
    let text = e.to_string();
    for number in ["1169961", "40", "15400"] {
        assert!(text.contains(number), "{number} not in: {text}");
    }

    // No export, whole or partial, and nothing large.
    assert!(dir.join("recording.bdf").symlink_metadata().is_err());
    assert!(dir.join("recording.bdf.tmp").symlink_metadata().is_err());
    for entry in std::fs::read_dir(&*dir).unwrap() {
        let entry = entry.unwrap();
        let size = entry.metadata().unwrap().len();
        assert!(size < 1_000_000, "{:?} is {size} bytes", entry.file_name());
    }

    // The raw recording is whole and reads back.
    assert_eq!(std::fs::read(dir.join("raw.bin")).unwrap(), input);
    let meta: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("meta.json")).unwrap()).unwrap();
    assert_eq!(meta["finished"], true);
    assert_eq!(meta["samples"], 40 + lost);
    assert_eq!(meta["lost"], lost);
    let rec = read_recording(&dir).unwrap();
    assert_eq!(rec.data.len(), 40);
    // The same 40 packets with counters 0..40 give the 40 rows.
    let mut plain = Decoder::new();
    let mut events = plain.push(&packets_with_counters(&(0..40).collect::<Vec<u16>>()));
    events.extend(plain.finish());
    let expected: Vec<[f64; 4]> = events
        .into_iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(s.microvolts),
            Event::Lost { .. } => None,
        })
        .collect();
    assert_eq!(expected.len(), 40);
    assert_eq!(rec.data, expected);
    assert_eq!(rec.lost_runs.len(), 39);
    assert!(rec.lost_runs.iter().all(|&(_, count)| count == 29999));
    assert_eq!(rec.meta.lost, lost);
    assert_eq!(rec.markers.len(), 1);
    assert!(dir.join("markers.jsonl").is_file());
    assert!(dir.join("clock.jsonl").is_file());
    let replayed: usize = open_eno::replay::replay(&dir, false, 25)
        .unwrap()
        .map(|c| c.data.len())
        .sum();
    assert_eq!(replayed, 40);

    // The same refusal from the writer called directly, and no file made.
    let direct = dir.join("direct.bdf");
    let e = write_bdf(&direct, &rec).unwrap_err();
    assert_eq!(too_many_lost(&e).map(|r| r.lost), Some(lost));
    assert!(direct.symlink_metadata().is_err());
}

#[test]
fn lost_samples_at_the_limit_export_and_one_more_is_refused() {
    // 300 packets with one gap. The limit is 10 x 300 + 60 x 250 = 18000.
    let with_gap = |gap: u16| -> Vec<u8> {
        let counters: Vec<u16> = (0..300u16)
            .map(|i| if i < 150 { i } else { i + gap })
            .collect();
        packets_with_counters(&counters)
    };

    let dir = TempDir::new("bdf-at-limit");
    write_recording(&dir, &with_gap(18000));
    let rec = read_recording(&dir).unwrap();
    assert_eq!(rec.lost_runs, vec![(150, 18000)]);
    let path = dir.join("recording.bdf");
    assert_values(&path, &positions(&with_gap(18000)));
    let bdf = read_bdf(&path);
    assert_eq!(bdf.records, 74);
    assert!(all_labels(&bdf).contains(&(0.6, "lost 18000".to_string())));

    let dir = TempDir::new("bdf-over-limit");
    let mut writer = RecordingWriter::create(&dir, None, STARTED).unwrap();
    writer.write(&with_gap(18001), STARTED + 1.0);
    let e = writer.close().unwrap_err();
    let refusal = too_many_lost(&e).unwrap_or_else(|| panic!("not a TooManyLost: {e}"));
    assert_eq!(
        (refusal.lost, refusal.received, refusal.limit),
        (18001, 300, 18000)
    );
    assert!(dir.join("recording.bdf").symlink_metadata().is_err());
    assert_eq!(read_recording(&dir).unwrap().data.len(), 300);
}

#[test]
fn a_one_sample_gap_on_every_packet_exports_without_extra_records() {
    // 1000 packets whose counters go up by 2: 999 gaps of one sample, 125 of
    // them in every one-second record. One annotation each would need about
    // 170 records beyond the 8 the 1999 positions fill.
    let counters: Vec<u16> = (0..1000u16).map(|i| 2 * i).collect();
    let input = packets_with_counters(&counters);
    let dir = TempDir::new("bdf-gap-per-packet");
    write_recording(&dir, &input);

    let rec = read_recording(&dir).unwrap();
    assert_eq!(rec.data.len(), 1000);
    assert_eq!(rec.lost_runs.len(), 999);
    assert!(rec.lost_runs.iter().all(|&(_, count)| count == 1));
    assert_eq!(rec.meta.samples, 1999);
    assert_eq!(std::fs::read(dir.join("raw.bin")).unwrap(), input);

    let path = dir.join("recording.bdf");
    assert_values(&path, &positions(&input));
    let bdf = read_bdf(&path);
    assert_eq!(bdf.records, 8);
    assert!(bdf.records as u64 <= open_eno::bdf::record_limit(1000, 2, 250));
    // Header of 6 x 256 bytes, then 8 records of 4 x 250 x 3 + 120 bytes.
    assert_eq!(std::fs::metadata(&path).unwrap().len(), 1536 + 8 * 3120);

    // One summary annotation in each record, at the record's first lost
    // sample; together they count every lost sample and every gap.
    let lost: Vec<(f64, String)> = all_labels(&bdf)
        .into_iter()
        .filter(|(_, t)| t.starts_with("lost "))
        .collect();
    assert_eq!(lost.len(), 8, "{lost:?}");
    assert_eq!(lost[0], (0.004, "lost 125 in 125 gaps".to_string()));
    assert_eq!(lost[7].1, "lost 124 in 124 gaps");
    let mut samples = 0;
    for (k, (onset, text)) in lost.iter().enumerate() {
        let words: Vec<&str> = text.split(' ').collect();
        assert_eq!(words.len(), 5, "{text}");
        assert_eq!(words[1], words[3], "{text}");
        samples += words[1].parse::<u64>().unwrap();
        // The first lost position of record k is 250 k + 1.
        assert!((onset - (250 * k + 1) as f64 / 250.0).abs() < 1e-9);
    }
    assert_eq!(samples, 999);
    let markers: Vec<String> = all_labels(&bdf)
        .into_iter()
        .map(|(_, t)| t)
        .filter(|t| !t.starts_with("lost "))
        .collect();
    assert_eq!(markers, ["first", "second", "padding"]);
}

#[test]
fn lost_runs_in_different_records_keep_their_own_annotations() {
    let dir = TempDir::new("bdf-separate-runs");
    write_recording(&dir, &common::damaged_capture());
    let labels = all_labels(&read_bdf(&dir.join("recording.bdf")));
    let lost: Vec<&(f64, String)> = labels
        .iter()
        .filter(|(_, t)| t.starts_with("lost"))
        .collect();
    assert_eq!(
        lost,
        [&(4.0, "lost 3".to_string()), &(20.0, "lost 2".to_string())]
    );
}

#[test]
fn a_repeated_counter_in_a_short_recording_closes_the_folder_and_says_why_there_is_no_bdf() {
    // 101 packets (0.4 s); the counter 50 comes twice. A counter that does
    // not move reads as 65,535 samples lost, more than 10 x 101 + 15,000.
    let counters: Vec<u16> = (0..=50).chain(50..100).collect();
    assert_eq!(counters.len(), 101);
    let input = packets_with_counters(&counters);

    let dir = TempDir::new("bdf-repeated-counter");
    let mut writer = RecordingWriter::create(&dir, Some("P01"), STARTED).unwrap();
    writer.mark("cue", STARTED + 0.5);
    writer.write(&input, STARTED + 1.0);
    let e = writer.close().unwrap_err();
    let refusal = too_many_lost(&e).unwrap_or_else(|| panic!("not a TooManyLost: {e}"));
    assert_eq!(
        (refusal.lost, refusal.received, refusal.limit),
        (65535, 101, 16010)
    );

    // The folder is closed: meta.json is final and gives the reason the
    // caller was given, word for word.
    let meta: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("meta.json")).unwrap()).unwrap();
    assert_eq!(meta["finished"], true);
    assert_eq!(meta["samples"], 101 + 65535);
    assert_eq!(meta["lost"], 65535);
    assert_eq!(meta["bdf_not_written"], e.to_string());
    assert!(e.to_string().contains("recording.bdf was not written"));

    let mut names: Vec<String> = std::fs::read_dir(&*dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(
        names,
        ["clock.jsonl", "markers.jsonl", "meta.json", "raw.bin"]
    );

    // Every sample received is there to read.
    assert_eq!(std::fs::read(dir.join("raw.bin")).unwrap(), input);
    let rec = read_recording(&dir).unwrap();
    assert_eq!(rec.data.len(), 101);
    assert_eq!(rec.lost_runs, vec![(51, 65535)]);
    assert_eq!(rec.markers.len(), 1);
    assert_eq!(
        rec.meta.bdf_not_written.as_deref(),
        Some(e.to_string().as_str())
    );
}

#[test]
fn meta_json_says_whether_and_why_recording_bdf_is_missing() {
    // Written: null.
    let dir = TempDir::new("bdf-reason-none");
    write_recording(&dir, &fixture("start_6s.bin"));
    let meta: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("meta.json")).unwrap()).unwrap();
    assert!(dir.join("recording.bdf").is_file());
    assert!(meta.as_object().unwrap().contains_key("bdf_not_written"));
    assert!(meta["bdf_not_written"].is_null());

    // No samples: no file, and the reason.
    let dir = TempDir::new("bdf-reason-empty");
    let closed = RecordingWriter::create(&dir, None, STARTED)
        .unwrap()
        .close()
        .unwrap();
    assert!(dir.join("recording.bdf").symlink_metadata().is_err());
    assert_eq!(
        closed.bdf_not_written.as_deref(),
        Some("the recording has no samples")
    );
    assert_eq!(read_recording(&dir).unwrap().meta, closed);

    // The export could not be written: the error's own text.
    let dir = TempDir::new("bdf-reason-io");
    let mut writer = RecordingWriter::create(&dir, None, STARTED).unwrap();
    writer.write(&fixture("start_6s.bin"), STARTED + 1.0);
    std::fs::create_dir(dir.join("recording.bdf")).unwrap();
    let e = writer.close().unwrap_err();
    let meta = read_recording(&dir).unwrap().meta;
    assert!(meta.finished);
    assert_eq!(meta.samples, 1409);
    assert_eq!(meta.bdf_not_written, Some(e.to_string()));

    // A meta.json written before the field existed still reads.
    let path = dir.join("meta.json");
    let mut old: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    old.as_object_mut().unwrap().remove("bdf_not_written");
    std::fs::write(&path, serde_json::to_vec_pretty(&old).unwrap()).unwrap();
    assert_eq!(read_recording(&dir).unwrap().meta.bdf_not_written, None);
}

#[cfg(unix)]
#[test]
fn write_bdf_replaces_a_symbolic_link_and_never_writes_through_one() {
    use std::os::unix::fs::symlink;
    let dir = TempDir::new("bdf-direct-links");
    let outside = TempDir::new("bdf-direct-links-outside");
    write_recording(&dir, &fixture("start_6s.bin"));
    let rec = read_recording(&dir).unwrap();
    let expected = std::fs::read(dir.join("recording.bdf")).unwrap();

    // A link to a file where the export goes, and one at its temporary name.
    let victim = outside.join("victim");
    let other = outside.join("other");
    std::fs::write(&victim, b"keep me").unwrap();
    std::fs::write(&other, b"keep me too").unwrap();
    let out = dir.join("out.bdf");
    symlink(&victim, &out).unwrap();
    symlink(&other, dir.join("out.bdf.tmp")).unwrap();
    write_bdf(&out, &rec).unwrap();
    assert_eq!(std::fs::read(&victim).unwrap(), b"keep me");
    assert_eq!(std::fs::read(&other).unwrap(), b"keep me too");
    assert!(out.symlink_metadata().unwrap().file_type().is_file());
    assert_eq!(std::fs::read(&out).unwrap(), expected);
    assert!(dir.join("out.bdf.tmp").symlink_metadata().is_err());

    // A link to a file that does not exist: the file is not created.
    let absent = outside.join("absent");
    let dangling = dir.join("dangling.bdf");
    symlink(&absent, &dangling).unwrap();
    write_bdf(&dangling, &rec).unwrap();
    assert!(absent.symlink_metadata().is_err());
    assert!(dangling.symlink_metadata().unwrap().file_type().is_file());
    assert_eq!(std::fs::read(&dangling).unwrap(), expected);

    // An ordinary file there is replaced, as before.
    let plain = dir.join("plain.bdf");
    std::fs::write(&plain, b"old").unwrap();
    write_bdf(&plain, &rec).unwrap();
    assert_eq!(std::fs::read(&plain).unwrap(), expected);

    // A refused recording goes through no link and leaves both as they were.
    let empty = TempDir::new("bdf-direct-links-empty");
    RecordingWriter::create(&empty, None, STARTED)
        .unwrap()
        .close()
        .unwrap();
    let refused = dir.join("refused.bdf");
    symlink(&victim, &refused).unwrap();
    symlink(&other, dir.join("refused.bdf.tmp")).unwrap();
    write_bdf(&refused, &read_recording(&empty).unwrap()).unwrap_err();
    for name in ["refused.bdf", "refused.bdf.tmp"] {
        let kind = dir.join(name).symlink_metadata().unwrap().file_type();
        assert!(kind.is_symlink(), "{name}");
    }
    assert_eq!(std::fs::read(&victim).unwrap(), b"keep me");
    assert_eq!(std::fs::read(&other).unwrap(), b"keep me too");
}
