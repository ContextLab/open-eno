//! The Log: what the session folders hold. There is no database; every call reads the
//! folders again.
//!
//! [`scan`] lists the sessions of a sessions folder, [`read`] gives one of them whole, and
//! [`export_csv`] writes one row for each task stretch of every session.

use std::fs;
use std::path::{Path, PathBuf};

use open_eno::analysis::state::SessionKind;
use open_eno::record::{Marker, Meta};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::session_files::{
    folder_name, read_metrics, read_session_file, utc, EndedBy, Measure, Scores, Seconds,
    SessionFile, StateSeconds, TaskStretch, METRICS_FILE, SESSION_FILE,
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

/// The metadata of a part's recording, if it can be read.
fn part_meta(folder: &Path, dir: &str) -> Option<Meta> {
    let text = fs::read_to_string(folder.join(dir).join("meta.json")).ok()?;
    serde_json::from_str(&text).ok()
}

/// Read the session in `folder`. The error is a sentence that names no path.
fn load(folder: &Path) -> Result<Loaded, String> {
    let name = folder_name(folder);
    let mut session = read_session_file(folder)?;
    if let Some(missing) = session.parts.iter().find(|p| !folder.join(&p.dir).is_dir()) {
        return Err(format!(
            "The session {name} lists the part {} and has no such folder.",
            missing.dir
        ));
    }
    let lines = read_metrics(folder).map_err(|e| {
        format!("The file {METRICS_FILE} of the session {name} could not be read: {e}.")
    })?;

    // An unfinished session reaches as far as its lines, and as far as its last part
    // begins after a long gap.
    let reached = {
        let by_lines = lines
            .last()
            .and_then(|line| line["second"].as_u64())
            .unwrap_or(0);
        let by_parts = session
            .parts
            .last()
            .map_or(0, |part| part.first_session_sample / 250);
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
            last.end_s = Some(actual_s);
        }
    }
    let (mut samples, mut lost) = (0u64, 0u64);
    for part in &session.parts {
        let meta = match (part.samples, part.lost) {
            (Some(samples), Some(lost)) => Some((samples, lost)),
            _ => part_meta(folder, &part.dir).map(|meta| (meta.samples, meta.lost)),
        };
        if let Some((part_samples, part_lost)) = meta {
            samples += part_samples;
            lost += part_lost;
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
        model: session.model.clone(),
        measure: session.measure,
        seconds,
        scores,
        samples,
        lost,
        tasks: session.tasks.clone(),
        stretches,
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

/// Every session of `sessions_dir` with what it needs for a detail, oldest first, and what
/// was skipped.
fn load_all(sessions_dir: &Path) -> Result<(Vec<Loaded>, Vec<Skipped>), String> {
    let mut loaded = Vec::new();
    let mut skipped = Vec::new();
    for folder in subfolders(sessions_dir)? {
        // A folder without a session file is not a session.
        if !folder.join(SESSION_FILE).is_file() {
            continue;
        }
        match load(&folder) {
            Ok(session) => loaded.push(session),
            Err(reason) => skipped.push(Skipped {
                folder: folder_name(&folder),
                reason,
            }),
        }
    }
    loaded.sort_by(|a, b| {
        a.entry
            .started_unix
            .total_cmp(&b.entry.started_unix)
            .then_with(|| a.entry.id.cmp(&b.entry.id))
    });
    Ok((loaded, skipped))
}

/// The Log of `sessions_dir`: every session folder in it, newest first. A missing sessions
/// folder is an empty Log. A folder with no `session.json` is not a session and is passed
/// over; one whose session file cannot be used, or that lacks a part its file lists, or
/// whose lines cannot be read, is in `skipped` with a sentence.
pub fn scan(sessions_dir: &Path) -> Result<SessionList, String> {
    let (loaded, skipped) = load_all(sessions_dir)?;
    Ok(SessionList {
        sessions: loaded.into_iter().rev().map(|l| l.entry).collect(),
        skipped,
    })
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

/// The markers in `markers.jsonl` of one part. A last line cut short by a crash is left out.
fn part_markers(folder: &Path, part: u32, dir: &str) -> Vec<PartMarker> {
    let Ok(text) = fs::read_to_string(folder.join(dir).join("markers.jsonl")) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| serde_json::from_str::<Marker>(line).ok())
        .map(|marker| PartMarker {
            part,
            label: marker.label,
            sample: marker.sample,
            unix_time: marker.unix_time,
        })
        .collect()
}

/// The session `id` of `sessions_dir`, whole. `id` must be the name of one direct subfolder;
/// anything else is refused before a file is opened.
pub fn read(sessions_dir: &Path, id: &str) -> Result<SessionDetail, String> {
    check_id(id)?;
    let folder = sessions_dir.join(id);
    if !folder.join(SESSION_FILE).is_file() {
        return Err(format!("There is no saved session named {id}."));
    }
    let Loaded {
        entry,
        session,
        lines,
    } = load(&folder)?;
    let markers = session
        .parts
        .iter()
        .enumerate()
        .flat_map(|(n, part)| part_markers(&folder, n as u32 + 1, &part.dir))
        .collect();
    Ok(SessionDetail {
        longest_s: summary::longest(&lines),
        tasks: summary::by_task(&entry.tasks, &lines, entry.actual_s),
        markers,
        metrics: lines,
        session,
        entry,
    })
}

/// A CSV field: in quotes, with quotes doubled, when it holds a comma, a quote, a carriage
/// return or a line feed.
fn field(text: &str) -> String {
    if text.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

/// Seconds with at most 3 decimals.
fn seconds(value: f64) -> String {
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
                field(&entry.id),
                kind.clone(),
                entry.finished.to_string(),
                utc(entry.started_unix),
                field(task.label.as_deref().unwrap_or("")),
                utc(entry.started_unix + stretch.start_s),
                seconds(stretch.start_s),
                seconds(stretch.end_s),
                seconds(stretch.end_s - stretch.start_s),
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
    let (loaded, _) = load_all(sessions_dir)?;
    let mut text = String::from(CSV_HEADER);
    text.push_str("\r\n");
    let mut rows = 0;
    for session in &loaded {
        for row in csv_rows(&session.entry) {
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
    fs::write(&path, text)
        .map_err(|e| format!("The file {file_name} could not be written: {e}."))?;
    Ok(CsvWritten {
        path: path.display().to_string(),
        file_name,
        rows,
    })
}
