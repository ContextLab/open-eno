//! The session engine on one replayed link: a real `Headset` of the library reads a recording
//! through the replay transport, and the engine writes the session folder and sends events.

mod support;

use std::path::Path;

use open_eno::analysis::pipeline::{Analyzer, Config};
use open_eno::analysis::state::SessionKind;
use open_eno::replay::read_recording;
use open_eno_app::engine::{BaselineProgress, Event, Phase};
use open_eno_app::log::scan;
use open_eno_app::session_files::{
    part_dir, read_metrics, EndedBy, Limits, Measure, Scores, StateSeconds, MAX_LINES, MAX_MARKERS,
    MAX_PARTS, MAX_SESSION_S, MAX_TASKS, RECORDING_FILES,
};
use open_eno_app::settings::Settings;
use open_eno_app::source::{ReplaySpec, Source};
use open_eno_app::summary::{count, scores};
use serde_json::Value;
use support::session::{
    args, args_with_task, assert_own_state, link, names, run, run_within, stepped_dir,
    try_run_with, Session,
};
use support::{direct, fixture, packets, recording, signals, TempDir};

/// The lines the library's analyzer gives for the rows of the recording in `dir`, pushed in
/// one call: the independent path.
fn direct_of(dir: &Path, kind: SessionKind) -> Vec<Value> {
    direct(&read_recording(dir).unwrap().data, Config::new(kind))
}

fn own(baseline: u64, focused: u64, neither: u64, no_reading: u64, no_index: u64) -> StateSeconds {
    StateSeconds {
        baseline,
        focused,
        neither,
        no_reading,
        no_index,
        ..StateSeconds::default()
    }
}

/// Every string anywhere in `value`.
fn strings(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::String(s) => found.push(s.clone()),
        Value::Array(items) => items.iter().for_each(|v| strings(v, found)),
        Value::Object(map) => {
            for (key, v) in map {
                found.push(key.clone());
                strings(v, found);
            }
        }
        _ => {}
    }
}

/// The states `stepped()` gives a Focus session, by the library's own tests.
fn assert_stepped_states(lines: &[Value]) {
    assert_own_state(lines, 1, 60, "-");
    assert_own_state(lines, 61, 69, "neither");
    assert_own_state(lines, 70, 113, "focused");
    assert_own_state(lines, 114, 160, "neither");
}

#[test]
fn a_focus_session_gives_the_known_states_and_the_folder_of_the_design() {
    let dir = TempDir::new("engine-focus");
    let stepped = stepped_dir(&dir);
    let sessions = dir.join("sessions");
    let mut s = run(
        link(vec![stepped.clone()], 0.0),
        args_with_task(SessionKind::Focus, "write"),
        &sessions,
    );
    assert!(s.started.saved);
    assert_eq!(s.started.baseline_s, 60);
    assert_eq!(s.started.measure, Measure::App);
    assert_eq!(s.started.model, "fsaverage-eloreta-5areas-1");
    assert_eq!(s.started.numbers["enter_sd"], 3.5);
    assert_eq!(
        s.started.folder_name.as_deref(),
        Some(s.started.id.as_str())
    );
    let summary = s.engine.wait();
    assert!(!s.engine.is_running());
    s.events.rest();
    let direct = direct_of(&stepped, SessionKind::Focus);

    // The summary.
    assert_eq!(summary.ended_by, EndedBy::SourceEnded);
    assert_eq!(summary.actual_s, 160.0);
    assert_eq!(summary.seconds.own, own(60, 44, 56, 0, 5));
    assert_eq!(summary.seconds.app, count(&direct).app);
    assert_eq!(summary.seconds.gap_without_lines, 0);
    assert_eq!(summary.scores, scores(&direct));
    println!(
        "stepped() through packets, Focus: app-style seconds {:?}; scores {:?}",
        summary.seconds.app, summary.scores
    );
    // Pinned after measuring (2026-12-19), with the direct lines above as the other route.
    // These are not the values of the rows as `stepped()` makes them (focused 143, calm 8;
    // scores 72 and 95: tests/summary.rs): a packet holds whole counts of about 0.006 µV,
    // and the ear-only derivation of this signal has almost no power in the four bands, so
    // its shares are set by that rounding. The focus ratio of the windows in which the
    // 20 Hz part is at its smallest moves from 0.394 to 0.537, across the level of 0.4.
    assert_eq!(
        summary.seconds.app,
        StateSeconds {
            focused: 151,
            no_reading: 9,
            no_index: 9,
            ..StateSeconds::default()
        }
    );
    assert_eq!(
        summary.scores,
        Scores {
            calm: Some(70),
            focus: Some(100),
            counted_s: 151,
            not_clean_s: 0
        }
    );
    assert_eq!(summary.longest_s.own.focused, 44);
    assert_eq!(summary.baseline_end_s, Some(60));
    assert_eq!(summary.baseline.closed_at_s, Some(60));
    assert_eq!(summary.parts, 1);
    assert_eq!(summary.save_error, None);
    assert_eq!(summary.measure, Measure::App);
    assert!(summary.saved);
    assert_eq!(summary.id, s.started.id);
    assert_eq!(summary.tasks.len(), 1);
    assert_eq!(summary.tasks[0].label.as_deref(), Some("write"));
    assert_eq!(summary.tasks[0].seconds, 160.0);

    // The folder of the design.
    let folder = s.folder();
    assert_eq!(names(&sessions), [s.started.id.clone()]);
    assert_eq!(names(&folder), ["metrics.jsonl", "part-01", "session.json"]);
    let mut files: Vec<String> = RECORDING_FILES.iter().map(|f| f.to_string()).collect();
    files.sort();
    assert_eq!(names(&folder.join("part-01")), files);

    // The lines.
    let lines = s.lines();
    assert_eq!(lines.len(), 160);
    for (n, line) in lines.iter().enumerate() {
        assert_eq!(line["second"], n as u64 + 1);
        assert_eq!(*line, direct[n], "second {}", n + 1);
    }
    assert_stepped_states(&lines);
    for line in &lines {
        let n = line["second"].as_u64().unwrap();
        for key in ["band_power", "focus", "calm", "areas"] {
            assert_eq!(!line[key].is_null(), n >= 6, "{key} at second {n}");
        }
        if n >= 6 {
            let areas = line["areas"].as_array().unwrap();
            assert_eq!(areas.len(), 5);
            for row in areas {
                let row = row.as_array().unwrap();
                assert_eq!(row.len(), 4);
                assert!(row.iter().all(Value::is_number));
            }
        }
        assert_eq!(!line["baseline"].is_null(), n == 60, "baseline at {n}");
        assert_eq!(
            !line["links"].is_null(),
            n >= 40 && n % 5 == 0,
            "links at {n}"
        );
        assert_eq!(!line["app"].is_null(), n >= 10, "app at {n}");
    }
    let median = lines[59]["baseline"]["focus"]["median"].as_f64().unwrap();
    assert!((median - -3.390600).abs() <= 1e-4, "focus median {median}");
    assert_eq!(lines.iter().filter(|l| !l["links"].is_null()).count(), 25);

    // The recording.
    let part = read_recording(&folder.join("part-01")).unwrap();
    assert_eq!(part.data.len(), 40000);
    assert!(part.lost_runs.is_empty());
    assert!(part.meta.finished);
    assert_eq!(
        s.marker_labels(1),
        ["session start", "task: write", "baseline end"]
    );

    // The session file.
    let json = s.session_json();
    assert_eq!(json["finished"], true);
    assert_eq!(json["kind"], "focus");
    assert_eq!(json["model"], open_eno::analysis::areas::MODEL);
    assert_eq!(json["model"], "fsaverage-eloreta-5areas-1");
    assert_eq!(json["source"], "replay");
    assert_eq!(json["measure"], "app");
    assert_eq!(json["analysis"]["numbers"]["enter_sd"], 3.5);
    assert_eq!(json["analysis"]["numbers"]["min_baseline_values"], 45);
    assert_eq!(json["analysis"]["baseline_seconds"], 60);
    assert_eq!(json["ended_by"], "source_ended");
    assert_eq!(json["actual_s"], 160.0);
    assert_eq!(json["baseline_end_s"], 60);
    let file = s.session_file();
    assert_eq!(file.parts.len(), 1);
    let p = &file.parts[0];
    assert_eq!(p.dir, "part-01");
    assert!(p.new_baseline);
    assert_eq!(p.baseline_end_s, Some(60));
    assert_eq!((p.samples, p.lost), (Some(40000), Some(0)));
    assert_eq!(p.unused_rows_at_end, 0);
    assert_eq!((p.first_session_sample, p.gap_before_s), (0, 0.0));
    assert_eq!(file.tasks.len(), 1);
    let task = &file.tasks[0];
    assert_eq!(task.label.as_deref(), Some("write"));
    let marker = s
        .markers(1)
        .into_iter()
        .find(|m| m.label == "task: write")
        .unwrap();
    assert_eq!(task.start.sample, marker.sample);
    assert_eq!(task.start.part, 1);
    // The session and its first task begin with the link's first sample.
    assert_eq!((task.start.sample, task.start_s), (0, 0.0));
    assert_eq!(s.markers(1)[0].label, "session start");
    assert_eq!(s.markers(1)[0].sample, 0);
    assert_eq!(task.end_s, Some(160.0));
    assert_eq!(file.seconds, Some(summary.seconds));
    assert_eq!(file.scores, Some(summary.scores));
    let mut found = Vec::new();
    strings(&json, &mut found);
    let recording_path = stepped.to_str().unwrap();
    let temp = dir.to_str().unwrap();
    for text in &found {
        assert!(
            !text.contains(recording_path) && !text.contains(temp),
            "{text}"
        );
        assert!(!text.contains('/'), "a path in session.json: {text}");
    }

    // The events.
    assert_eq!(s.events.metrics(), lines);
    assert_eq!(s.events.count("contact"), 160);
    let traces = s.events.traces();
    assert_eq!(traces.len(), 320);
    for (n, trace) in traces.iter().enumerate() {
        assert_eq!(trace.first_sample, 125 * n as u64);
        assert_eq!(trace.samples_per_point, 5);
        assert_eq!(trace.points.len(), 25);
        for point in &trace.points {
            assert!(point.iter().all(|v| v.is_finite() && v.abs() < 100.0));
        }
    }
    let sessions_seen = s.events.sessions();
    for event in &sessions_seen {
        assert!(event.saved);
        assert_eq!(event.save_error, None);
        match event.phase {
            Phase::Ended => {}
            Phase::Baseline => assert!(event.second <= 60, "baseline at {}", event.second),
            Phase::Running => assert!(event.second >= 61, "running at {}", event.second),
            other => panic!("phase {other:?} at second {}", event.second),
        }
    }
    for second in 1..=160 {
        assert!(
            sessions_seen.iter().any(|e| e.second == second),
            "no session event for second {second}"
        );
    }
    let last = sessions_seen.last().unwrap();
    assert_eq!(last.phase, Phase::Ended);
    assert_eq!(last.ended_by, Some(EndedBy::SourceEnded));
    assert_eq!(last.seconds, summary.seconds);
    assert_eq!(last.task.as_deref(), Some("write"));
    assert_eq!(
        s.events.link_states().last(),
        Some(&("ended".to_string(), 1))
    );
    assert_eq!(s.events.link_states()[0], ("connected".to_string(), 1));

    // Measured, for the report.
    let size = std::fs::metadata(folder.join("metrics.jsonl"))
        .unwrap()
        .len();
    println!(
        "metrics.jsonl: {size} bytes for 160 s; {:.2} MB an hour at that rate",
        size as f64 * 3600.0 / 160.0 / 1e6
    );
}

#[test]
fn the_user_ends_the_session() {
    let dir = TempDir::new("engine-user-end");
    let mut s = run(
        link(vec![stepped_dir(&dir)], 0.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
    );
    s.events.wait_for_second(70);
    let summary = s.engine.end().unwrap();
    s.events.rest();
    assert_eq!(summary.ended_by, EndedBy::User);
    let part = read_recording(&s.folder().join("part-01")).unwrap();
    assert!(part.meta.finished);
    assert_eq!(part.markers.last().unwrap().label, "session end");
    assert!(s.folder().join("part-01/recording.bdf").exists());
    let lines = s.lines();
    assert_eq!(lines.len() as u64, part.meta.samples / 250);
    assert!(lines.len() >= 70);
    assert_eq!(summary.actual_s, part.meta.samples as f64 / 250.0);
    assert_eq!(s.events.metrics(), lines);
    assert_eq!(s.engine.end().unwrap(), summary);
    assert_eq!(s.engine.wait(), summary);
    assert!(!s.engine.is_running());
    assert_eq!(
        s.engine.switch_task(Some("x".into())).unwrap_err(),
        "No session is running."
    );
    assert_eq!(
        s.engine.add_marker("x".into()).unwrap_err(),
        "No session is running."
    );
    let file = s.session_file();
    assert!(file.finished);
    assert_eq!(file.ended_by, Some(EndedBy::User));
    assert_eq!(file.actual_s, Some(summary.actual_s));
    assert_eq!(file.parts[0].samples, Some(part.meta.samples));
    assert_eq!(s.events.sessions().last().unwrap().phase, Phase::Ended);
}

#[test]
fn a_planned_length_ends_the_session() {
    let dir = TempDir::new("engine-planned");
    let mut start = args(SessionKind::Focus);
    start.planned_s = Some(70);
    let mut s = run(
        link(vec![stepped_dir(&dir)], 0.0),
        start,
        &dir.join("sessions"),
    );
    let summary = s.engine.wait();
    s.events.rest();
    assert_eq!(summary.ended_by, EndedBy::PlannedLength);
    let lines = s.lines();
    assert!(lines.len() >= 70, "{} lines", lines.len());
    assert!(lines.len() < 160, "{} lines", lines.len());
    let json = s.session_json();
    assert_eq!(json["planned_s"], 70);
    assert!(json["actual_s"].as_f64().unwrap() >= 70.0);
    assert_eq!(json["ended_by"], "planned_length");
    assert_eq!(s.marker_labels(1).last().unwrap(), "session end");
    let part = read_recording(&s.folder().join("part-01")).unwrap();
    assert_eq!(lines.len() as u64, part.meta.samples / 250);
}

#[test]
fn tasks_and_markers_are_placed_on_samples() {
    let dir = TempDir::new("engine-tasks");
    let mut s = run(
        link(vec![stepped_dir(&dir)], 0.0),
        args_with_task(SessionKind::Focus, "write"),
        &dir.join("sessions"),
    );
    s.events.wait_for_second(70);
    let read = s.engine.switch_task(Some(" read ".into())).unwrap();
    assert_eq!(read.label.as_deref(), Some("read"));
    let again = s.engine.switch_task(Some("read".into())).unwrap();
    assert_eq!(again, read);
    let door = s.engine.add_marker("door".into()).unwrap();
    let summary = s.engine.end().unwrap();

    let file = s.session_file();
    assert_eq!(file.tasks.len(), 2);
    let (first, second) = (&file.tasks[0], &file.tasks[1]);
    assert_eq!(first.label.as_deref(), Some("write"));
    assert_eq!(second.label.as_deref(), Some("read"));
    assert_eq!(first.end, Some(second.start));
    assert_eq!(first.end_s, Some(second.start_s));
    assert_eq!(second.start, read.start);
    let markers = s.markers(1);
    let at: Vec<u64> = markers
        .iter()
        .filter(|m| m.label == "task: read")
        .map(|m| m.sample)
        .collect();
    assert_eq!(at, [second.start.sample]);
    assert!(second.start.sample >= 17500, "{}", second.start.sample);
    assert_eq!(second.start_s, second.start.sample as f64 / 250.0);
    let door_marker = markers.iter().find(|m| m.label == "marker: door").unwrap();
    assert_eq!(door_marker.sample, door.sample);
    assert_eq!(door.part, 1);
    assert_eq!(door.session_s, door.sample as f64 / 250.0);
    assert!(door.sample >= second.start.sample);
    let lengths: f64 = file
        .tasks
        .iter()
        .map(|t| t.end_s.unwrap() - t.start_s)
        .sum();
    assert!((lengths - summary.actual_s).abs() < 1e-9, "{lengths}");
    assert_eq!(summary.tasks.len(), 2);
    assert_eq!(
        s.marker_labels(1)
            .iter()
            .filter(|l| l.as_str() != "baseline end")
            .collect::<Vec<_>>(),
        [
            "session start",
            "task: write",
            "task: read",
            "marker: door",
            "session end"
        ]
    );
}

#[test]
fn labels_and_markers_are_checked() {
    let dir = TempDir::new("engine-labels");
    let s = run(
        link(vec![stepped_dir(&dir)], 0.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
    );
    for bad in ["  ".to_string(), "x".repeat(61), "a\nb".to_string()] {
        let why = s.engine.add_marker(bad.clone()).unwrap_err();
        assert!(why.ends_with('.'), "{why}");
        let why = s
            .engine
            .switch_task(Some(format!("{bad}y\u{7}")))
            .unwrap_err();
        assert!(why.ends_with('.'), "{why}");
    }
    assert!(s.engine.switch_task(Some("x".repeat(500))).is_err());
    assert!(s.engine.add_marker("x".repeat(60)).is_ok());
    let quoted = s.engine.switch_task(Some("a, \"b\"".into())).unwrap();
    assert_eq!(quoted.label.as_deref(), Some("a, \"b\""));
    let none = s.engine.switch_task(None).unwrap();
    assert_eq!(none.label, None);
    // An empty label is no label, which is the current one: nothing changes.
    assert_eq!(s.engine.switch_task(Some("   ".into())).unwrap(), none);
    s.engine.end().unwrap();
    let sixty = format!("marker: {}", "x".repeat(60));
    assert_eq!(
        s.marker_labels(1)
            .iter()
            .filter(|l| l.as_str() != "baseline end")
            .collect::<Vec<_>>(),
        [
            "session start",
            "task: (none)",
            sixty.as_str(),
            "task: a, \"b\"",
            "task: (none)",
            "session end"
        ]
    );
    let file = s.session_file();
    let labels: Vec<Option<&str>> = file.tasks.iter().map(|t| t.label.as_deref()).collect();
    assert_eq!(labels, [None, Some("a, \"b\""), None]);
}

/// What a session that saves nothing must look like, against the saved session's values.
fn assert_nothing_saved(mut s: Session, stepped: &Path) {
    assert!(!s.started.saved);
    assert_eq!(s.started.folder_name, None);
    let summary = s.engine.wait();
    s.events.rest();
    assert!(names(&s.sessions).is_empty(), "{:?}", names(&s.sessions));
    assert!(!summary.saved);
    assert_eq!(summary.folder_name, None);
    assert_eq!(summary.save_error, None);
    assert!(s.events.sessions().iter().all(|e| !e.saved));
    let lines = s.events.metrics();
    assert_eq!(lines.len(), 160);
    assert_stepped_states(&lines);
    let direct = direct_of(stepped, SessionKind::Focus);
    assert_eq!(lines, direct);
    assert_eq!(summary.seconds.own, own(60, 44, 56, 0, 5));
    assert_eq!(summary.seconds, count(&direct));
    assert_eq!(summary.scores, scores(&direct));
    assert_eq!(summary.actual_s, 160.0);
    assert_eq!(summary.ended_by, EndedBy::SourceEnded);
    assert_eq!(summary.baseline_end_s, Some(60));
    assert_eq!(s.events.count("trace"), 320);
}

#[test]
fn saving_off_writes_nothing() {
    let dir = TempDir::new("engine-unsaved");
    let stepped = stepped_dir(&dir);
    let sessions = dir.join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let mut start = args_with_task(SessionKind::Focus, "write");
    start.save = false;
    let s = run(link(vec![stepped.clone()], 0.0), start, &sessions);
    // Tasks and markers still get their places, from the stream's own count.
    let placed = s.engine.add_marker("door".into()).unwrap();
    assert_eq!(placed.part, 1);
    assert_nothing_saved(s, &stepped);
}

#[test]
fn a_replay_opened_for_viewing_saves_nothing_even_when_asked() {
    let dir = TempDir::new("engine-viewing");
    let stepped = stepped_dir(&dir);
    let sessions = dir.join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let source = Source::replay(ReplaySpec {
        parts: vec![stepped.clone()],
        speed: 50.0,
        gap_s: 0.0,
        as_link: false,
    })
    .unwrap();
    let s = run(
        source,
        args_with_task(SessionKind::Focus, "write"),
        &sessions,
    );
    assert_nothing_saved(s, &stepped);
}

#[test]
fn the_worn_recording_has_no_reading_and_says_so() {
    let dir = TempDir::new("engine-worn");
    let worn = dir.join("worn");
    recording(&worn, &fixture("worn_cues_40s.bin"));
    let mut s = run(
        link(vec![worn.clone()], 0.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
    );
    let summary = s.engine.wait();
    s.events.rest();
    let lines = s.lines();
    assert_eq!(lines.len(), 39);
    assert_eq!(lines, direct_of(&worn, SessionKind::Focus));
    for line in &lines {
        let n = line["second"].as_u64().unwrap();
        for key in ["focus", "band_power", "areas", "state", "baseline", "links"] {
            assert!(line[key].is_null(), "{key} at second {n}");
        }
        assert_eq!(line["usable_fraction"], 0.0, "second {n}");
        if n >= 2 {
            assert_eq!(line["contact"][0], "off", "A2 at second {n}");
        }
        assert_eq!(!line["app"].is_null(), n >= 10, "app at second {n}");
        assert_eq!(line["app_clean"], false, "second {n}");
        assert_eq!(line["app_state"], "no_reading", "second {n}");
    }
    assert_eq!(
        summary.seconds.own,
        StateSeconds {
            baseline: 39,
            no_index: 39,
            ..StateSeconds::default()
        }
    );
    assert_eq!(
        summary.seconds.app,
        StateSeconds {
            no_reading: 39,
            no_index: 9,
            ..StateSeconds::default()
        }
    );
    assert_eq!(
        summary.scores,
        Scores {
            calm: Some(73),
            focus: Some(57),
            counted_s: 30,
            not_clean_s: 30
        }
    );
    assert_eq!(summary.baseline_end_s, None);
    assert_eq!(
        summary.baseline,
        BaselineProgress {
            setting_s: 60,
            readings_s: 0,
            needed: 45,
            closed_at_s: None
        }
    );
    assert_eq!(summary.actual_s, 39.984);
    assert_eq!(
        read_recording(&s.folder().join(part_dir(1)))
            .unwrap()
            .data
            .len(),
        9996
    );
    // The contact events carry the lines' classes: A2 off from second 2.
    for event in &s.events.seen {
        if let Event::Contact(contact) = event {
            if contact.second >= 2 {
                let classes = serde_json::to_value(contact.contact).unwrap();
                assert_eq!(classes[0], "off", "second {}", contact.second);
            }
        }
    }
    assert_eq!(s.events.count("contact"), 39);
    assert!(s
        .events
        .sessions()
        .iter()
        .all(|e| e.phase == Phase::Baseline || e.phase == Phase::Ended));
}

#[test]
fn a_baseline_held_open_by_a_dead_sensor_is_reported() {
    let dir = TempDir::new("engine-dead-sensor");
    let mut rows = signals::stepped();
    for row in rows.iter_mut().take(25000) {
        row[3] = 0.0;
    }
    let dead = dir.join("dead");
    recording(&dead, &packets(&rows, 0));
    let mut s = run(
        link(vec![dead.clone()], 0.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
    );
    let summary = s.engine.wait();
    s.events.rest();
    let lines = s.lines();
    assert_eq!(lines.len(), 160);
    assert_eq!(lines, direct_of(&dead, SessionKind::Focus));

    let closing: Vec<u64> = lines
        .iter()
        .filter(|l| !l["baseline"].is_null())
        .map(|l| l["second"].as_u64().unwrap())
        .collect();
    assert!(closing.len() <= 1, "{closing:?}");
    assert!(closing.iter().all(|second| *second >= 149), "{closing:?}");
    let first_index = lines
        .iter()
        .find(|l| !l["focus"].is_null())
        .map(|l| l["second"].as_u64().unwrap());
    // Measured, for the report.
    println!(
        "dead C3 for seconds 1 to 100: first second with an index {first_index:?}; the baseline closed at {closing:?}"
    );
    assert!(first_index.unwrap() >= 105);
    // Pinned after measuring (2026-12-19), with the library's analyzer run directly on the
    // same rows as the other route (the lines above equal its lines): the filter's restart
    // after the dead stretch costs no further second. The first index is at second 105 and
    // the baseline closes at second 149, when it has its 45 values.
    assert_eq!(first_index, Some(105));
    assert_eq!(closing, [149]);
    for line in &lines {
        let n = line["second"].as_u64().unwrap();
        if (10..=100).contains(&n) {
            assert_eq!(line["app_clean"], false, "second {n}");
        }
    }

    // What the session events said, second by second.
    let closed = closing.first().copied();
    let waiting_until = closed.unwrap_or(160);
    for event in s.events.sessions() {
        let readings = lines
            .iter()
            .filter(|l| {
                l["second"].as_u64().unwrap() <= event.second
                    && l["in_baseline"] == true
                    && !l["focus"].is_null()
            })
            .count() as u64;
        assert_eq!(
            event.baseline.readings_s, readings,
            "second {}",
            event.second
        );
        assert_eq!(event.baseline.setting_s, 60);
        assert_eq!(event.baseline.needed, 45);
        if event.phase == Phase::Ended {
            continue;
        }
        if event.second <= 60 {
            assert_eq!(event.phase, Phase::Baseline, "second {}", event.second);
        } else if event.second <= waiting_until {
            assert_eq!(
                event.phase,
                Phase::BaselineWaiting,
                "second {}",
                event.second
            );
        } else {
            assert_eq!(event.phase, Phase::Running, "second {}", event.second);
        }
        let expected_closed = closed.filter(|at| event.second >= *at);
        assert_eq!(event.baseline.closed_at_s, expected_closed);
    }
    assert_eq!(summary.baseline.closed_at_s, closed);
    assert_eq!(summary.baseline_end_s, closed);
    let json = s.session_json();
    assert_eq!(json["baseline_end_s"], serde_json::json!(closed));
    assert_eq!(
        json["parts"][0]["baseline_end_s"],
        serde_json::json!(closed)
    );
    assert_eq!(
        s.marker_labels(1).contains(&"baseline end".to_string()),
        closed.is_some()
    );
}

/// `stepped()` as packets with packets 30000 up to 37500 left out.
fn stepped_with_a_gap() -> Vec<u8> {
    let bytes = packets(&signals::stepped(), 0);
    let mut cut = bytes[..30000 * 20].to_vec();
    cut.extend_from_slice(&bytes[37500 * 20..]);
    cut
}

#[test]
fn samples_lost_inside_a_recording_are_no_reading() {
    let dir = TempDir::new("engine-gap-inside");
    let gapped = dir.join("gapped");
    recording(&gapped, &stepped_with_a_gap());
    let mut s = run(
        link(vec![gapped.clone()], 0.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
    );
    let summary = s.engine.wait();
    s.events.rest();
    let lines = s.lines();
    assert_eq!(lines.len(), 160);
    assert_own_state(&lines, 70, 113, "focused");
    assert_own_state(&lines, 121, 124, "neither");
    assert_own_state(&lines, 125, 155, "no_reading");
    assert_own_state(&lines, 156, 160, "neither");
    let part = read_recording(&s.folder().join("part-01")).unwrap();
    assert_eq!(part.meta.lost, 7500);
    assert_eq!(part.meta.samples, 40000);
    assert_eq!(summary.seconds.own, own(60, 44, 25, 31, 36));
    for line in &lines {
        let n = line["second"].as_u64().unwrap();
        assert_eq!(
            line["app"].is_null(),
            n <= 9 || (121..=159).contains(&n),
            "app at {n}"
        );
    }
    assert_eq!(summary.seconds.app.no_index, 48);

    // The same rows pushed directly with the same gap.
    let rows = read_recording(&gapped).unwrap().data;
    assert_eq!(rows.len(), 32500);
    let mut analyzer = Analyzer::new(Config::new(SessionKind::Focus));
    let mut direct = analyzer.push(0, &rows[..30000]).unwrap();
    direct.extend(analyzer.push(37500, &rows[30000..]).unwrap());
    let direct: Vec<Value> = direct
        .iter()
        .map(|l| serde_json::to_value(l).unwrap())
        .collect();
    assert_eq!(lines, direct);
    assert_eq!(summary.seconds.app, count(&direct).app);
    assert_eq!(summary.actual_s, 160.0);
    assert_eq!(s.session_file().parts[0].lost, Some(7500));
}

/// `worn_cues_40s.bin` with the cuts of the library tests' `damaged_capture`: packets 1000 to
/// 1002 and 30 bytes inside packet 5000; the first packet is at byte 7.
fn damaged_capture() -> Vec<u8> {
    let bytes = fixture("worn_cues_40s.bin");
    let at = |n: usize| 7 + 20 * n;
    let mut damaged = Vec::new();
    damaged.extend_from_slice(&bytes[..at(1000)]);
    damaged.extend_from_slice(&bytes[at(1003)..at(5000) + 4]);
    damaged.extend_from_slice(&bytes[at(5000) + 4 + 30..]);
    damaged
}

#[test]
fn a_real_damaged_stream_goes_through() {
    let dir = TempDir::new("engine-damaged");
    let damaged = dir.join("damaged");
    recording(&damaged, &damaged_capture());
    let mut s = run(
        link(vec![damaged], 0.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
    );
    let summary = s.engine.wait();
    s.events.rest();
    assert_eq!(summary.ended_by, EndedBy::SourceEnded);
    let part = read_recording(&s.folder().join("part-01")).unwrap();
    assert!(part.meta.lost > 0);
    let lines = s.lines();
    assert_eq!(lines.len() as u64, part.meta.samples / 250);
    for (n, line) in lines.iter().enumerate() {
        assert_eq!(line["second"], n as u64 + 1);
        assert!(line["focus"].is_null());
    }
    assert_eq!(summary.actual_s, part.meta.samples as f64 / 250.0);
    assert_eq!(summary.save_error, None);
}

#[test]
fn a_sessions_folder_that_cannot_be_made_is_said_at_the_start() {
    let dir = TempDir::new("engine-no-folder");
    let stepped = stepped_dir(&dir);
    let in_the_way = dir.join("my-sessions");
    std::fs::write(&in_the_way, b"a file, not a folder").unwrap();
    let refused = try_run_with(
        link(vec![stepped.clone()], 0.0),
        args(SessionKind::Focus),
        &Settings::default(),
        &in_the_way,
    );
    let why = refused.err().unwrap();
    assert!(why.contains("my-sessions"), "{why}");
    assert!(!why.contains(dir.to_str().unwrap()), "{why}");
    assert!(why.ends_with('.'), "{why}");
    assert_eq!(std::fs::read(&in_the_way).unwrap(), b"a file, not a folder");

    let mut start = args(SessionKind::Focus);
    start.save = false;
    let s = try_run_with(
        link(vec![stepped], 0.0),
        start,
        &Settings::default(),
        &in_the_way,
    )
    .unwrap();
    assert!(!s.started.saved);
    let summary = s.engine.end().unwrap();
    assert_eq!(summary.ended_by, EndedBy::User);
    assert_eq!(std::fs::read(&in_the_way).unwrap(), b"a file, not a folder");
}

#[test]
fn a_folder_removed_during_the_session_is_said_and_the_session_goes_on() {
    // Before the baseline closes and after it: the session file is next written at the
    // end, and lines added to a removed file do not fail.
    for removed_at in [20u64, 70] {
        let dir = TempDir::new("engine-folder-removed");
        let mut s = run(
            link(vec![stepped_dir(&dir)], 0.0),
            args(SessionKind::Focus),
            &dir.join("sessions"),
        );
        s.events.wait_for_second(removed_at);
        std::fs::remove_dir_all(s.folder()).unwrap();
        let summary = s.engine.wait();
        s.events.rest();
        assert_eq!(s.events.count("metrics"), 160);
        assert_stepped_states(&s.events.metrics());
        assert_eq!(summary.ended_by, EndedBy::SourceEnded);
        let why = summary.save_error.clone().expect("a save error");
        assert!(why.ends_with('.'), "{why}");
        assert!(!why.contains(dir.to_str().unwrap()), "{why}");
        // Said within a few seconds of the removal, not at the end. (At speed 50 the
        // removal itself takes some seconds of the session.)
        let first_said = s
            .events
            .sessions()
            .iter()
            .find(|e| e.save_error.is_some())
            .map(|e| e.second)
            .unwrap();
        assert!(
            (removed_at..=removed_at + 10).contains(&first_said),
            "removed at {removed_at}, said at {first_said}"
        );
        let last = s.events.sessions().last().cloned().unwrap().clone();
        assert_eq!(last.phase, Phase::Ended);
        assert_eq!(last.save_error, summary.save_error);
        assert_eq!(summary.seconds.own, own(60, 44, 56, 0, 5));
        // A metrics file read back from a folder that is gone is an error, not a panic.
        assert!(read_metrics(&s.folder()).is_err());
    }
}

#[test]
fn a_session_is_ended_at_the_most_lines_and_the_log_lists_it() {
    let dir = TempDir::new("engine-most-lines");
    let limits = Limits {
        lines: 50,
        ..Limits::default()
    };
    let mut s = run_within(
        link(vec![stepped_dir(&dir)], 0.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
        limits,
    );
    let summary = s.engine.wait();
    s.events.rest();
    assert_eq!(summary.ended_by, EndedBy::Limit);
    assert_eq!(
        summary.note.as_deref(),
        Some("The session was ended: it had the most seconds of signal a session can hold (50).")
    );
    assert_eq!(s.lines().len(), 50);
    let file = s.session_file();
    assert!(file.finished);
    assert_eq!(file.ended_by, Some(EndedBy::Limit));
    assert!(s.marker_labels(1).contains(&"session end".to_string()));
    let found = scan(&dir.join("sessions")).unwrap();
    assert!(found.skipped.is_empty(), "{:?}", found.skipped);
    assert_eq!(found.sessions[0].ended_by, Some(EndedBy::Limit));
    // What the engine keeps to without being told is what the Log reads.
    assert_eq!(
        Limits::default(),
        Limits {
            lines: MAX_LINES,
            // An hour less than the Log reads: the recording runs on a little after the
            // line at which the engine ends the session.
            session_s: MAX_SESSION_S - 3600.0,
            tasks: MAX_TASKS,
            parts: MAX_PARTS,
            markers: MAX_MARKERS,
        }
    );
    assert_eq!(
        (MAX_LINES, MAX_TASKS, MAX_PARTS, MAX_MARKERS),
        (86_400, 1000, 1000, 100_000)
    );
}

#[test]
fn a_session_is_ended_at_the_longest_timeline() {
    let dir = TempDir::new("engine-longest");
    let limits = Limits {
        session_s: 40.0,
        ..Limits::default()
    };
    let mut s = run_within(
        link(vec![stepped_dir(&dir)], 0.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
        limits,
    );
    let summary = s.engine.wait();
    s.events.rest();
    assert_eq!(summary.ended_by, EndedBy::Limit);
    // Ended at the line of second 40; the recording holds what the link had given by then.
    assert_eq!(s.lines().len(), 40);
    assert!(
        (40.0..46.0).contains(&summary.actual_s),
        "{}",
        summary.actual_s
    );
    assert!(summary.note.unwrap().contains("longest"));
    let found = scan(&dir.join("sessions")).unwrap();
    assert!(found.skipped.is_empty(), "{:?}", found.skipped);
}

#[test]
fn the_task_and_the_marker_past_the_most_are_refused_with_a_sentence() {
    let dir = TempDir::new("engine-most-tasks");
    let limits = Limits {
        tasks: 3,
        markers: 7,
        ..Limits::default()
    };
    let mut s = run_within(
        link(vec![stepped_dir(&dir)], 0.0),
        args_with_task(SessionKind::Focus, "one"),
        &dir.join("sessions"),
        limits,
    );
    s.events.wait_for_second(5);
    s.engine.switch_task(Some("two".into())).unwrap();
    s.engine.switch_task(Some("three".into())).unwrap();
    assert_eq!(
        s.engine.switch_task(Some("four".into())).unwrap_err(),
        "A session can hold at most 3 tasks."
    );
    // Markers so far: session start and three task markers. Two more fit: the seventh
    // place is kept for `session end`.
    s.engine.add_marker("a".into()).unwrap();
    s.engine.add_marker("b".into()).unwrap();
    assert_eq!(
        s.engine.add_marker("c".into()).unwrap_err(),
        "A session can hold at most 7 markers."
    );
    let summary = s.engine.end().unwrap();
    s.events.rest();
    // Every marker counts, the engine's own too: the file holds exactly the most, and
    // `session end` is among them.
    let labels = s.marker_labels(1);
    assert_eq!(labels.len(), 7, "{labels:?}");
    assert_eq!(labels.last().map(String::as_str), Some("session end"));
    let whole = open_eno_app::log::read(&dir.join("sessions"), &summary.id).unwrap();
    assert_eq!(whole.markers.len(), 7);
    assert_eq!(whole.cut, None);
    assert_eq!(s.session_file().tasks.len(), 3);
    assert!(summary.save_error.is_none());
    let found = scan(&dir.join("sessions")).unwrap();
    assert!(found.skipped.is_empty(), "{:?}", found.skipped);
}

/// Copy the folder `from` to `to`, files and folders.
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn a_folder_that_cannot_be_looked_at_for_a_while_goes_on_being_saved() {
    let dir = TempDir::new("engine-folder-unreadable");
    let mut s = run(
        link(vec![stepped_dir(&dir)], 0.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
    );
    s.events.wait_for_second(20);
    // Nothing in the folder can be looked at: that is no answer, not the answer "gone".
    set_mode(&s.folder(), 0o000);
    assert!(std::fs::metadata(s.folder().join("metrics.jsonl")).is_err());
    s.events.wait_for_second(45);
    set_mode(&s.folder(), 0o755);
    let summary = s.engine.wait();
    s.events.rest();
    assert_eq!(summary.save_error, None);
    assert!(s.events.sessions().iter().all(|e| e.save_error.is_none()));
    assert_eq!(s.lines().len(), 160);
    assert_stepped_states(&s.lines());
    let found = scan(&dir.join("sessions")).unwrap();
    assert!(found.skipped.is_empty(), "{:?}", found.skipped);
    assert_eq!(found.sessions[0].save_error, None);
}

#[test]
fn a_folder_replaced_by_another_of_the_same_name_is_said() {
    let dir = TempDir::new("engine-folder-replaced");
    let mut s = run(
        link(vec![stepped_dir(&dir)], 0.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
    );
    s.events.wait_for_second(20);
    // Another session's folder takes the name: its own lines file, its own id.
    let other = dir.join("other");
    copy_tree(&s.folder(), &other);
    let mut file: Value =
        serde_json::from_str(&std::fs::read_to_string(other.join("session.json")).unwrap())
            .unwrap();
    file["id"] = "2001-01-01T00-00-00Z-focus".into();
    std::fs::write(other.join("session.json"), file.to_string()).unwrap();
    let lines_before = std::fs::read(other.join("metrics.jsonl")).unwrap();
    std::fs::rename(s.folder(), dir.join("moved-away")).unwrap();
    std::fs::rename(&other, s.folder()).unwrap();
    let summary = s.engine.wait();
    s.events.rest();
    let why = summary.save_error.clone().expect("a save error");
    assert!(why.contains("no longer where it was made"), "{why}");
    let first_said = s
        .events
        .sessions()
        .iter()
        .find(|e| e.save_error.is_some())
        .map(|e| e.second)
        .unwrap();
    assert!((20..=30).contains(&first_said), "{first_said}");
    // No line was added to the other session's file.
    assert_eq!(
        std::fs::read(s.folder().join("metrics.jsonl")).unwrap(),
        lines_before
    );
}

#[test]
fn the_sessions_own_folder_back_under_another_identity_is_carried_on_in() {
    let dir = TempDir::new("engine-folder-remounted");
    let mut s = run(
        link(vec![stepped_dir(&dir)], 0.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
    );
    s.events.wait_for_second(20);
    // As after a drive was mounted again: the same session (its session.json holds its
    // id) is at the same path, but its files are other files than the ones that are open.
    let copy = dir.join("copy");
    copy_tree(&s.folder(), &copy);
    std::fs::rename(s.folder(), dir.join("old")).unwrap();
    std::fs::rename(&copy, s.folder()).unwrap();
    let summary = s.engine.wait();
    s.events.rest();
    // The folder is not taken for gone. What cannot be carried over is the open part's
    // recording, whose files are the old ones: that is said when the part is closed.
    let why = summary
        .save_error
        .clone()
        .expect("the recording is not whole");
    assert!(why.contains("part-01"), "{why}");
    assert!(!why.contains("no longer where it was made"), "{why}");
    let said_from = s
        .events
        .sessions()
        .iter()
        .find(|e| e.save_error.is_some())
        .map(|e| e.second)
        .unwrap();
    assert_eq!(said_from, 160);
    // The lines go on in the file that is there now: whole lines, rising, to the end. (A
    // line or two written while the folders changed places went to the old file.)
    let seconds: Vec<u64> = s
        .lines()
        .iter()
        .map(|l| l["second"].as_u64().unwrap())
        .collect();
    assert!(seconds.windows(2).all(|w| w[0] < w[1]), "{seconds:?}");
    assert_eq!(seconds.last(), Some(&160));
    assert!(seconds.len() >= 155, "{}", seconds.len());
    assert!(s.session_file().finished);
}

#[test]
fn the_sentence_without_a_link_follows_the_source() {
    use open_eno_app::engine::{no_link_sentence, NOT_CONNECTED, NOT_PLAYING};
    assert_eq!(no_link_sentence("headset"), NOT_CONNECTED);
    assert_eq!(
        NOT_CONNECTED,
        "The headset is not connected. Try again when the signal is back."
    );
    assert_eq!(no_link_sentence("replay"), NOT_PLAYING);
}

/// While a running session's folder is away, another folder takes its name: a copy of the
/// session (so it holds the session's id) changed by `change`, which gets the folder and a
/// file outside it holding `OUTSIDE`. Returns the save error and the folder outside.
const OUTSIDE: &str = "someone else's file\n";

fn swapped_in(tag: &str, change: impl FnOnce(&Path, &Path)) -> (String, TempDir) {
    let dir = TempDir::new(tag);
    let mut s = run(
        link(vec![stepped_dir(&dir)], 0.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
    );
    s.events.wait_for_second(20);
    let outside = dir.join("outside");
    std::fs::create_dir(&outside).unwrap();
    std::fs::write(outside.join("file"), OUTSIDE).unwrap();
    let copy = dir.join("copy");
    copy_tree(&s.folder(), &copy);
    change(&copy, &outside);
    std::fs::rename(s.folder(), dir.join("old")).unwrap();
    std::fs::rename(&copy, s.folder()).unwrap();
    let summary = s.engine.wait();
    s.events.rest();
    let why = summary.save_error.clone().expect("a save error");
    let first_said = s
        .events
        .sessions()
        .iter()
        .find(|e| e.save_error.is_some())
        .map(|e| e.second)
        .unwrap();
    assert!((20..=30).contains(&first_said), "{first_said}");
    assert_eq!(
        std::fs::read_to_string(outside.join("file")).unwrap(),
        OUTSIDE
    );
    (why, dir)
}

#[test]
fn a_lines_file_that_is_a_link_is_not_carried_on_in() {
    let (why, _dir) = swapped_in("engine-lines-link", |copy, outside| {
        std::fs::remove_file(copy.join("metrics.jsonl")).unwrap();
        std::os::unix::fs::symlink(outside.join("file"), copy.join("metrics.jsonl")).unwrap();
    });
    assert!(why.contains("no longer where it was made"), "{why}");
}

#[test]
fn a_lines_file_with_a_second_name_is_not_carried_on_in() {
    let (why, dir) = swapped_in("engine-lines-hard-link", |copy, outside| {
        std::fs::hard_link(copy.join("metrics.jsonl"), outside.join("second-name")).unwrap();
    });
    assert!(why.contains("no longer where it was made"), "{why}");
    // Nothing was added through the other name: it holds the 20 or so lines of the copy.
    let lines = std::fs::read_to_string(dir.join("outside/second-name")).unwrap();
    assert!(lines.lines().count() <= 30, "{}", lines.lines().count());
}

#[test]
fn a_session_folder_that_is_a_link_is_not_carried_on_in() {
    let dir = TempDir::new("engine-folder-link");
    let mut s = run(
        link(vec![stepped_dir(&dir)], 0.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
    );
    s.events.wait_for_second(20);
    // The session's name becomes a link to a folder elsewhere that holds a copy of the
    // session, its id included.
    let elsewhere = dir.join("elsewhere");
    copy_tree(&s.folder(), &elsewhere);
    let before = std::fs::read(elsewhere.join("metrics.jsonl")).unwrap();
    let session_before = std::fs::read(elsewhere.join("session.json")).unwrap();
    std::fs::rename(s.folder(), dir.join("old")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, s.folder()).unwrap();
    let summary = s.engine.wait();
    s.events.rest();
    let why = summary.save_error.expect("a save error");
    assert!(why.contains("no longer where it was made"), "{why}");
    // Nothing was written through the link: no line, no session file, no new file.
    assert_eq!(
        std::fs::read(elsewhere.join("metrics.jsonl")).unwrap(),
        before
    );
    assert_eq!(
        std::fs::read(elsewhere.join("session.json")).unwrap(),
        session_before
    );
    assert!(!elsewhere.join("session.json.tmp").exists());
}
