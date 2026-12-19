//! The files of a saved session.
//!
//! A session folder `<sessions folder>/<id>/` holds `session.json` ([`SessionFile`]),
//! `metrics.jsonl` (one line of the analysis a second, as the library's `Metrics` serialises)
//! and the recording in numbered parts, `part-01/` from the start, each a recording folder of
//! the library. Nothing in these files is a path: a part is named by its folder inside the
//! session folder.
//!
//! The numbers in these files were computed from the four signals. A state in them is what a
//! rule gave for those numbers; it is not a measurement of a mental state.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use open_eno::analysis::pipeline::Metrics;
use open_eno::analysis::state::SessionKind;
use serde::{Deserialize, Serialize};

/// Value of [`SessionFile::format`].
pub const FORMAT: &str = "open-eno-session";
/// Value of [`SessionFile::version`].
pub const VERSION: u32 = 1;
/// The files a part folder can hold: the library's recording files.
pub const RECORDING_FILES: [&str; 5] = open_eno::record::FILES;
/// Name of the session file in a session folder.
pub const SESSION_FILE: &str = "session.json";
/// Name of the file of per-second lines in a session folder.
pub const METRICS_FILE: &str = "metrics.jsonl";

/// A place in the recording: a part, counted from 1, and a sample index in that part's own
/// recording.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SampleRef {
    pub part: u32,
    pub sample: u64,
}

/// A stretch of the session with one task label. The `_s` values are seconds on the session
/// timeline (sample positions from the session's first sample, divided by 250).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskStretch {
    pub label: Option<String>,
    pub start: SampleRef,
    pub start_s: f64,
    pub end: Option<SampleRef>,
    pub end_s: Option<f64>,
}

/// One part of the recording: what one link gave.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Part {
    /// The part's folder inside the session folder: `part-01`, `part-02`, ...
    pub dir: String,
    /// Host time at which the part's link began.
    pub began_unix: f64,
    /// Position on the session timeline of the part's sample 0.
    pub first_session_sample: u64,
    /// Seconds between the end of the part before and the start of this one, on the source's
    /// clock; 0 for the first part.
    pub gap_before_s: f64,
    /// Whether a new baseline began with this part: the first part, and a part after a gap
    /// longer than the packet counter can express or of unknown length.
    pub new_baseline: bool,
    /// The session second at which the baseline begun in this part closed, if it did.
    pub baseline_end_s: Option<u64>,
    /// Sample positions in the part (lost ones counted), once the part has ended.
    pub samples: Option<u64>,
    /// Samples lost in the part, once it has ended.
    pub lost: Option<u64>,
    /// Rows at the end of the part that the analysis held back and did not use.
    pub unused_rows_at_end: u64,
}

/// How a session ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndedBy {
    User,
    PlannedLength,
    SourceEnded,
}

/// Which of the two measures the screens show first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Measure {
    /// The app-style ratios against fixed levels.
    #[default]
    App,
    /// The indices against the session's own baseline.
    Own,
}

/// Seconds counted under each label for one measure. For the app-style measure `baseline` is
/// always 0. `no_index` counts the seconds without a value of the measure, whatever label
/// they carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StateSeconds {
    pub baseline: u64,
    pub focused: u64,
    pub calm: u64,
    pub neither: u64,
    pub no_reading: u64,
    pub unassigned: u64,
    pub no_index: u64,
}

/// The seconds of a session under each label, for both measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Seconds {
    pub app: StateSeconds,
    pub own: StateSeconds,
    /// Seconds of long gaps, which have no line; they are counted as `no_reading` in both.
    pub gap_without_lines: u64,
}

/// The app-style scores: of the seconds with a ratio, the percentage at or above its level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Scores {
    pub calm: Option<u8>,
    pub focus: Option<u8>,
    /// Lines with app-style values.
    pub counted_s: u64,
    /// Those of them whose window was not clean (a contact off or unusable samples).
    pub not_clean_s: u64,
}

/// The contents of `session.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionFile {
    pub format: String,
    pub version: u32,
    pub id: String,
    pub kind: SessionKind,
    pub started_unix: f64,
    pub planned_s: Option<u32>,
    pub actual_s: Option<f64>,
    pub finished: bool,
    pub ended_by: Option<EndedBy>,
    pub app_version: String,
    pub library_version: String,
    /// The head model of the area values (`areas::MODEL` of the library).
    pub model: String,
    /// The setting at the start of the session.
    pub measure: Measure,
    /// The analyzer's configuration as it serialises, with the numbers of the state rule.
    pub analysis: serde_json::Value,
    pub sound: serde_json::Value,
    /// `replay` or `headset`.
    pub source: String,
    /// The first part's `baseline_end_s`, for readers of one baseline.
    pub baseline_end_s: Option<u64>,
    pub seconds: Option<Seconds>,
    pub scores: Option<Scores>,
    pub parts: Vec<Part>,
    pub tasks: Vec<TaskStretch>,
}

/// The folder name of part `part` (from 1): `part-01`, ..., `part-99`, `part-100`.
pub fn part_dir(part: u32) -> String {
    format!("part-{part:02}")
}

/// The civil date of a day counted from 1970-01-01, in the proleptic Gregorian calendar.
fn civil(days: i64) -> (i64, i64, i64) {
    // Days are counted from 0000-03-01 so that the leap day is the last of its year.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The UTC date and time of day of `unix`, its fraction of a second dropped.
fn utc_parts(unix: f64) -> (i64, i64, i64, i64, i64, i64) {
    let whole = if unix.is_finite() {
        unix.floor() as i64
    } else {
        0
    };
    let (year, month, day) = civil(whole.div_euclid(86_400));
    let of_day = whole.rem_euclid(86_400);
    (
        year,
        month,
        day,
        of_day / 3600,
        of_day % 3600 / 60,
        of_day % 60,
    )
}

/// `unix` (seconds since 1970, UTC) as `2026-12-17T19:02:21Z`.
pub fn utc(unix: f64) -> String {
    let (y, mo, d, h, mi, s) = utc_parts(unix);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

/// The id of a session started at `started_unix`: `2026-12-17T19-02-21Z-focus`. The kinds are
/// `focus`, `meditation` and `record-only`.
pub fn session_id(started_unix: f64, kind: SessionKind) -> String {
    let (y, mo, d, h, mi, s) = utc_parts(started_unix);
    let kind = match kind {
        SessionKind::Focus => "focus",
        SessionKind::Meditation => "meditation",
        SessionKind::RecordOnly => "record-only",
    };
    format!("{y:04}-{mo:02}-{d:02}T{h:02}-{mi:02}-{s:02}Z-{kind}")
}

/// Make the folder of a new session: `<sessions_dir>/<id>`, or `<id>-2`, `<id>-3`, ... when
/// that exists. Returns the id used and the folder.
pub fn new_folder(sessions_dir: &Path, id: &str) -> io::Result<(String, PathBuf)> {
    fs::create_dir_all(sessions_dir)?;
    let mut n = 1u32;
    loop {
        let name = if n == 1 {
            id.to_string()
        } else {
            format!("{id}-{n}")
        };
        let path = sessions_dir.join(&name);
        match fs::create_dir(&path) {
            Ok(()) => return Ok((name, path)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && n < 10_000 => n += 1,
            Err(e) => return Err(e),
        }
    }
}

/// Write `session.json` whole: pretty JSON under another name, then renamed over the old file.
pub fn write_session(folder: &Path, session: &SessionFile) -> io::Result<()> {
    let text = serde_json::to_vec_pretty(session).map_err(io::Error::other)?;
    let tmp = folder.join("session.json.tmp");
    let written = fs::write(&tmp, text).and_then(|()| fs::rename(&tmp, folder.join(SESSION_FILE)));
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

/// The name of a folder, for sentences: never its whole path.
pub fn folder_name(folder: &Path) -> String {
    folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "(no name)".to_string())
}

/// Read `session.json` of a session folder. The error is a sentence that names the folder,
/// not its path.
pub fn read_session_file(folder: &Path) -> Result<SessionFile, String> {
    let name = folder_name(folder);
    let text = fs::read_to_string(folder.join(SESSION_FILE))
        .map_err(|e| format!("The session file of {name} could not be read: {e}."))?;
    parse_session(&name, &text)
}

/// The session file whose text is `text`, of the session folder named `name`. The error is a
/// sentence.
pub fn parse_session(name: &str, text: &str) -> Result<SessionFile, String> {
    let session: SessionFile = serde_json::from_str(text)
        .map_err(|e| format!("The session file of {name} is not a session file: {e}."))?;
    if session.format != FORMAT {
        return Err(format!(
            "The session file of {name} is not a session file: its format is not {FORMAT}."
        ));
    }
    Ok(session)
}

/// `metrics.jsonl` of a running session: one JSON line a second, each written whole.
pub struct MetricsLog {
    file: File,
}

impl MetricsLog {
    /// Create the file in `folder`, empty.
    pub fn create(folder: &Path) -> io::Result<MetricsLog> {
        Ok(MetricsLog {
            file: File::create(folder.join(METRICS_FILE))?,
        })
    }

    /// Add one line. The line and its line break go to the file in one write, with nothing
    /// kept back in memory.
    pub fn append(&mut self, line: &Metrics) -> io::Result<()> {
        let mut text = serde_json::to_string(line).map_err(io::Error::other)?;
        text.push('\n');
        self.file.write_all(text.as_bytes())?;
        self.file.flush()
    }
}

/// The lines of `metrics.jsonl` in `folder`. A last line that does not parse (cut short by a
/// crash) is left out; any other line that does not parse is an error.
pub fn read_metrics(folder: &Path) -> io::Result<Vec<serde_json::Value>> {
    parse_metrics(&fs::read_to_string(folder.join(METRICS_FILE))?)
}

/// The lines of a `metrics.jsonl` whose text is `text`, as [`read_metrics`].
pub fn parse_metrics(text: &str) -> io::Result<Vec<serde_json::Value>> {
    let rows: Vec<&str> = text.lines().filter(|row| !row.trim().is_empty()).collect();
    let mut lines = Vec::with_capacity(rows.len());
    for (n, row) in rows.iter().enumerate() {
        match serde_json::from_str(row) {
            Ok(value) => lines.push(value),
            Err(_) if n + 1 == rows.len() => {}
            Err(e) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("line {} of {METRICS_FILE}: {e}", n + 1),
                ))
            }
        }
    }
    Ok(lines)
}
