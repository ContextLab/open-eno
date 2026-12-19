//! Counting the seconds of a session from its lines.
//!
//! Every count is made for both measures: the app-style one (`app`, `app_clean`, `app_state`
//! of a line) and the baseline-relative one (`focus`, `in_baseline`, `state`). The lines are
//! JSON values, as `metrics.jsonl` holds them, so the same functions serve a running session
//! and a folder read back. A count says what the rule gave for each second; it does not say
//! what state a person was in.

use open_eno::analysis::appstyle::{score, CALM_LEVEL, FOCUS_LEVEL};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::session_files::{Measure, Scores, Seconds, StateSeconds, TaskStretch};

/// What one line counts as under one measure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Baseline,
    Focused,
    Calm,
    Neither,
    NoReading,
    Unassigned,
}

/// The category of a state label as a line holds it; `null` (no label is given in a
/// record-only session) is `Unassigned`.
fn of_label(label: &Value) -> Category {
    match label.as_str() {
        Some("focused") => Category::Focused,
        Some("calm") => Category::Calm,
        Some("neither") => Category::Neither,
        Some("no_reading") => Category::NoReading,
        _ => Category::Unassigned,
    }
}

/// What `line` counts as under `measure`. Own: a line of the baseline is `Baseline`, any
/// other goes by its `state`. App: by its `app_state`.
pub fn category(line: &Value, measure: Measure) -> Category {
    match measure {
        Measure::Own if line["in_baseline"] == true => Category::Baseline,
        Measure::Own => of_label(&line["state"]),
        Measure::App => of_label(&line["app_state"]),
    }
}

fn add_category(seconds: &mut StateSeconds, category: Category) {
    match category {
        Category::Baseline => seconds.baseline += 1,
        Category::Focused => seconds.focused += 1,
        Category::Calm => seconds.calm += 1,
        Category::Neither => seconds.neither += 1,
        Category::NoReading => seconds.no_reading += 1,
        Category::Unassigned => seconds.unassigned += 1,
    }
}

/// The keys of a line that this module reads.
pub const KEYS_READ: [&str; 7] = [
    "second",
    "in_baseline",
    "state",
    "app_state",
    "focus",
    "app",
    "app_clean",
];

/// `line` with only the keys this module reads: every count, score and run here comes out
/// the same from it as from the whole line. A running session keeps its lines like this (a
/// whole line is some 1.9 kB, this about a tenth).
pub fn slim(line: &Value) -> Value {
    let mut kept = serde_json::Map::new();
    for key in KEYS_READ {
        match line.get(key) {
            // Of the app-style values only the two ratios are read.
            Some(Value::Object(app)) if key == "app" => {
                let ratios: serde_json::Map<String, Value> = ["calm", "focus"]
                    .iter()
                    .filter_map(|name| Some((name.to_string(), app.get(*name)?.clone())))
                    .collect();
                kept.insert(key.to_string(), Value::Object(ratios));
            }
            Some(value) => {
                kept.insert(key.to_string(), value.clone());
            }
            None => {}
        }
    }
    Value::Object(kept)
}

/// Count one line into `seconds`.
pub fn add_line(seconds: &mut Seconds, line: &Value) {
    add_category(&mut seconds.own, category(line, Measure::Own));
    add_category(&mut seconds.app, category(line, Measure::App));
    if line["focus"].is_null() {
        seconds.own.no_index += 1;
    }
    if line["app"].is_null() {
        seconds.app.no_index += 1;
    }
}

/// Count `gap` seconds that have no line (a long gap) into `seconds`: no reading in both
/// measures, and said apart.
pub fn add_gap(seconds: &mut Seconds, gap: u64) {
    seconds.own.no_reading += gap;
    seconds.app.no_reading += gap;
    seconds.gap_without_lines += gap;
}

fn add_seconds(to: &mut Seconds, from: &Seconds) {
    for (a, b) in [(&mut to.app, &from.app), (&mut to.own, &from.own)] {
        a.baseline += b.baseline;
        a.focused += b.focused;
        a.calm += b.calm;
        a.neither += b.neither;
        a.no_reading += b.no_reading;
        a.unassigned += b.unassigned;
        a.no_index += b.no_index;
    }
    to.gap_without_lines += from.gap_without_lines;
}

/// The seconds of `lines` under each label, for both measures. Own `no_index` counts the
/// lines without `focus`, app `no_index` those without `app`. Seconds that have no line are
/// not counted here (`gap_without_lines` is 0): see [`count_with_gaps`].
pub fn count(lines: &[Value]) -> Seconds {
    let mut seconds = Seconds::default();
    for line in lines {
        add_line(&mut seconds, line);
    }
    seconds
}

/// The session second of a line.
fn second_of(line: &Value) -> u64 {
    line["second"].as_u64().unwrap_or(0)
}

/// The whole seconds of a session `total_s` long that have no line, as runs of seconds
/// (first, last): every second from 1 to the last whole one that no line carries. These are
/// the seconds of long gaps, and those of rows the analysis did not use. The runs are never
/// spelt out second by second, so a long gap costs nothing.
fn missing_runs(lines: &[Value], total_s: f64) -> Vec<(u64, u64)> {
    let whole = if total_s.is_finite() && total_s > 0.0 {
        total_s.floor() as u64
    } else {
        0
    };
    let mut runs = Vec::new();
    let mut expected: u64 = 1;
    for line in lines {
        let second = second_of(line);
        let last = second.saturating_sub(1).min(whole);
        if expected <= last {
            runs.push((expected, last));
        }
        expected = expected.max(second.saturating_add(1));
    }
    if expected <= whole {
        runs.push((expected, whole));
    }
    runs
}

/// How many seconds `runs` hold.
fn run_seconds(runs: &[(u64, u64)]) -> u64 {
    runs.iter().fold(0u64, |sum, (first, last)| {
        sum.saturating_add(last - first + 1)
    })
}

/// As [`count`] for a session `total_s` long, with its whole seconds that have no line
/// counted as no reading in both measures and in `gap_without_lines`.
pub fn count_with_gaps(lines: &[Value], total_s: f64) -> Seconds {
    let mut seconds = count(lines);
    add_gap(&mut seconds, run_seconds(&missing_runs(lines, total_s)));
    seconds
}

/// The app-style scores of `lines`: the library's `score` of every line's `app.calm` at
/// [`CALM_LEVEL`] and of every line's `app.focus` at [`FOCUS_LEVEL`], with the number of
/// lines that have app-style values and how many of those were not clean.
pub fn scores(lines: &[Value]) -> Scores {
    let ratio = |name: &str| -> Vec<Option<f64>> {
        lines.iter().map(|l| l["app"][name].as_f64()).collect()
    };
    let with_app = lines.iter().filter(|l| !l["app"].is_null());
    Scores {
        calm: score(&ratio("calm"), CALM_LEVEL),
        focus: score(&ratio("focus"), FOCUS_LEVEL),
        counted_s: with_app.clone().count() as u64,
        not_clean_s: with_app.filter(|l| l["app_clean"] != true).count() as u64,
    }
}

/// The longest run of consecutive seconds under each of two labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Longest {
    pub focused: u64,
    pub calm: u64,
}

/// [`Longest`] for both measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LongestBoth {
    pub app: Longest,
    pub own: Longest,
}

fn longest_of(lines: &[Value], measure: Measure, wanted: Category) -> u64 {
    let (mut best, mut run, mut last) = (0u64, 0u64, 0u64);
    for line in lines {
        let second = second_of(line);
        // A second without a line between two lines breaks the run.
        let follows = second == last + 1;
        last = second;
        if category(line, measure) == wanted {
            run = if follows { run + 1 } else { 1 };
            best = best.max(run);
        } else {
            run = 0;
        }
    }
    best
}

/// The longest runs of consecutive seconds labelled focused and calm, for both measures.
pub fn longest(lines: &[Value]) -> LongestBoth {
    let of = |measure| Longest {
        focused: longest_of(lines, measure, Category::Focused),
        calm: longest_of(lines, measure, Category::Calm),
    };
    LongestBoth {
        app: of(Measure::App),
        own: of(Measure::Own),
    }
}

/// The totals of one task label over the session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskTotals {
    pub label: Option<String>,
    /// How many stretches carried the label.
    pub stretches: u32,
    /// Their lengths added up, in seconds.
    pub seconds: f64,
    pub state: Seconds,
    /// The app-style scores over the lines of those stretches.
    pub scores: Scores,
}

/// The counts of one task stretch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StretchCount {
    pub label: Option<String>,
    pub start_s: f64,
    pub end_s: f64,
    pub state: Seconds,
}

/// The stretch that holds session time `t`: the last one that starts at or before it, or
/// the first when `t` is before every start. `tasks` are in the order of their starts, as
/// the engine writes them.
fn stretch_at(tasks: &[TaskStretch], t: f64) -> usize {
    tasks
        .partition_point(|task| task.start_s <= t)
        .saturating_sub(1)
}

/// For each stretch, the lines that belong to it and the seconds without a line that do.
/// The line of second `n` belongs to the stretch that holds session time `n − 1`.
fn split<'a>(
    tasks: &[TaskStretch],
    lines: &'a [Value],
    total_s: f64,
) -> Vec<(Vec<&'a Value>, u64)> {
    let mut parts: Vec<(Vec<&Value>, u64)> = vec![(Vec::new(), 0); tasks.len()];
    if tasks.is_empty() {
        return parts;
    }
    for line in lines {
        let t = second_of(line).saturating_sub(1) as f64;
        parts[stretch_at(tasks, t)].0.push(line);
    }
    // The seconds from which each stretch counts: second `n` belongs to the stretch that
    // holds time `n − 1`. A run of seconds without lines is cut at these and each piece
    // goes to one stretch whole.
    let mut cuts: Vec<u64> = tasks
        .iter()
        .map(|task| (task.start_s.max(0.0).ceil() as u64).saturating_add(1))
        .collect();
    cuts.sort_unstable();
    for (first, last) in missing_runs(lines, total_s) {
        let mut from = first;
        while from <= last {
            let next_cut = cuts.partition_point(|cut| *cut <= from);
            let to = cuts
                .get(next_cut)
                .map_or(last, |cut| last.min(cut.saturating_sub(1)));
            let stretch = stretch_at(tasks, (from - 1) as f64);
            parts[stretch].1 = parts[stretch].1.saturating_add(to - from + 1);
            if to == u64::MAX {
                break;
            }
            from = to + 1;
        }
    }
    parts
}

fn count_refs(lines: &[&Value], gap: u64) -> Seconds {
    let mut seconds = Seconds::default();
    for line in lines {
        add_line(&mut seconds, line);
    }
    add_gap(&mut seconds, gap);
    seconds
}

/// The counts of each stretch, in order. An open stretch ends at `total_s`. The line of
/// second `n` belongs to the stretch that holds session time `n − 1`; lines before the first
/// stretch's start belong to the first. Seconds without a line are counted as in
/// [`count_with_gaps`].
pub fn by_stretch(tasks: &[TaskStretch], lines: &[Value], total_s: f64) -> Vec<StretchCount> {
    tasks
        .iter()
        .zip(split(tasks, lines, total_s))
        .map(|(task, (own_lines, gap))| StretchCount {
            label: task.label.clone(),
            start_s: task.start_s,
            end_s: task.end_s.unwrap_or(total_s),
            state: count_refs(&own_lines, gap),
        })
        .collect()
}

/// The totals of each task label, in order of first appearance: the stretches with the same
/// label added up.
pub fn by_task(tasks: &[TaskStretch], lines: &[Value], total_s: f64) -> Vec<TaskTotals> {
    let mut totals: Vec<(TaskTotals, Vec<Value>)> = Vec::new();
    for (task, (own_lines, gap)) in tasks.iter().zip(split(tasks, lines, total_s)) {
        let at = match totals.iter().position(|(t, _)| t.label == task.label) {
            Some(at) => at,
            None => {
                totals.push((
                    TaskTotals {
                        label: task.label.clone(),
                        stretches: 0,
                        seconds: 0.0,
                        state: Seconds::default(),
                        scores: Scores::default(),
                    },
                    Vec::new(),
                ));
                totals.len() - 1
            }
        };
        let (total, kept) = &mut totals[at];
        total.stretches += 1;
        total.seconds += task.end_s.unwrap_or(total_s) - task.start_s;
        add_seconds(&mut total.state, &count_refs(&own_lines, gap));
        kept.extend(own_lines.into_iter().cloned());
    }
    totals
        .into_iter()
        .map(|(mut total, kept)| {
            total.scores = scores(&kept);
            total
        })
        .collect()
}
