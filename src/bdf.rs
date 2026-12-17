//! BDF+ (24-bit EDF+) export of a recording.
//!
//! Layout: one data record per second, so the sample rate must be a whole
//! number of Hz; four EEG signals (`EEG A2`, `EEG A1`, `EEG C4`, `EEG C3`) of
//! the raw 24-bit counts, and a `BDF Annotations` signal of 40 samples (120
//! bytes) per record. The first annotation in every record is the empty
//! time-keeping one, as EDF+ requires.
//!
//! The header declares, for each EEG signal, the digital range -7864320 to
//! 7864320 against the physical range -46875 to 46875 uV. One count is
//! 3125 / 524288 uV exactly, so a reader's gain is exactly
//! [`MICROVOLTS_PER_COUNT`], its offset is zero, and every field fits its
//! 8 characters. The stored values are the raw counts, unchanged: a count
//! beyond +-7864320 (beyond +-46875 uV, which only a saturated input reaches)
//! is stored as is, outside the declared range.
//!
//! Notes on behavior:
//! * Samples are written by position. Lost samples repeat the previous sample
//!   (zeros if there is none) and are annotated `lost <n>` at the first lost
//!   sample. Several runs of lost samples that start in one record share one
//!   annotation, `lost <n> in <m> gaps`, at the first lost sample of the
//!   first run; `n` is their sum.
//! * Markers become annotations at `sample / sample_rate` seconds.
//! * A last record that is not full is padded by repeating the last sample
//!   and annotated `padding` at the first padded sample.
//! * A recording with no sample positions is refused with
//!   [`io::ErrorKind::InvalidInput`] and no file is created: a BDF without
//!   data records is refused by standard readers.
//! * Annotations are written in order of sample. One that does not fit in its
//!   record goes into the next record, and those after it follow it (onsets
//!   are absolute). Any still waiting after the data get extra padded records.
//! * A recording whose lost samples number more than [`LOST_PER_RECEIVED`]
//!   times the samples received plus [`LOST_SECONDS_ALLOWED`] seconds' worth
//!   is refused with [`TooManyLost`] and no file is created: the lost count
//!   comes from the packet counter, which is device data, and every lost
//!   position takes room in the file.
//! * A recording that would need more records than [`record_limit`] allows
//!   is refused with [`TooManyRecords`] and no file is created.
//! * Labels are limited to [`MAX_LABEL_BYTES`] bytes (cut at a character
//!   boundary) and the control bytes 0x00, 0x14 and 0x15 become spaces.
//! * The header start time is the whole second of `started_unix` in UTC.

use crate::packet::MICROVOLTS_PER_COUNT;
use crate::replay::Recording;
use crate::whole::create_temp;
use std::fmt;
use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::Path;

/// Samples (3 bytes each) in the annotation signal of every record.
const ANNOTATION_SAMPLES: usize = 40;
const ANNOTATION_BYTES: usize = ANNOTATION_SAMPLES * 3;
/// Longest annotation text written; leaves room for the time-keeping TAL and onset.
pub const MAX_LABEL_BYTES: usize = 80;
const DIGITAL_MIN: i32 = -8_388_608;
const DIGITAL_MAX: i32 = 8_388_607;
/// The EEG signals' ranges in the header (see the module docs): 15 x 2^19
/// counts are exactly 46875 uV.
const EEG_DIGITAL_MIN: &str = "-7864320";
const EEG_DIGITAL_MAX: &str = "7864320";
const PHYSICAL_MIN: &str = "-46875";
const PHYSICAL_MAX: &str = "46875";

/// Lost sample positions an export always allows: this many seconds' worth.
pub const LOST_SECONDS_ALLOWED: u64 = 60;
/// Lost sample positions an export allows for every sample received, on top
/// of [`LOST_SECONDS_ALLOWED`].
pub const LOST_PER_RECEIVED: u64 = 10;

/// Why an export was refused: the recording counts more lost samples than a
/// BDF file is written for. Carried inside the [`io::Error`]
/// ([`io::ErrorKind::InvalidData`]) that [`write_bdf`] and
/// [`crate::record::RecordingWriter::close`] return; get it back with
/// `error.get_ref().and_then(|e| e.downcast_ref::<TooManyLost>())`.
///
/// A BDF file holds one value per sample position, lost ones included, and
/// the lost count comes from the packet counter, which is device data: one
/// packet with a wrong counter adds up to 65,535 positions, 262 seconds of
/// file. The limit is [`LOST_PER_RECEIVED`] times the samples received plus
/// [`LOST_SECONDS_ALLOWED`] seconds' worth (15,000 at 250 Hz), so an export
/// is at most about 11 times the size of one with nothing lost, plus 61
/// records. The recording itself is not limited: `raw.bin` and `meta.json`
/// hold every byte and the full count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooManyLost {
    /// Samples the packet counters say were lost.
    pub lost: u64,
    /// Samples received.
    pub received: u64,
    /// The most lost samples an export with `received` samples allows.
    pub limit: u64,
}

impl fmt::Display for TooManyLost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "recording.bdf was not written: the packet counters say {} samples were lost \
             against {} received, more than the {} an export allows ({} for each sample \
             received plus {} seconds' worth); the recording itself is complete",
            self.lost, self.received, self.limit, LOST_PER_RECEIVED, LOST_SECONDS_ALLOWED
        )
    }
}

impl std::error::Error for TooManyLost {}

/// The most one-second records an export of `received` samples and `markers`
/// markers may have, at `spr` samples a record:
/// `ceil(received x (1 + LOST_PER_RECEIVED) / spr) + LOST_SECONDS_ALLOWED +
/// markers + 2`. The first two terms are the records the sample positions
/// fill when the lost samples are at their limit ([`TooManyLost`]). Each
/// marker is allowed one more record, because a label of
/// [`MAX_LABEL_BYTES`] bytes leaves no room for a second one in a record's
/// annotation block; the last two are for the `padding` annotation and for
/// rounding. Lost samples get at most one annotation in a record, which
/// always has room for it, so they are allowed none.
pub fn record_limit(received: u64, markers: u64, spr: u64) -> u64 {
    received
        .saturating_mul(1 + LOST_PER_RECEIVED)
        .div_ceil(spr.max(1))
        .saturating_add(LOST_SECONDS_ALLOWED)
        .saturating_add(markers)
        .saturating_add(2)
}

/// Why an export was refused: it would have more records than
/// [`record_limit`] allows for what the recording holds. Carried inside the
/// [`io::Error`] ([`io::ErrorKind::InvalidData`]) like [`TooManyLost`]. The
/// check is made on the number of records the file would really have, after
/// the annotations have been laid out and before any file is opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooManyRecords {
    /// One-second records the file would have.
    pub records: u64,
    /// The most it may have ([`record_limit`]).
    pub limit: u64,
    /// Samples received.
    pub received: u64,
    /// Markers in the recording.
    pub markers: u64,
}

impl fmt::Display for TooManyRecords {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "recording.bdf was not written: it would have {} one-second records, more than \
             the {} an export of {} samples received and {} markers allows; the recording \
             itself is complete",
            self.records, self.limit, self.received, self.markers
        )
    }
}

impl std::error::Error for TooManyRecords {}

fn check_records(records: u64, received: u64, markers: u64, spr: u64) -> io::Result<()> {
    let limit = record_limit(received, markers, spr);
    if records <= limit {
        return Ok(());
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        TooManyRecords {
            records,
            limit,
            received,
            markers,
        },
    ))
}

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

/// Calls `each(k, block)` with the annotation block of every record in turn:
/// `data_records` records of data, then as many more as annotations that did
/// not fit need. Returns the number of records. Holds one block at a time.
///
/// `pending` is sorted by sample. Annotations are written in that order: a
/// cursor moves along the list, and each record takes annotations from the
/// cursor on while they are due (their sample lies in this record or an
/// earlier one, or the data have ended) and fit. So the work is one step per
/// record plus one per annotation, whatever the number of either.
fn for_each_block(
    pending: &[(u64, String)],
    data_records: u64,
    spr: u64,
    mut each: impl FnMut(u64, &[u8]) -> io::Result<()>,
) -> io::Result<u64> {
    let mut next = 0usize;
    // The annotation at the cursor, formatted once.
    let mut tal: Option<Vec<u8>> = None;
    let mut k = 0u64;
    while k < data_records || next < pending.len() {
        let drain = k >= data_records;
        let mut ann = format!("+{k}\u{14}\u{14}\0").into_bytes();
        let empty = ann.len();
        while let Some((sample, label)) = pending.get(next) {
            if !drain && sample / spr > k {
                break;
            }
            let bytes = tal.get_or_insert_with(|| {
                format!(
                    "{}\u{14}{}\u{14}\0",
                    onset_text(*sample as f64 / spr as f64),
                    label
                )
                .into_bytes()
            });
            if ann.len() + bytes.len() > ANNOTATION_BYTES {
                if ann.len() == empty {
                    // It will fit in no later record either.
                    return Err(bad_data(format!(
                        "the annotation at sample {sample} does not fit in a record"
                    )));
                }
                break;
            }
            ann.extend_from_slice(bytes);
            tal = None;
            next += 1;
        }
        ann.resize(ANNOTATION_BYTES, 0);
        each(k, &ann)?;
        k += 1;
    }
    Ok(k)
}

/// The annotations for the lost runs (sorted, as [`check_positions`] has
/// checked): `lost <n>` at the first lost sample of a run, and, where several
/// runs start in one record, a single `lost <n> in <m> gaps` at the first
/// lost sample of the first of them, `n` being their sum. So no record gets
/// more than one, however many gaps the packet counters report.
fn lost_annotations(runs: &[(u64, u64)], spr: u64) -> Vec<(u64, String)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < runs.len() {
        let (at, mut lost) = runs[i];
        let mut gaps = 1u64;
        i += 1;
        while let Some(&(next, count)) = runs.get(i).filter(|r| r.0 / spr == at / spr) {
            debug_assert!(next > at);
            lost = lost.saturating_add(count);
            gaps += 1;
            i += 1;
        }
        out.push(if gaps == 1 {
            (at, format!("lost {lost}"))
        } else {
            (at, format!("lost {lost} in {gaps} gaps"))
        });
    }
    out
}

fn bad_data(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// The number of sample positions the data rows and lost runs make up, after
/// checking that the runs are in order, do not overlap, lie within the data
/// and that `meta.samples` agrees. Allocates nothing.
fn check_positions(rec: &Recording) -> io::Result<u64> {
    let received = rec.data.len() as u64;
    let mut lost = 0u64;
    let mut consumed = 0u64;
    for &(at, count) in &rec.lost_runs {
        // Position `at` must come after `consumed` rows and `lost` lost samples.
        let rows_before = at.checked_sub(lost).filter(|&r| r >= consumed);
        let Some(rows_before) = rows_before.filter(|&r| r <= received) else {
            return Err(bad_data(format!(
                "lost run at {at} is out of order, overlaps another or is past the end"
            )));
        };
        consumed = rows_before;
        lost = lost
            .checked_add(count)
            .ok_or_else(|| bad_data("lost counts overflow".to_string()))?;
    }
    let total = received
        .checked_add(lost)
        .ok_or_else(|| bad_data("sample count overflows".to_string()))?;
    if total != rec.meta.samples {
        return Err(bad_data(format!(
            "meta.json says {} samples, the data and lost runs make {total}",
            rec.meta.samples
        )));
    }
    Ok(total)
}

/// The counts of consecutive sample positions: received samples in order,
/// the previous sample repeated over each lost run and after the end.
struct Positions<'a> {
    rec: &'a Recording,
    row: usize,
    run: usize,
    position: u64,
    lost_left: u64,
    last: [i32; 4],
}

impl<'a> Positions<'a> {
    fn new(rec: &'a Recording) -> Self {
        Positions {
            rec,
            row: 0,
            run: 0,
            position: 0,
            lost_left: 0,
            last: [0; 4],
        }
    }

    fn next(&mut self) -> [i32; 4] {
        loop {
            if self.lost_left > 0 {
                self.lost_left -= 1;
                self.position += 1;
                return self.last;
            }
            match self.rec.lost_runs.get(self.run) {
                Some(&(at, count)) if at == self.position => {
                    self.lost_left = count;
                    self.run += 1;
                }
                _ => break,
            }
        }
        let Some(row) = self.rec.data.get(self.row) else {
            return self.last;
        };
        self.row += 1;
        self.position += 1;
        // Exact: the value is a 24-bit count times the scale.
        self.last = row.map(|v| (v / MICROVOLTS_PER_COUNT).round() as i32);
        self.last
    }
}

/// Write `rec` as a BDF+ file at `path`, replacing any file there. Fails with
/// `InvalidInput`, creating nothing, if the recording has no samples, and
/// with `InvalidData` holding a [`TooManyLost`] or a [`TooManyRecords`],
/// creating nothing, if it counts more lost samples, or would need more
/// records, than an export allows. The
/// header's EEG range is +-46875 uV for +-7864320 counts, so a reader's
/// microvolts are exactly count x `MICROVOLTS_PER_COUNT`; the stored values are
/// the raw counts, and one beyond +-7864320 (a saturated input) is stored as
/// is, outside the declared range.
///
/// The file is written whole: under the name `<name>.tmp` beside `path`
/// (created new; a file or link already at that name is removed, and
/// `<name>.1.tmp` and so on are used if it cannot be), then renamed to
/// `path`. A symbolic link at `path` is therefore replaced by the file, not
/// followed: the link's target is neither written nor created. To write
/// somewhere a link points, open that file and use [`write_bdf_to`]. A
/// failure leaves `path` as it was.
pub fn write_bdf(path: &Path, rec: &Recording) -> io::Result<()> {
    let mut temp = None;
    let result = export(rec, || {
        let (file, at) = create_temp(path)?;
        temp = Some(at);
        Ok(file)
    })
    .and_then(|()| match &temp {
        Some(temp) => fs::rename(temp, path),
        None => Ok(()),
    });
    if let (Err(_), Some(temp)) = (&result, &temp) {
        let _ = fs::remove_file(temp);
    }
    result
}

/// Write `rec` as a BDF+ file to `out` (an open file, or any writer), as
/// [`write_bdf`] does. Nothing is opened by path. Nothing is written if the
/// recording is refused.
pub fn write_bdf_to<W: Write>(out: W, rec: &Recording) -> io::Result<()> {
    export(rec, || Ok(out))
}

/// Checks `rec`, then writes it to what `open` returns; `open` is not called
/// if the recording is refused.
fn export<W: Write>(rec: &Recording, open: impl FnOnce() -> io::Result<W>) -> io::Result<()> {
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
    let total = check_positions(rec)?;
    if total == 0 {
        return Err(invalid("there are no samples to export".to_string()));
    }
    let received = rec.data.len() as u64;
    let lost = total - received;
    let limit = received
        .saturating_mul(LOST_PER_RECEIVED)
        .saturating_add(LOST_SECONDS_ALLOWED * spr as u64);
    if lost > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            TooManyLost {
                lost,
                received,
                limit,
            },
        ));
    }
    let data_records = total.div_ceil(spr as u64);

    let mut pending: Vec<(u64, String)> = rec
        .markers
        .iter()
        .map(|m| (m.sample, clean_label(&m.label)))
        .collect();
    pending.extend(lost_annotations(&rec.lost_runs, spr as u64));
    pending.sort_by_key(|(sample, _)| *sample);
    let mut records = for_each_block(&pending, data_records, spr as u64, |_, _| Ok(()))?;
    if records.saturating_mul(spr as u64) > total {
        pending.push((total, "padding".to_string()));
        pending.sort_by_key(|(sample, _)| *sample);
        records = for_each_block(&pending, data_records, spr as u64, |_, _| Ok(()))?;
    }
    check_records(records, received, rec.markers.len() as u64, spr as u64)?;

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
    h.extend(pad(&records.to_string(), 8));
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
        fields[5].push(pad(EEG_DIGITAL_MIN, 8));
        fields[6].push(pad(EEG_DIGITAL_MAX, 8));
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

    let mut out = BufWriter::new(open()?);
    out.write_all(&h)?;
    let mut positions = Positions::new(rec);
    let mut rows = vec![[0i32; 4]; spr];
    let mut bytes = Vec::with_capacity(4 * spr * 3 + ANNOTATION_BYTES);
    for_each_block(&pending, data_records, spr as u64, |_, block| {
        for row in rows.iter_mut() {
            *row = positions.next();
        }
        bytes.clear();
        for ch in 0..4 {
            for row in &rows {
                put24(&mut bytes, row[ch]);
            }
        }
        bytes.extend_from_slice(block);
        out.write_all(&bytes)
    })?;
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_limit_counts_positions_at_the_lost_limit_and_a_record_a_marker() {
        // 1000 samples at 250 Hz: 11000 / 250 = 44, + 60 + 3 markers + 2.
        assert_eq!(record_limit(1000, 3, 250), 109);
        // Rounded up: 11 x 1 / 250 is one record.
        assert_eq!(record_limit(1, 0, 250), 63);
        assert_eq!(record_limit(0, 0, 250), 62);
        assert_eq!(record_limit(u64::MAX, u64::MAX, 250), u64::MAX);
    }

    #[test]
    fn a_record_count_over_the_limit_is_refused_with_the_numbers() {
        assert!(check_records(109, 1000, 3, 250).is_ok());
        let e = check_records(110, 1000, 3, 250).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);
        let refusal = e
            .get_ref()
            .and_then(|r| r.downcast_ref::<TooManyRecords>())
            .unwrap();
        assert_eq!(
            *refusal,
            TooManyRecords {
                records: 110,
                limit: 109,
                received: 1000,
                markers: 3
            }
        );
        let text = e.to_string();
        for number in ["110", "109", "1000", "3 markers"] {
            assert!(text.contains(number), "{number} not in: {text}");
        }
    }
}
