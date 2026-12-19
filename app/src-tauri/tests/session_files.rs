//! The session folder's file types, the helpers that write and read them, and the settings.

mod support;

use std::path::Path;

use open_eno::analysis::pipeline::{Analyzer, Config, Metrics};
use open_eno::analysis::state::SessionKind;
use open_eno::packet::{Decoder, Event};
use open_eno_app::session_files::{
    new_folder, part_dir, read_metrics, read_session_file, session_id, utc, write_session, EndedBy,
    Measure, MetricsLog, Part, SampleRef, Scores, Seconds, SessionFile, StateSeconds, TaskStretch,
    RECORDING_FILES,
};
use open_eno_app::settings::{self, Places, Settings};
use support::{packets, signals, TempDir};

#[test]
fn packets_decode_to_the_rows_they_were_made_from() {
    let rows = signals::steady(4);
    let mut decoder = Decoder::new();
    let mut events = decoder.push(&packets(&rows, 0));
    events.extend(decoder.finish());
    let mut got = Vec::new();
    for event in events {
        match event {
            Event::Sample(sample) => got.push(sample.microvolts),
            Event::Lost { at_index, count } => panic!("lost {count} at {at_index}"),
        }
    }
    assert_eq!(got.len(), 1000);
    assert_eq!(decoder.lost(), 0);
    for (n, (row, back)) in rows.iter().zip(&got).enumerate() {
        for channel in 0..4 {
            assert!(
                (row[channel] - back[channel]).abs() <= 0.003,
                "row {n} channel {channel}: {} became {}",
                row[channel],
                back[channel]
            );
        }
    }
}

#[test]
fn ids_and_dates_are_utc() {
    assert_eq!(
        session_id(1_797_534_141.0, SessionKind::Focus),
        "2026-12-17T19-02-21Z-focus"
    );
    assert!(session_id(1_797_534_141.0, SessionKind::RecordOnly).ends_with("-record-only"));
    assert!(session_id(1_797_534_141.0, SessionKind::Meditation).ends_with("Z-meditation"));
    assert_eq!(utc(1_797_534_141.9), "2026-12-17T19:02:21Z");
    assert_eq!(utc(951_782_400.0), "2000-02-29T00:00:00Z");
    assert_eq!(part_dir(1), "part-01");
    assert_eq!(part_dir(100), "part-100");
    assert_eq!(RECORDING_FILES, open_eno::record::FILES);
}

#[test]
fn a_second_session_in_the_same_second_gets_its_own_folder() {
    let dir = TempDir::new("folders");
    let id = session_id(1_797_534_141.0, SessionKind::Focus);
    let (first, first_path) = new_folder(&dir, &id).unwrap();
    let (second, second_path) = new_folder(&dir, &id).unwrap();
    assert_eq!(first, id);
    assert_eq!(second, format!("{id}-2"));
    assert_eq!(first_path, dir.join(&id));
    assert_eq!(second_path, dir.join(format!("{id}-2")));
    assert!(first_path.is_dir() && second_path.is_dir());
}

/// A session file with every field set, as one stands while a session runs.
fn example() -> SessionFile {
    let config = Config::new(SessionKind::Focus);
    SessionFile {
        format: "open-eno-session".into(),
        version: 1,
        id: "2026-12-17T19-02-21Z-focus".into(),
        kind: SessionKind::Focus,
        started_unix: 1_797_534_141.25,
        planned_s: Some(1500),
        actual_s: None,
        finished: false,
        ended_by: None,
        app_version: "0.0.1".into(),
        library_version: "0.0.1".into(),
        model: "fsaverage-eloreta-5areas-1".into(),
        measure: Measure::App,
        analysis: serde_json::to_value(&config).unwrap(),
        sound: serde_json::json!({ "preset": "x" }),
        source: "replay".into(),
        baseline_end_s: Some(60),
        seconds: None,
        scores: None,
        parts: vec![Part {
            dir: part_dir(1),
            began_unix: 1_797_534_141.25,
            first_session_sample: 0,
            gap_before_s: 0.0,
            new_baseline: true,
            baseline_end_s: Some(60),
            samples: None,
            lost: None,
            unused_rows_at_end: 0,
            recorded: true,
            jumps: Vec::new(),
        }],
        tasks: vec![TaskStretch {
            label: Some("write".into()),
            start: SampleRef { part: 1, sample: 0 },
            start_s: 0.0,
            end: None,
            end_s: None,
        }],
        save_error: None,
        note: None,
    }
}

#[test]
fn a_session_file_round_trips_and_is_replaced_whole() {
    let dir = TempDir::new("session-file");
    let mut session = example();
    write_session(&dir, &session).unwrap();
    assert_eq!(read_session_file(&dir).unwrap(), session);

    session.finished = true;
    session.actual_s = Some(160.0);
    session.ended_by = Some(EndedBy::SourceEnded);
    session.seconds = Some(Seconds {
        app: StateSeconds {
            focused: 3,
            ..StateSeconds::default()
        },
        own: StateSeconds {
            baseline: 60,
            ..StateSeconds::default()
        },
        gap_without_lines: 0,
    });
    session.scores = Some(Scores {
        calm: Some(73),
        focus: None,
        counted_s: 30,
        not_clean_s: 30,
    });
    session.tasks[0].end = Some(SampleRef {
        part: 1,
        sample: 40000,
    });
    session.tasks[0].end_s = Some(160.0);
    write_session(&dir, &session).unwrap();
    assert_eq!(read_session_file(&dir).unwrap(), session);
    assert!(!dir.join("session.json.tmp").exists());

    let text = std::fs::read_to_string(dir.join("session.json")).unwrap();
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    for key in [
        "kind",
        "planned_s",
        "actual_s",
        "sound",
        "app_version",
        "model",
        "measure",
        "analysis",
        "scores",
        "tasks",
        "parts",
    ] {
        assert!(value.get(key).is_some(), "no key {key}");
    }
    assert_eq!(value["kind"], "focus");
    assert_eq!(value["measure"], "app");
    assert_eq!(value["ended_by"], "source_ended");
    assert_eq!(value["format"], "open-eno-session");
    // A folder with no session file, and one that is not JSON, are each a sentence.
    let empty = TempDir::new("session-none");
    assert!(read_session_file(&empty).is_err());
    std::fs::write(
        empty.join("session.json"),
        "{\"format\": \"open-eno-session\", \"vers",
    )
    .unwrap();
    assert!(read_session_file(&empty).is_err());
}

/// Three real lines: the first three seconds of a steady signal.
fn three_lines() -> Vec<Metrics> {
    let lines = Analyzer::new(Config::new(SessionKind::Focus))
        .push(0, &signals::steady(5))
        .unwrap();
    lines[..3].to_vec()
}

fn append_text(folder: &Path, text: &str) {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(folder.join("metrics.jsonl"))
        .unwrap();
    file.write_all(text.as_bytes()).unwrap();
}

#[test]
fn a_cut_last_line_is_left_out_and_a_cut_middle_line_is_an_error() {
    const CUT: &str = "{\"second\":4,\"usab";
    let lines = three_lines();
    let dir = TempDir::new("metrics");
    let mut log = MetricsLog::create(&dir).unwrap();
    for line in &lines {
        log.append(line).unwrap();
    }
    drop(log);
    let whole = read_metrics(&dir).unwrap();
    assert_eq!(whole.len(), 3);
    for (value, line) in whole.iter().zip(&lines) {
        assert_eq!(*value, serde_json::to_value(line).unwrap());
    }
    append_text(&dir, CUT);
    assert_eq!(read_metrics(&dir).unwrap(), whole);

    // The same cut text as line 2 of 4 is not the end of the file: an error.
    let text = std::fs::read_to_string(dir.join("metrics.jsonl")).unwrap();
    let mut rows: Vec<&str> = text.lines().take(3).collect();
    rows.insert(1, CUT);
    std::fs::write(dir.join("metrics.jsonl"), rows.join("\n") + "\n").unwrap();
    assert!(read_metrics(&dir).is_err());
}

fn places(dir: &Path) -> Places {
    Places {
        settings_file: dir.join("config").join("settings.json"),
        default_sessions_dir: dir.join("sessions"),
    }
}

#[test]
fn settings_are_checked_and_kept() {
    let dir = TempDir::new("settings");
    let places = places(&dir);
    let default = settings::load(&places);
    assert_eq!(default, Settings::default());
    assert_eq!(default.sessions_dir, None);
    assert_eq!((default.mains_hz, default.baseline_s), (60, 60));
    assert!(default.save_sessions);
    assert_eq!(serde_json::to_value(&default).unwrap()["measure"], "app");
    assert_eq!(default.ui, serde_json::json!({}));
    assert_eq!(
        settings::sessions_dir(&places, &default),
        dir.join("sessions")
    );

    let chosen = dir.join("elsewhere");
    let wanted = Settings {
        sessions_dir: Some(chosen.to_str().unwrap().to_string()),
        mains_hz: 50,
        baseline_s: 90,
        save_sessions: false,
        measure: Measure::Own,
        ui: serde_json::json!({ "sound": { "volume": 0.4 }, "last_task": "write" }),
    };
    assert_eq!(settings::save(&places, &wanted).unwrap(), wanted);
    assert_eq!(settings::load(&places), wanted);
    assert_eq!(settings::sessions_dir(&places, &wanted), chosen);

    // Each refused change is a sentence and leaves the stored file as it was.
    let stored = std::fs::read(&places.settings_file).unwrap();
    let a_file = dir.join("a-file");
    std::fs::write(&a_file, b"x").unwrap();
    let refused = [
        Settings {
            mains_hz: 55,
            ..wanted.clone()
        },
        Settings {
            baseline_s: 5,
            ..wanted.clone()
        },
        Settings {
            baseline_s: 601,
            ..wanted.clone()
        },
        Settings {
            sessions_dir: Some("relative/path".into()),
            ..wanted.clone()
        },
        Settings {
            sessions_dir: Some(a_file.to_str().unwrap().to_string()),
            ..wanted.clone()
        },
        Settings {
            ui: serde_json::json!(3),
            ..wanted.clone()
        },
        Settings {
            ui: serde_json::json!({ "big": "x".repeat(1_100_000) }),
            ..wanted.clone()
        },
    ];
    for bad in &refused {
        let why = settings::save(&places, bad).unwrap_err();
        assert!(why.ends_with('.') && why.len() > 20, "{why:?}");
        assert_eq!(std::fs::read(&places.settings_file).unwrap(), stored);
    }

    // A file from before `measure` and `ui` existed gets their defaults.
    std::fs::write(
        &places.settings_file,
        "{\"sessions_dir\": null, \"mains_hz\": 50, \"baseline_s\": 120, \"save_sessions\": true}",
    )
    .unwrap();
    let old = settings::load(&places);
    assert_eq!(old.measure, Measure::App);
    assert_eq!(old.ui, serde_json::json!({}));
    assert_eq!((old.mains_hz, old.baseline_s), (50, 120));

    // A file edited by hand to what `save` refuses is not used: the defaults are.
    for (key, value) in [
        ("baseline_s", "100000"),
        ("baseline_s", "0"),
        ("mains_hz", "55"),
    ] {
        let mut edited = serde_json::to_value(&wanted).unwrap();
        edited[key] = serde_json::from_str(value).unwrap();
        std::fs::write(&places.settings_file, edited.to_string()).unwrap();
        assert_eq!(
            settings::load(&places),
            Settings::default(),
            "{key} {value}"
        );
    }

    // A file that cannot be read as settings gives the default.
    std::fs::write(&places.settings_file, "not json").unwrap();
    assert_eq!(settings::load(&places), Settings::default());
}

#[test]
fn nothing_is_written_through_a_link() {
    use std::os::unix::fs::symlink;
    let dir = TempDir::new("no-write-through-links");
    let outside = dir.join("outside");
    std::fs::create_dir(&outside).unwrap();
    let theirs = outside.join("theirs");
    std::fs::write(&theirs, "untouched").unwrap();
    let untouched = || assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "untouched");

    // session.json: a link under the name of the file it is first written as.
    let folder = dir.join("session");
    std::fs::create_dir(&folder).unwrap();
    symlink(&theirs, folder.join("session.json.tmp")).unwrap();
    write_session(&folder, &example()).unwrap();
    untouched();
    assert_eq!(read_session_file(&folder).unwrap(), example());
    // A link under the name session.json itself is replaced, not written through.
    std::fs::remove_file(folder.join("session.json")).unwrap();
    symlink(&theirs, folder.join("session.json")).unwrap();
    write_session(&folder, &example()).unwrap();
    untouched();
    assert!(std::fs::symlink_metadata(folder.join("session.json"))
        .unwrap()
        .is_file());
    // A session folder that is a link to a folder: nothing is written.
    let linked = dir.join("linked");
    symlink(&outside, &linked).unwrap();
    assert!(write_session(&linked, &example()).is_err());
    assert!(MetricsLog::create(&linked).is_err());
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 1);

    // metrics.jsonl: made new, never opened if something has the name.
    let folder = dir.join("lines");
    std::fs::create_dir(&folder).unwrap();
    symlink(&theirs, folder.join("metrics.jsonl")).unwrap();
    assert!(MetricsLog::create(&folder).is_err());
    untouched();
    std::fs::remove_file(folder.join("metrics.jsonl")).unwrap();
    std::fs::write(folder.join("metrics.jsonl"), "already here").unwrap();
    assert!(MetricsLog::create(&folder).is_err());
    assert_eq!(
        std::fs::read_to_string(folder.join("metrics.jsonl")).unwrap(),
        "already here"
    );

    // The settings file: the same, for the name it is first written as and for its own.
    let places = Places {
        settings_file: dir.join("config/settings.json"),
        default_sessions_dir: dir.join("sessions"),
    };
    std::fs::create_dir(dir.join("config")).unwrap();
    symlink(&theirs, dir.join("config/settings.json.tmp")).unwrap();
    symlink(&theirs, &places.settings_file).unwrap();
    settings::save(&places, &Settings::default()).unwrap();
    untouched();
    assert!(std::fs::symlink_metadata(&places.settings_file)
        .unwrap()
        .is_file());
    assert_eq!(settings::load(&places), Settings::default());
}
