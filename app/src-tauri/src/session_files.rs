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
use std::io::{self, Seek, Write};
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

/// The most lines `metrics.jsonl` of one session holds: the seconds of 24 hours of signal.
/// The engine ends a session there, and the Log reads no more.
pub const MAX_LINES: usize = 86_400;
/// The longest timeline of a session, gaps included: 7 days.
pub const MAX_SESSION_S: f64 = 7.0 * 86_400.0;
/// The most task stretches of one session.
pub const MAX_TASKS: usize = 1000;
/// The most parts of one session.
pub const MAX_PARTS: usize = 1000;
/// The most markers of one session.
pub const MAX_MARKERS: usize = 100_000;

/// How much one session may hold. The engine keeps a session within these, and the Log
/// reads a session only within [`Limits::default`]: the app writes no session its own Log
/// refuses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    pub lines: usize,
    pub session_s: f64,
    pub tasks: usize,
    pub parts: usize,
    pub markers: usize,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            lines: MAX_LINES,
            // An hour less than the Log reads: the recording runs on a little after the
            // line at which the engine ends the session.
            session_s: MAX_SESSION_S - 3600.0,
            tasks: MAX_TASKS,
            parts: MAX_PARTS,
            markers: MAX_MARKERS,
        }
    }
}

/// A place inside a part from which its samples lie further on on the session timeline: the
/// link went silent for longer than the packet counter can express and then carried on, so
/// the recording's sample numbers run on while the session's time moved by what the clock
/// measured. A new baseline begins at every jump.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Jump {
    /// The part's sample from which the jump holds.
    pub sample: u64,
    /// The position of that sample on the session timeline.
    pub session_sample: u64,
    /// The session second at which the baseline begun at the jump closed, if it did.
    pub baseline_end_s: Option<u64>,
}

fn yes() -> bool {
    true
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
    /// False when the part's recording could not be started: the part then has no folder,
    /// and its lines are in `metrics.jsonl` all the same.
    #[serde(default = "yes")]
    pub recorded: bool,
    /// The jumps inside the part, in order; none in most parts.
    #[serde(default)]
    pub jumps: Vec<Jump>,
}

impl Part {
    /// The position on the session timeline of the part's sample `sample`:
    /// `first_session_sample + sample`, or from the last jump at or before `sample`.
    pub fn session_sample(&self, sample: u64) -> u64 {
        match self.jumps.iter().rev().find(|jump| jump.sample <= sample) {
            Some(jump) => jump.session_sample + (sample - jump.sample),
            None => self.first_session_sample + sample,
        }
    }
}

/// How a session ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndedBy {
    User,
    PlannedLength,
    SourceEnded,
    /// The session reached the most the app keeps of one session.
    Limit,
    /// The app was quit or its window closed.
    Quit,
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
    /// The first thing that went wrong while saving, as a sentence; written at the end.
    #[serde(default)]
    pub save_error: Option<String>,
    /// Something else to know about the session, as a sentence: that it ended at a limit,
    /// or that the analysis stopped for a stretch.
    #[serde(default)]
    pub note: Option<String>,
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

/// `open(2)` flag: fail if the last part of the path is a link.
#[cfg(target_os = "macos")]
const O_NOFOLLOW: i32 = 0x0100;
#[cfg(not(target_os = "macos"))]
const O_NOFOLLOW: i32 = 0o400000;
/// `open(2)` flag: do not wait on what is opened (a pipe someone put under the name).
#[cfg(target_os = "macos")]
const O_NONBLOCK: i32 = 0x0004;
#[cfg(not(target_os = "macos"))]
const O_NONBLOCK: i32 = 0o4000;

/// Whether `path` is a folder itself, not a link to one.
pub fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_dir())
}

fn not_a_real_folder(dir: &Path) -> io::Error {
    io::Error::other(format!(
        "{} is not a folder (it may be a link to another place)",
        folder_name(dir)
    ))
}

/// Make the file `path` for writing. It must not be there yet, under any form: nothing that
/// has the name, a link included, is opened or written through.
pub fn create_new_file(path: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .custom_flags(O_NOFOLLOW)
        .open(path)
}

/// Put `bytes` in the file `path`, in place of what has that name: written to a new file
/// beside it (`<name>.tmp`, made new, so never through a link), put on the disk, and
/// renamed over the name, which replaces a link of that name and does not follow it. The
/// folder the file is in must be a folder itself, not a link.
pub fn write_replacing(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path.parent().ok_or_else(|| io::Error::other("no folder"))?;
    if !is_real_dir(dir) {
        return Err(not_a_real_folder(dir));
    }
    replace_file(path, bytes)
}

/// As [`write_replacing`] without the look at the folder: for a place a person chose with
/// the system's panel, which may lie in a folder they reach through a link.
pub fn replace_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path.parent().ok_or_else(|| io::Error::other("no folder"))?;
    let mut name = path
        .file_name()
        .ok_or_else(|| io::Error::other("no file name"))?
        .to_os_string();
    name.push(".tmp");
    let tmp = dir.join(name);
    // What is left under the temporary name (by a crash, or put there) is taken away, not
    // opened: removing a link removes the link.
    match fs::remove_file(&tmp) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let written = (|| {
        let mut file = create_new_file(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&tmp, path)?;
        sync_dir(dir)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

/// Ask the system to put what was written to the folder `dir` itself (a new name, a
/// rename) on the disk.
pub fn sync_dir(dir: &Path) -> io::Result<()> {
    File::open(dir)?.sync_all()
}

/// Ask the system to put every plain file of the folder `dir`, and the folder, on the disk.
pub fn sync_files(dir: &Path) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if fs::symlink_metadata(&path)?.is_file() {
            File::open(&path)?.sync_all()?;
        }
    }
    sync_dir(dir)
}

/// Write `session.json` whole: pretty JSON under another name, put on the disk, then renamed
/// over the old file, and the rename put on the disk. After a power loss the file is the
/// old one or the new one, never a part of either.
pub fn write_session(folder: &Path, session: &SessionFile) -> io::Result<()> {
    let text = serde_json::to_vec_pretty(session).map_err(io::Error::other)?;
    write_replacing(&folder.join(SESSION_FILE), &text)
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

/// How many lines are written between two requests to put `metrics.jsonl` on the disk.
pub const SYNC_EVERY_LINES: u32 = 10;

/// `metrics.jsonl` of a running session: one JSON line a second, each written whole.
pub struct MetricsLog {
    file: File,
    /// The length of the file after the last whole line.
    good: u64,
    /// Lines written since the file was last put on the disk.
    unsynced: u32,
}

impl MetricsLog {
    /// Create the file in `folder`, empty. The folder must be a folder itself, and nothing
    /// may have the file's name yet.
    pub fn create(folder: &Path) -> io::Result<MetricsLog> {
        if !is_real_dir(folder) {
            return Err(not_a_real_folder(folder));
        }
        let file = create_new_file(&folder.join(METRICS_FILE))?;
        sync_dir(folder)?;
        Ok(MetricsLog {
            file,
            good: 0,
            unsynced: 0,
        })
    }

    /// Add one line. The line and its line break go to the file in one write, with nothing
    /// kept back in memory.
    /// When the write fails, what it wrote of the line is taken off again, so that the file
    /// ends with its last whole line; the caller then writes no more.
    pub fn append(&mut self, line: &Metrics) -> io::Result<()> {
        let mut text = serde_json::to_string(line).map_err(io::Error::other)?;
        text.push('\n');
        if let Err(e) = self.file.write_all(text.as_bytes()) {
            let _ = self.file.set_len(self.good);
            let _ = self.file.seek(io::SeekFrom::Start(self.good));
            let _ = self.file.sync_all();
            return Err(e);
        }
        self.good += text.len() as u64;
        self.unsynced += 1;
        Ok(())
    }

    /// Put the file on the disk if [`SYNC_EVERY_LINES`] lines were written since it last
    /// was. A failure here comes after whole lines: nothing is taken off the file.
    pub fn sync_if_due(&mut self) -> io::Result<()> {
        if self.unsynced >= SYNC_EVERY_LINES {
            self.sync()?;
        }
        Ok(())
    }

    /// Put the file on the disk.
    pub fn sync(&mut self) -> io::Result<()> {
        self.unsynced = 0;
        self.file.sync_all()
    }

    /// Where the file the lines go to is, seen from `folder`. Links are not followed: a
    /// folder or a file that is a link is not the session's.
    pub fn place(&self, folder: &Path) -> Place {
        use std::os::unix::fs::MetadataExt;
        match fs::symlink_metadata(folder) {
            Ok(meta) if meta.file_type().is_dir() => {}
            Ok(_) => return Place::Gone,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Place::Gone,
            Err(_) => return Place::Unknown,
        }
        let named = fs::symlink_metadata(folder.join(METRICS_FILE));
        match (self.file.metadata(), named) {
            (Ok(open), Ok(named))
                if named.file_type().is_file()
                    && open.dev() == named.dev()
                    && open.ino() == named.ino() =>
            {
                Place::Here
            }
            (Ok(_), Ok(_)) => Place::Gone,
            (_, Err(e)) if e.kind() == io::ErrorKind::NotFound => Place::Gone,
            _ => Place::Unknown,
        }
    }

    /// Carry on in the file named `metrics.jsonl` in `folder` as it is now, after its last
    /// byte: for a folder that came back under another identity (a disk mounted again).
    ///
    /// Refused unless the folder is a folder itself and the name is one plain file with no
    /// other name: a link is not followed (the open fails on one), and what was opened is
    /// looked at itself, so nothing can be put under the name between the look and the
    /// open.
    pub fn reopen(&mut self, folder: &Path) -> io::Result<()> {
        use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
        if !is_real_dir(folder) {
            return Err(not_a_real_folder(folder));
        }
        let mut file = fs::OpenOptions::new()
            .append(true)
            .custom_flags(O_NOFOLLOW | O_NONBLOCK)
            .open(folder.join(METRICS_FILE))?;
        let meta = file.metadata()?;
        if !meta.file_type().is_file() || meta.nlink() != 1 {
            return Err(io::Error::other(
                "metrics.jsonl is not one plain file of its own",
            ));
        }
        self.good = file.seek(io::SeekFrom::End(0))?;
        self.file = file;
        self.unsynced = 0;
        Ok(())
    }
}

/// What [`MetricsLog::place`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The name in the folder is the file the lines go to.
    Here,
    /// The name is not there, or is another file.
    Gone,
    /// It could not be looked at (the folder cannot be read just now): nothing is known.
    Unknown,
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
