//! BDF+ (24-bit EDF+) export of a recording.
//!
//! Layout: one data record per second, so the sample rate must be a whole
//! number of Hz; four EEG signals (`EEG A2`, `EEG A1`, `EEG C4`, `EEG C3`) of
//! the raw 24-bit counts, and a `BDF Annotations` signal of 40 samples (120
//! bytes) per record. The first annotation in every record is the empty
//! time-keeping one, as EDF+ requires.
//!
//! The header declares the full 24-bit digital range, -8388608 to 8388607,
//! against the physical range -50000 to 49999.99 uV (the largest the 8-byte
//! header field holds). A reader's microvolts therefore differ slightly from
//! count x [`MICROVOLTS_PER_COUNT`]: by 0 at the digital minimum, about 0.002
//! uV at zero and at most about 0.004 uV at the digital maximum (the exact
//! value there is 49999.994 uV). The stored counts are the raw counts.
//!
//! Notes on behavior:
//! * Samples are written by position. Lost samples repeat the previous sample
//!   (zeros if there is none) and are annotated `lost <n>` at the first lost
//!   sample.
//! * Markers become annotations at `sample / sample_rate` seconds.
//! * A last record that is not full is padded by repeating the last sample
//!   and annotated `padding` at the first padded sample. A recording with no
//!   samples has no data records, unless a marker needs one.
//! * An annotation that does not fit in its record goes into the next record
//!   with room (onsets are absolute). Any still queued after the data get
//!   extra padded records.
//! * Labels are limited to [`MAX_LABEL_BYTES`] bytes (cut at a character
//!   boundary) and the control bytes 0x00, 0x14 and 0x15 become spaces.
//! * The header start time is the whole second of `started_unix` in UTC.

use crate::packet::MICROVOLTS_PER_COUNT;
use crate::replay::Recording;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

/// Samples (3 bytes each) in the annotation signal of every record.
const ANNOTATION_SAMPLES: usize = 40;
const ANNOTATION_BYTES: usize = ANNOTATION_SAMPLES * 3;
/// Longest annotation text written; leaves room for the time-keeping TAL and onset.
pub const MAX_LABEL_BYTES: usize = 80;
const DIGITAL_MIN: i32 = -8_388_608;
const DIGITAL_MAX: i32 = 8_388_607;
/// Physical range in the header, as written in its 8-byte fields.
const PHYSICAL_MIN: &str = "-50000";
const PHYSICAL_MAX: &str = "49999.99";

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn pad(s: &str, width: usize) -> Vec<u8> {
    let mut b: Vec<u8> = s
        .chars()
        .map(|c| {
            if c.is_ascii() && !c.is_ascii_control() {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .into_bytes();
    b.truncate(width);
    b.resize(width, b' ');
    b
}

/// Civil date (year, month 1..=12, day) of a day count since 1970-01-01.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

fn clean_label(label: &str) -> String {
    let mut s: String = label
        .chars()
        .map(|c| {
            if matches!(c, '\0' | '\u{14}' | '\u{15}') {
                ' '
            } else {
                c
            }
        })
        .collect();
    while s.len() > MAX_LABEL_BYTES {
        s.pop();
    }
    s
}

fn onset_text(onset: f64) -> String {
    let mut s = format!("{onset:.6}");
    while s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    format!("+{s}")
}

fn put24(out: &mut Vec<u8>, v: i32) {
    out.extend_from_slice(&v.clamp(DIGITAL_MIN, DIGITAL_MAX).to_le_bytes()[..3]);
}

/// The annotation block of every record: `data_records` records of data, then
/// as many more as annotations that did not fit need.
fn pack_annotations(pending: &[(u64, String)], data_records: u64, spr: u64) -> Vec<Vec<u8>> {
    let mut pending = pending.to_vec();
    let mut blocks = Vec::new();
    let mut k = 0u64;
    while k < data_records || !pending.is_empty() {
        let drain = k >= data_records;
        let mut ann = format!("+{k}\u{14}\u{14}\0").into_bytes();
        let mut kept = Vec::new();
        for (sample, label) in pending {
            let tal = format!(
                "{}\u{14}{}\u{14}\0",
                onset_text(sample as f64 / spr as f64),
                label
            );
            if (drain || sample / spr <= k) && ann.len() + tal.len() <= ANNOTATION_BYTES {
                ann.extend_from_slice(tal.as_bytes());
            } else {
                kept.push((sample, label));
            }
        }
        pending = kept;
        ann.resize(ANNOTATION_BYTES, 0);
        blocks.push(ann);
        k += 1;
    }
    blocks
}

/// Every sample position's counts: received samples in order, with the
/// previous sample repeated over each lost run.
fn position_counts(rec: &Recording) -> io::Result<Vec<[i32; 4]>> {
    let total = rec.meta.samples;
    let mut rows: Vec<[i32; 4]> = Vec::with_capacity(usize::try_from(total).unwrap_or(0));
    let mut data = rec.data.iter();
    let mut runs = rec.lost_runs.iter().peekable();
    let mut last = [0; 4];
    while (rows.len() as u64) < total {
        if let Some(&&(at, count)) = runs.peek() {
            if at == rows.len() as u64 {
                rows.extend((0..count).map(|_| last));
                runs.next();
                continue;
            }
        }
        let Some(row) = data.next() else {
            return Err(invalid(format!(
                "recording says {total} samples but holds fewer"
            )));
        };
        // Exact: the value is a 24-bit count times the scale.
        last = row.map(|v| (v / MICROVOLTS_PER_COUNT).round() as i32);
        rows.push(last);
    }
    Ok(rows)
}

/// Write `rec` as a BDF+ file at `path`, replacing any file there. The 8-byte
/// physical maximum `49999.99` makes a reader's microvolts differ from
/// count x `MICROVOLTS_PER_COUNT` by at most about 0.004 uV (at the positive
/// full scale, 0 at the negative one, linearly between).
pub fn write_bdf(path: &Path, rec: &Recording) -> io::Result<()> {
    let meta = &rec.meta;
    let rate = meta.sample_rate;
    if !(1.0..=100_000.0).contains(&rate) || rate.fract() != 0.0 {
        return Err(invalid(format!(
            "sample rate {rate} Hz is not a whole number of Hz from 1 to 100000"
        )));
    }
    let spr = rate as usize;
    if meta.channels.len() != 4 {
        return Err(invalid(format!(
            "{} channels, expected 4",
            meta.channels.len()
        )));
    }
    let rows = position_counts(rec)?;
    let total = rows.len() as u64;
    let data_records = total.div_ceil(spr as u64);

    let mut pending: Vec<(u64, String)> = rec
        .markers
        .iter()
        .map(|m| (m.sample, clean_label(&m.label)))
        .collect();
    pending.extend(
        rec.lost_runs
            .iter()
            .map(|&(at, count)| (at, format!("lost {count}"))),
    );
    pending.sort_by_key(|(sample, _)| *sample);
    let mut blocks = pack_annotations(&pending, data_records, spr as u64);
    if blocks.len() as u64 * spr as u64 > total {
        pending.push((total, "padding".to_string()));
        pending.sort_by_key(|(sample, _)| *sample);
        blocks = pack_annotations(&pending, data_records, spr as u64);
    }

    let secs = meta.started_unix.floor() as i64;
    let (y, mo, d) = civil_from_days(secs.div_euclid(86_400));
    let tod = secs.rem_euclid(86_400);
    let months = [
        "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
    ];
    let yy = if (1985..=2084).contains(&y) {
        y % 100
    } else {
        0
    };
    let participant = meta.participant.as_deref().unwrap_or("X");
    let patient = format!("{} X X X", participant.replace(' ', "_"));
    let recording = format!(
        "Startdate {:02}-{}-{:04} X X open-eno",
        d,
        months[(mo - 1) as usize],
        y
    );

    let signals = 5usize;
    let mut h: Vec<u8> = Vec::with_capacity(256 * (signals + 1));
    h.push(0xFF);
    h.extend_from_slice(b"BIOSEMI");
    h.extend(pad(&patient, 80));
    h.extend(pad(&recording, 80));
    h.extend(pad(&format!("{d:02}.{mo:02}.{yy:02}"), 8));
    h.extend(pad(
        &format!("{:02}.{:02}.{:02}", tod / 3600, tod / 60 % 60, tod % 60),
        8,
    ));
    h.extend(pad(&(256 * (signals + 1)).to_string(), 8));
    h.extend(pad("BDF+C", 44));
    h.extend(pad(&blocks.len().to_string(), 8));
    h.extend(pad("1", 8));
    h.extend(pad(&signals.to_string(), 4));
    debug_assert_eq!(h.len(), 256);

    let int_min = DIGITAL_MIN.to_string();
    let int_max = DIGITAL_MAX.to_string();
    let mut fields: Vec<Vec<Vec<u8>>> = vec![Vec::new(); 10];
    for name in &meta.channels {
        fields[0].push(pad(&format!("EEG {name}"), 16));
        fields[1].push(pad("", 80));
        fields[2].push(pad("uV", 8));
        fields[3].push(pad(PHYSICAL_MIN, 8));
        fields[4].push(pad(PHYSICAL_MAX, 8));
        fields[5].push(pad(&int_min, 8));
        fields[6].push(pad(&int_max, 8));
        fields[7].push(pad("", 80));
        fields[8].push(pad(&spr.to_string(), 8));
        fields[9].push(pad("", 32));
    }
    fields[0].push(pad("BDF Annotations", 16));
    fields[1].push(pad("", 80));
    fields[2].push(pad("", 8));
    fields[3].push(pad("-1", 8));
    fields[4].push(pad("1", 8));
    fields[5].push(pad(&int_min, 8));
    fields[6].push(pad(&int_max, 8));
    fields[7].push(pad("", 80));
    fields[8].push(pad(&ANNOTATION_SAMPLES.to_string(), 8));
    fields[9].push(pad("", 32));
    for field in fields {
        for f in field {
            h.extend(f);
        }
    }
    debug_assert_eq!(h.len(), 256 * (signals + 1));

    let mut out = BufWriter::new(File::create(path)?);
    out.write_all(&h)?;
    let last = rows.last().copied().unwrap_or([0; 4]);
    let mut bytes = Vec::with_capacity(4 * spr * 3 + ANNOTATION_BYTES);
    for (k, block) in blocks.iter().enumerate() {
        bytes.clear();
        for ch in 0..4 {
            for i in 0..spr {
                // Past the last position the last sample repeats.
                let v = rows.get(k * spr + i).map_or(last[ch], |row| row[ch]);
                put24(&mut bytes, v);
            }
        }
        bytes.extend_from_slice(block);
        out.write_all(&bytes)?;
    }
    out.flush()
}
