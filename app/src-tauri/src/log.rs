//! The Log: what the session folders hold. There is no database; every call reads the
//! folders again.
//!
//! [`scan`] lists the sessions of a sessions folder, [`read`] gives one of them whole, and
//! [`export_csv`] writes one row for each task stretch of every session.

use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use open_eno::analysis::pipeline::Metrics;
use open_eno::analysis::state::SessionKind;
use open_eno::record::{Marker, Meta};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::session_files::{
    folder_name, parse_session, part_dir, utc, EndedBy, Measure, Scores, Seconds, SessionFile,
    StateSeconds, TaskStretch, METRICS_FILE, SESSION_FILE,
};
use crate::summary::{self, LongestBoth, StretchCount, TaskTotals};

/// The name of the CSV file when no path is given.
pub const CSV_FILE: &str = "open-eno-work-log.csv";

/// The first line of the CSV. The state columns without a prefix are those of the app-style
/// measure; the `own_` ones are those of the baseline-relative measure.
pub const CSV_HEADER: &str = "session_id,kind,finished,session_start_utc,task,stretch_start_utc,\
start_s,end_s,duration_s,focused_s,calm_s,neither_s,no_reading_s,unassigned_s,own_baseline_s,\
own_focused_s,own_calm_s,own_neither_s,own_no_reading_s,own_unassigned_s,own_no_index_s,\
start_part,start_sample,end_part,end_sample";

// A session folder is read as untrusted input: people pass session folders to each other, so
// every number and name in one may have been written by someone else. The limits below are
// checked before a value is used to count, to loop, to allocate or to name a file.

// The limits a session is kept within are the engine's too (`session_files`): the longest
// timeline is 7 days, gaps included (a headset's battery lasts hours, so nothing the app
// records comes near it), and the most lines are those of 24 hours of signal, which bounds
// what is held of one session: each line kept is exactly a line of the analysis, so at most
// that many of at most [`MAX_LINE_BYTES`] each.
pub use crate::session_files::{MAX_LINES, MAX_MARKERS, MAX_PARTS, MAX_SESSION_S, MAX_TASKS};

/// The most sample positions a session of [`MAX_SESSION_S`] holds, at 250 a second.
const MAX_SAMPLES: u64 = 7 * 86_400 * 250;
/// The largest `session.json`, `meta.json` or `markers.jsonl` the Log reads: 4 MiB. The
/// app's own are a few kilobytes.
const MAX_SMALL_FILE: u64 = 4 * 1024 * 1024;
/// The largest `metrics.jsonl` the Log reads: 256 MiB. [`MAX_LINES`] lines of 1.9 kB, the
/// longest the engine wrote in this crate's tests, are 164 MB; the limit is that and a
/// margin of a half.
const MAX_METRICS_FILE: u64 = 256 * 1024 * 1024;
/// The longest line of `metrics.jsonl` the Log reads: 8 KiB. The longest line the engine
/// wrote in this crate's tests is 1860 bytes (a line with band powers, area values, the
/// baseline and sensor links has the most in it); the limit is about four times that.
pub const MAX_LINE_BYTES: usize = 8 * 1024;
/// What the Log reads of the recordings of one session, all parts together, in bytes of
/// `meta.json` and `markers.jsonl`: 16 MiB. The parts are read one after another, so without
/// this a session of [`MAX_PARTS`] parts could make the Log read 1000 times
/// [`MAX_SMALL_FILE`].
const MAX_PART_BYTES: u64 = 16 * 1024 * 1024;
/// The most jumps the Log reads in one part.
const MAX_JUMPS: usize = 1000;
/// The longest sentence of a session file the Log passes on, in characters.
const MAX_SENTENCE_CHARS: usize = 500;
/// The latest start the Log reads: the year 3000, in seconds since 1970.
const MAX_STARTED_UNIX: f64 = 32_503_680_000.0;

/// One session of the Log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionEntry {
    /// The session folder's name, which is what [`read`] takes.
    pub id: String,
    pub kind: SessionKind,
    pub started_unix: f64,
    pub planned_s: Option<u32>,
    /// For an unfinished session: as far as its lines and parts reach.
    pub actual_s: f64,
    /// False when the app quit or crashed before the session ended.
    pub finished: bool,
    pub ended_by: Option<EndedBy>,
    pub parts: u32,
    /// How many of the parts have no recording (it could not be started).
    pub unrecorded_parts: u32,
    pub model: String,
    pub measure: Measure,
    pub seconds: Seconds,
    pub scores: Scores,
    /// Sample positions of all parts together, lost ones counted.
    pub samples: u64,
    pub lost: u64,
    pub tasks: Vec<TaskStretch>,
    /// The counts of each task stretch, in the order of `tasks`.
    pub stretches: Vec<StretchCount>,
    /// What the session file says went wrong while saving, if anything.
    pub save_error: Option<String>,
    /// What else the session file says there is to know (it ended at a limit, the analysis
    /// stopped for a stretch).
    pub note: Option<String>,
}

/// A sentence from a session file, for showing: without control characters and no longer
/// than [`MAX_SENTENCE_CHARS`].
fn sentence(text: &Option<String>) -> Option<String> {
    text.as_ref().map(|text| {
        text.chars()
            .take(MAX_SENTENCE_CHARS)
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect()
    })
}

/// A folder that holds a session file the Log could not use.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Skipped {
    pub folder: String,
    pub reason: String,
}

/// The Log: its sessions, newest first, and what was skipped.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionList {
    pub sessions: Vec<SessionEntry>,
    pub skipped: Vec<Skipped>,
}

/// A marker of one part.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartMarker {
    pub part: u32,
    pub label: String,
    pub sample: u64,
    pub unix_time: f64,
}

/// One session whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionDetail {
    pub entry: SessionEntry,
    pub session: SessionFile,
    /// The lines of `metrics.jsonl`.
    pub metrics: Vec<Value>,
    pub longest_s: LongestBoth,
    pub tasks: Vec<TaskTotals>,
    /// The markers of every part, in the order of the parts.
    pub markers: Vec<PartMarker>,
    /// A sentence when not everything of the session is given here (it holds more markers
    /// than are read); `None` when all of it is.
    pub cut: Option<String>,
}

/// What [`export_csv`] wrote.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CsvWritten {
    pub path: String,
    pub file_name: String,
    pub rows: usize,
}

/// A session folder read: what an entry and a detail are made from.
struct Loaded {
    entry: SessionEntry,
    session: SessionFile,
    lines: Vec<Value>,
}

/// Open `path` inside a session folder for reading, only when it is a plain file (not a
/// link, which could lead outside the folder) of at most `limit` bytes. `Ok(None)` when
/// there is no such file. `what` and `name` are for the sentence.
fn open_plain(path: &Path, what: &str, name: &str, limit: u64) -> Result<Option<fs::File>, String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(format!(
                "{what} of the session {name} could not be read: {e}."
            ))
        }
    };
    if !meta.file_type().is_file() {
        return Err(format!(
            "{what} of the session {name} is not a plain file (it may be a link to another \
             place) and is not read."
        ));
    }
    if meta.len() > limit {
        return Err(format!(
            "{what} of the session {name} is larger than the Log reads ({} MB).",
            limit / (1024 * 1024)
        ));
    }
    fs::File::open(path)
        .map(Some)
        .map_err(|e| format!("{what} of the session {name} could not be read: {e}."))
}

/// The text of a small file inside a session folder, as [`open_plain`] opens it.
fn plain_file(path: &Path, what: &str, name: &str, limit: u64) -> Result<Option<String>, String> {
    let Some(file) = open_plain(path, what, name, limit)? else {
        return Ok(None);
    };
    let mut text = String::new();
    // The limit holds even if the file grows after it was measured.
    file.take(limit)
        .read_to_string(&mut text)
        .map_err(|e| format!("{what} of the session {name} could not be read: {e}."))?;
    Ok(Some(text))
}

/// Whether `value` is a length of time a session can have.
fn is_length(value: f64) -> bool {
    value.is_finite() && (0.0..=MAX_SESSION_S).contains(&value)
}

/// Refuse a session file whose numbers or names cannot be those of a session this app
/// wrote. Nothing in `session` is used before this has passed.
fn check_session(folder: &Path, name: &str, session: &SessionFile) -> Result<(), String> {
    let wrong = |what: &str| {
        Err(format!(
            "The session file of {name} cannot be used: {what}."
        ))
    };
    if !(session.started_unix.is_finite()
        && (0.0..=MAX_STARTED_UNIX).contains(&session.started_unix))
    {
        return wrong("its start is not a time");
    }
    if session.actual_s.is_some_and(|s| !is_length(s)) {
        return wrong("its length is not a length a session can have (at most 7 days)");
    }
    if session.tasks.len() > MAX_TASKS {
        return wrong("it lists more tasks than the Log reads");
    }
    if session.parts.len() > MAX_PARTS {
        return wrong("it lists more parts than the Log reads");
    }
    let mut last_start = 0.0;
    for task in &session.tasks {
        if !is_length(task.start_s) || task.start_s < last_start {
            return wrong("the start of a task is out of range or before the task ahead of it");
        }
        last_start = task.start_s;
        if task
            .end_s
            .is_some_and(|end_s| !is_length(end_s) || end_s < task.start_s)
        {
            return wrong("the end of a task is out of range or before its start");
        }
    }
    for (n, part) in session.parts.iter().enumerate() {
        // The only name from a session file that is joined to a path: it must be the name
        // the app itself gives the part with this number, so it cannot lead anywhere else.
        let expected = part_dir(n as u32 + 1);
        if part.dir != expected {
            return Err(format!(
                "The session file of {name} cannot be used: its part {} is not named {expected}.",
                n + 1
            ));
        }
        match fs::symlink_metadata(folder.join(&expected)) {
            // A part whose recording could not be started has no folder, and nothing is
            // looked for under its name.
            _ if !part.recorded => {}
            Ok(meta) if meta.file_type().is_dir() => {}
            Ok(_) => {
                return Err(format!(
                    "The part {expected} of the session {name} is not a folder (it may be a \
                     link to another place) and is not read."
                ))
            }
            Err(_) => {
                return Err(format!(
                    "The session {name} lists the part {expected} and has no such folder."
                ))
            }
        }
        if part.first_session_sample > MAX_SAMPLES {
            return wrong("a part begins later than a session can last (7 days)");
        }
        if !(part.gap_before_s.is_finite() && part.gap_before_s >= 0.0) {
            return wrong("the gap before a part is not a length of time");
        }
        if part.samples.is_some_and(|n| n > MAX_SAMPLES)
            || part.lost.is_some_and(|n| n > MAX_SAMPLES)
        {
            return wrong("a part holds more samples than a session can (7 days)");
        }
        if part.jumps.len() > MAX_JUMPS {
            return wrong("a part lists more jumps than the Log reads");
        }
        let (mut sample, mut session_sample) = (0, part.first_session_sample);
        for jump in &part.jumps {
            if jump.sample < sample
                || jump.session_sample < session_sample
                || jump.sample > MAX_SAMPLES
                || jump.session_sample > MAX_SAMPLES
            {
                return wrong("a jump inside a part is out of order or out of range");
            }
            (sample, session_sample) = (jump.sample, jump.session_sample);
        }
    }
    Ok(())
}

/// The lines of the session's `metrics.jsonl`, each an object whose `second` is later than
/// the line's before and within [`MAX_SESSION_S`].
///
/// The file is read one line at a time and each line is checked as it is read, so what is
/// held at once is one line of text (at most [`MAX_LINE_BYTES`]) and the lines accepted so
/// far (at most [`MAX_LINES`]); reading stops at the first line that cannot be used.
///
/// A line is accepted only if it reads as the library's own line of the analysis
/// ([`Metrics`]) and holds nothing else: written out again, the line read must be the same
/// JSON, so a key the analysis does not write, at any depth, refuses the line. What is kept
/// of a line is therefore what the analysis itself could have written. A last line that is
/// not JSON at all (cut short by a crash) is left out; any other is refused.
fn checked_lines(folder: &Path, name: &str) -> Result<Vec<Value>, String> {
    let what = format!("The file {METRICS_FILE}");
    let file = open_plain(&folder.join(METRICS_FILE), &what, name, MAX_METRICS_FILE)?
        .ok_or_else(|| format!("The session {name} has no file {METRICS_FILE}."))?;
    let refused = |why: String| format!("{what} of the session {name} cannot be used: {why}.");
    let mut reader = BufReader::new(file);
    let mut lines = Vec::new();
    let mut row = Vec::new();
    let mut number = 0usize;
    let mut last = 0u64;
    // A line that was not JSON: refused once a further line shows it was not the last.
    let mut broken: Option<usize> = None;
    loop {
        row.clear();
        // One byte more than a line may have, so that a longer one is seen without being
        // read to its end.
        let read = (&mut reader)
            .take(MAX_LINE_BYTES as u64 + 1)
            .read_until(b'\n', &mut row)
            .map_err(|e| format!("{what} of the session {name} could not be read: {e}."))?;
        if read == 0 {
            break;
        }
        number += 1;
        if row.last() == Some(&b'\n') {
            row.pop();
        } else if row.len() > MAX_LINE_BYTES {
            return Err(refused(format!(
                "line {number} is a line longer than the Log reads ({} kB)",
                MAX_LINE_BYTES / 1024
            )));
        }
        if row.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        if let Some(broken) = broken {
            return Err(refused(format!(
                "line {broken} is not a line of the analysis"
            )));
        }
        let Ok(line) = serde_json::from_slice::<Value>(&row) else {
            broken = Some(number);
            continue;
        };
        if lines.len() == MAX_LINES {
            return Err(refused(format!(
                "it has more lines than the Log reads ({MAX_LINES}, the seconds of 24 hours)"
            )));
        }
        // Read from the text, so that a key given twice is refused too.
        let Ok(typed) = serde_json::from_slice::<Metrics>(&row) else {
            return Err(refused(format!(
                "line {number} is not a line of the analysis"
            )));
        };
        if serde_json::to_value(&typed).ok().as_ref() != Some(&line) {
            return Err(refused(format!(
                "line {number} holds something that is not part of a line of the analysis"
            )));
        }
        if typed.second <= last || typed.second as f64 > MAX_SESSION_S {
            return Err(refused(format!(
                "the second of line {number} is not in order or is out of range"
            )));
        }
        last = typed.second;
        lines.push(line);
    }
    Ok(lines)
}

/// What is still read of the recordings of one session: see [`MAX_PART_BYTES`].
struct Budget {
    left: u64,
}

impl Budget {
    fn new() -> Budget {
        Budget {
            left: MAX_PART_BYTES,
        }
    }

    /// As [`plain_file`] within [`MAX_SMALL_FILE`], and within what is left for the session.
    fn read(&mut self, path: &Path, what: &str, name: &str) -> Result<Option<String>, String> {
        let over = || {
            format!(
                "The recordings of the session {name} hold more in their meta.json and \
                 markers.jsonl files than the Log reads of one session (16 MB)."
            )
        };
        if self.left == 0 {
            return Err(over());
        }
        let most = MAX_SMALL_FILE.min(self.left);
        let text = plain_file(path, what, name, most).map_err(|why| {
            let plain_and_larger =
                fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() > most);
            if most < MAX_SMALL_FILE && plain_and_larger {
                over()
            } else {
                why
            }
        })?;
        if let Some(text) = &text {
            self.left = self.left.saturating_sub(text.len() as u64);
        }
        Ok(text)
    }
}

/// The sample counts in the metadata of a part's recording: `None` when it has no metadata
/// file or the file cannot be used as one.
fn part_counts(
    folder: &Path,
    name: &str,
    dir: &str,
    budget: &mut Budget,
) -> Result<Option<(u64, u64)>, String> {
    let what = format!("The file meta.json of {dir}");
    let Some(text) = budget.read(&folder.join(dir).join("meta.json"), &what, name)? else {
        return Ok(None);
    };
    let Ok(meta) = serde_json::from_str::<Meta>(&text) else {
        return Ok(None);
    };
    if meta.samples > MAX_SAMPLES || meta.lost > MAX_SAMPLES {
        return Err(format!(
            "{what} of the session {name} cannot be used: it counts more samples than a \
             session can hold (7 days)."
        ));
    }
    Ok(Some((meta.samples, meta.lost)))
}

/// The id in the session file of `folder`, read as the Log reads one: the folder must be a
/// folder itself, the file one plain file within the size the Log reads, no link followed.
/// `None` when any of that does not hold.
pub(crate) fn session_id_at(folder: &Path) -> Option<String> {
    if !crate::session_files::is_real_dir(folder) {
        return None;
    }
    let name = folder_name(folder);
    let text = plain_file(
        &folder.join(SESSION_FILE),
        "The session file",
        &name,
        MAX_SMALL_FILE,
    )
    .ok()??;
    parse_session(&name, &text).ok().map(|session| session.id)
}

/// Read the session in `folder`, checking everything it says before using it. The error is
/// a sentence that names no path.
fn load(folder: &Path) -> Result<Loaded, String> {
    let name = folder_name(folder);
    match fs::symlink_metadata(folder) {
        Ok(meta) if meta.file_type().is_dir() => {}
        _ => {
            return Err(format!(
                "The session {name} is not a folder (it may be a link to another place) and \
                 is not read."
            ))
        }
    }
    let text = plain_file(
        &folder.join(SESSION_FILE),
        "The session file",
        &name,
        MAX_SMALL_FILE,
    )?
    .ok_or_else(|| format!("There is no saved session named {name}."))?;
    let mut session = parse_session(&name, &text)?;
    check_session(folder, &name, &session)?;
    let lines = checked_lines(folder, &name)?;

    // An unfinished session reaches as far as its lines, and as far as its last part
    // begins after a long gap.
    let reached = {
        let by_lines = lines
            .last()
            .and_then(|line| line["second"].as_u64())
            .unwrap_or(0);
        let by_parts = session.parts.last().map_or(0, |part| {
            let begins = part
                .jumps
                .last()
                .map_or(part.first_session_sample, |jump| jump.session_sample);
            begins / 250
        });
        by_lines.max(by_parts) as f64
    };
    let actual_s = match session.actual_s {
        Some(actual_s) if session.finished => actual_s,
        _ => reached,
    };
    let seconds = match session.seconds {
        Some(seconds) if session.finished => seconds,
        _ => summary::count_with_gaps(&lines, actual_s),
    };
    let scores = match session.scores {
        Some(scores) if session.finished => scores,
        _ => summary::scores(&lines),
    };
    let stretches = summary::by_stretch(&session.tasks, &lines, actual_s);
    // An open stretch reaches as far as the session does; its place in the recording is
    // not known.
    if let Some(last) = session.tasks.last_mut() {
        if last.end_s.is_none() {
            last.end_s = Some(actual_s.max(last.start_s));
        }
    }
    let (mut samples, mut lost) = (0u64, 0u64);
    let mut budget = Budget::new();
    for part in &session.parts {
        let counts = match (part.samples, part.lost) {
            (Some(samples), Some(lost)) => Some((samples, lost)),
            _ if !part.recorded => None,
            _ => part_counts(folder, &name, &part.dir, &mut budget)?,
        };
        if let Some((part_samples, part_lost)) = counts {
            samples = samples.saturating_add(part_samples);
            lost = lost.saturating_add(part_lost);
        }
    }
    let entry = SessionEntry {
        id: name,
        kind: session.kind,
        started_unix: session.started_unix,
        planned_s: session.planned_s,
        actual_s,
        finished: session.finished,
        ended_by: session.ended_by,
        parts: session.parts.len() as u32,
        unrecorded_parts: session.parts.iter().filter(|part| !part.recorded).count() as u32,
        model: session.model.clone(),
        measure: session.measure,
        seconds,
        scores,
        samples,
        lost,
        tasks: session.tasks.clone(),
        stretches,
        save_error: sentence(&session.save_error),
        note: sentence(&session.note),
    };
    Ok(Loaded {
        entry,
        session,
        lines,
    })
}

/// The direct subfolders of `sessions_dir`, in name order. A missing folder has none.
fn subfolders(sessions_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = match fs::read_dir(sessions_dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(format!(
                "The sessions folder {} could not be read: {e}.",
                folder_name(sessions_dir)
            ))
        }
    };
    let mut folders: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    Ok(folders)
}

/// The entry of every session of `sessions_dir`, oldest first, and what was skipped. Each
/// session's lines are let go once its entry is made: one session's lines are held at a
/// time, never those of the whole Log.
fn load_all(sessions_dir: &Path) -> Result<(Vec<SessionEntry>, Vec<Skipped>), String> {
    let mut entries = Vec::new();
    let mut skipped = Vec::new();
    for folder in subfolders(sessions_dir)? {
        // A folder without a session file is not a session.
        if fs::symlink_metadata(folder.join(SESSION_FILE)).is_err() {
            continue;
        }
        match load(&folder) {
            Ok(loaded) => entries.push(loaded.entry),
            Err(reason) => skipped.push(Skipped {
                folder: folder_name(&folder),
                reason,
            }),
        }
    }
    entries.sort_by(|a, b| {
        a.started_unix
            .total_cmp(&b.started_unix)
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok((entries, skipped))
}

/// The Log of `sessions_dir`: every session folder in it, newest first. A missing sessions
/// folder is an empty Log. A folder with no `session.json` is not a session and is passed
/// over; one whose files cannot be used (see the limits at the top of this file) is in
/// `skipped` with a sentence.
pub fn scan(sessions_dir: &Path) -> Result<SessionList, String> {
    let (mut sessions, skipped) = load_all(sessions_dir)?;
    sessions.reverse();
    Ok(SessionList { sessions, skipped })
}

/// Whether `id` can be the name of a session folder: one plain name, with nothing that
/// leads out of the sessions folder.
pub fn check_id(id: &str) -> Result<(), String> {
    let plain = !id.is_empty()
        && !id.starts_with('.')
        && !id.contains(['/', '\\', '\0'])
        && !id.contains("..")
        && !Path::new(id).is_absolute();
    if plain {
        Ok(())
    } else {
        Err("That is not the name of a saved session.".to_string())
    }
}

/// The markers in `markers.jsonl` of one part. A part without the file has none; a line
/// that is not a marker (the last may be cut short by a crash) is left out.
fn part_markers(
    folder: &Path,
    name: &str,
    part: u32,
    dir: &str,
    budget: &mut Budget,
    most: usize,
) -> Result<Vec<PartMarker>, String> {
    let what = format!("The file markers.jsonl of {dir}");
    let path = folder.join(dir).join("markers.jsonl");
    let Some(text) = budget.read(&path, &what, name)? else {
        return Ok(Vec::new());
    };
    Ok(text
        .lines()
        .filter_map(|line| serde_json::from_str::<Marker>(line).ok())
        .take(most)
        .map(|marker| PartMarker {
            part,
            label: marker.label,
            sample: marker.sample,
            unix_time: marker.unix_time,
        })
        .collect())
}

/// The session `id` of `sessions_dir`, whole. `id` must be the name of one direct subfolder;
/// anything else is refused before a file is opened.
pub fn read(sessions_dir: &Path, id: &str) -> Result<SessionDetail, String> {
    check_id(id)?;
    let folder = sessions_dir.join(id);
    if fs::symlink_metadata(folder.join(SESSION_FILE)).is_err() {
        return Err(format!("There is no saved session named {id}."));
    }
    let Loaded {
        entry,
        session,
        lines,
    } = load(&folder)?;
    // One budget for all parts: at most [`MAX_MARKERS`] markers and [`MAX_PART_BYTES`]
    // of their files in all.
    let mut markers: Vec<PartMarker> = Vec::new();
    let mut budget = Budget::new();
    for (n, part) in session.parts.iter().enumerate() {
        if !part.recorded || markers.len() > MAX_MARKERS {
            continue;
        }
        // One more than is given, to know whether there are more.
        let most = MAX_MARKERS + 1 - markers.len();
        markers.extend(part_markers(
            &folder,
            &entry.id,
            n as u32 + 1,
            &part.dir,
            &mut budget,
            most,
        )?);
    }
    let cut = (markers.len() > MAX_MARKERS).then(|| {
        markers.truncate(MAX_MARKERS);
        format!(
            "The session {} holds more than {MAX_MARKERS} markers: only the first \
             {MAX_MARKERS} are given.",
            entry.id
        )
    });
    Ok(SessionDetail {
        cut,
        longest_s: summary::longest(&lines),
        tasks: summary::by_task(&entry.tasks, &lines, entry.actual_s),
        markers,
        metrics: lines,
        session,
        entry,
    })
}

/// The characters a spreadsheet takes as the start of a formula, with their full-width
/// forms.
const FORMULA_STARTS: [char; 8] = [
    '=', '+', '-', '@', '\u{FF1D}', '\u{FF0B}', '\u{FF0D}', '\u{FF20}',
];

/// A CSV field of text a person typed or a file supplied (a task label, a session's name).
///
/// A spreadsheet may take a cell that begins with `=`, `+`, `-` or `@` as a formula to run,
/// and some split a field again at commas, semicolons or tabs. The rule, in one sentence:
/// every control character (tab, carriage return and line feed among them) becomes a space;
/// then a single quote is put before any of `=`, `+`, `-`, `@` and their full-width forms
/// that is the first character of the field or of a piece after a comma or a semicolon,
/// not counting white space and double quotes in front of it; then the field is put in
/// quotes with the quotes inside it doubled.
///
/// A spreadsheet shows a cell that begins with a single quote as text. An ordinary label
/// such as `deep-work` is unchanged; in `a, -b` the piece after the comma gets the quote:
/// `a, '-b`. Numbers the app formats itself are not text and do not pass through here: a
/// negative number stays a number.
pub fn csv_text(text: &str) -> String {
    let mut field = String::with_capacity(text.len() + 2);
    field.push('"');
    // Whether only white space and double quotes have come since the start of the field
    // or the last comma or semicolon.
    let mut at_start = true;
    for c in text.chars() {
        let c = if c.is_control() { ' ' } else { c };
        if at_start && FORMULA_STARTS.contains(&c) {
            field.push('\'');
        }
        at_start = matches!(c, ',' | ';') || (at_start && (c.is_whitespace() || c == '"'));
        if c == '"' {
            field.push('"');
        }
        field.push(c);
    }
    field.push('"');
    field
}

/// A CSV field of seconds: a number with at most 3 decimals.
pub fn csv_seconds(value: f64) -> String {
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text.is_empty() || text == "-" {
        "0".to_string()
    } else {
        text.to_string()
    }
}

/// The rows of one session: one for each task stretch.
fn csv_rows(entry: &SessionEntry) -> Vec<String> {
    let kind = serde_json::to_value(entry.kind)
        .ok()
        .and_then(|value| value.as_str().map(str::to_string))
        .unwrap_or_default();
    let states = |s: &StateSeconds| [s.focused, s.calm, s.neither, s.no_reading, s.unassigned];
    entry
        .tasks
        .iter()
        .zip(&entry.stretches)
        .map(|(task, stretch)| {
            let mut fields = vec![
                csv_text(&entry.id),
                kind.clone(),
                entry.finished.to_string(),
                utc(entry.started_unix),
                csv_text(task.label.as_deref().unwrap_or("")),
                utc(entry.started_unix + stretch.start_s),
                csv_seconds(stretch.start_s),
                csv_seconds(stretch.end_s),
                csv_seconds(stretch.end_s - stretch.start_s),
            ];
            fields.extend(states(&stretch.state.app).map(|n| n.to_string()));
            fields.push(stretch.state.own.baseline.to_string());
            fields.extend(states(&stretch.state.own).map(|n| n.to_string()));
            fields.push(stretch.state.own.no_index.to_string());
            fields.push(task.start.part.to_string());
            fields.push(task.start.sample.to_string());
            match task.end {
                Some(end) => fields.extend([end.part.to_string(), end.sample.to_string()]),
                None => fields.extend([String::new(), String::new()]),
            }
            fields.join(",")
        })
        .collect()
}

/// Write one row for each task stretch of every session [`scan`] lists, oldest session
/// first, to `out`, or to `open-eno-work-log.csv` in the sessions folder (replaced when it
/// is there). Lines end with CR LF.
pub fn export_csv(sessions_dir: &Path, out: Option<&Path>) -> Result<CsvWritten, String> {
    let (entries, _) = load_all(sessions_dir)?;
    let mut text = String::from(CSV_HEADER);
    text.push_str("\r\n");
    let mut rows = 0;
    for entry in &entries {
        for row in csv_rows(entry) {
            text.push_str(&row);
            text.push_str("\r\n");
            rows += 1;
        }
    }
    let path = match out {
        Some(path) => path.to_path_buf(),
        None => {
            fs::create_dir_all(sessions_dir).map_err(|e| {
                format!(
                    "The sessions folder {} could not be made: {e}.",
                    folder_name(sessions_dir)
                )
            })?;
            sessions_dir.join(CSV_FILE)
        }
    };
    let file_name = folder_name(&path);
    // Never through a link: what is already at the path is replaced only if it is a plain
    // file.
    if let Ok(meta) = fs::symlink_metadata(&path) {
        if !meta.file_type().is_file() {
            return Err(format!(
                "The file {file_name} could not be written: something that is not a plain \
                 file (it may be a link to another place) has that name."
            ));
        }
    }
    crate::session_files::replace_file(&path, text.as_bytes())
        .map_err(|e| format!("The file {file_name} could not be written: {e}."))?;
    Ok(CsvWritten {
        path: path.display().to_string(),
        file_name,
        rows,
    })
}
