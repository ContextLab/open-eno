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

fn assert_values(path: &Path, expected: &[[f64; 4]]) {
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
            assert!(
                (physical[i] - want[ch]).abs() <= MICROVOLTS_PER_COUNT / 2.0,
                "signal {ch} sample {i}: {} vs {}",
                physical[i],
                want[ch]
            );
        }
    }
    assert_eq!(bdf.labels[4], "BDF Annotations");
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
    assert_values(&path, &expected);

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
    assert_values(&path, &expected);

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
fn recording_with_no_samples_exports_a_header_and_no_records() {
    let dir = TempDir::new("bdf-empty");
    RecordingWriter::create(&dir, None, STARTED)
        .unwrap()
        .close()
        .unwrap();
    let bdf = read_bdf(&dir.join("recording.bdf"));
    assert_eq!(bdf.records, 0);
    assert_eq!(bdf.signals, 5);
    assert_eq!(bdf.labels[0], "EEG A2");
    assert!(bdf.data.iter().all(Vec::is_empty));
}

#[test]
fn marker_before_any_sample_gets_a_record_of_its_own() {
    let dir = TempDir::new("bdf-early");
    let mut writer = RecordingWriter::create(&dir, None, STARTED).unwrap();
    writer.mark("early", STARTED);
    writer.close().unwrap();
    let bdf = read_bdf(&dir.join("recording.bdf"));
    assert_eq!(bdf.records, 1);
    assert_eq!(bdf.real_len(250.0), 0);
    assert_eq!(all_labels(&bdf)[0], (0.0, "early".to_string()));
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
fn header_ranges_are_the_24_bit_range_in_microvolts() {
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
        assert_eq!(field(3, s), "-50000  ", "physical minimum of signal {s}");
        assert_eq!(field(4, s), "49999.99", "physical maximum of signal {s}");
        assert_eq!(field(5, s), "-8388608", "digital minimum of signal {s}");
        assert_eq!(field(6, s), "8388607 ", "digital maximum of signal {s}");
    }
}
