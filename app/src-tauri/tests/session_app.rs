//! Sessions run in the real app: its commands called from the page in the system web view,
//! its events received there, on recordings played as the link.
//!
//! Each test starts the app's own program in a self-test run on the page
//! `selftest-session.html` with a scenario file. The app opens a window, so these tests need
//! a desktop session; run them one at a time (`--test-threads=1`). Nothing here touches a
//! headset or a serial port.

mod support;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use open_eno::replay::read_recording;
use open_eno_app::log::scan;
use open_eno_app::session_files::{read_metrics, read_session_file, EndedBy, RECORDING_FILES};
use serde_json::{json, Value};
use support::app::{read_json, run_app_in, spawn_app_in, Run};
use support::session::{names, stepped_dir, two_part_dirs};
use support::{fixture, recording, TempDir};

const BIN: &str = env!("CARGO_BIN_EXE_open-eno-app");

/// Write the scenario file into `dir`; the run folder is `dir/run`.
fn environment(dir: &Path, scenario: &Value) -> (PathBuf, PathBuf) {
    let file = dir.join("scenario.json");
    std::fs::write(&file, serde_json::to_string_pretty(scenario).unwrap()).unwrap();
    (dir.join("run"), file)
}

fn run_scenario(dir: &Path, scenario: &Value, more: &[(&str, &str)]) -> Run {
    let (run_dir, file) = environment(dir, scenario);
    let mut env = vec![
        ("OPEN_ENO_APP_SELFTEST_PAGE", "selftest-session.html"),
        ("OPEN_ENO_APP_SELFTEST_TIMEOUT_S", "120"),
        ("OPEN_ENO_APP_SELFTEST_SCENARIO", file.to_str().unwrap()),
    ];
    env.extend_from_slice(more);
    run_app_in(BIN, &run_dir, &env)
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// The one session folder of a run.
fn session_folder(run_dir: &Path) -> PathBuf {
    let sessions = run_dir.join("sessions");
    let folders: Vec<PathBuf> = std::fs::read_dir(&sessions)
        .unwrap_or_else(|e| panic!("no sessions folder in {}: {e}", run_dir.display()))
        .map(|e| e.unwrap().path())
        .filter(|p| std::fs::symlink_metadata(p).unwrap().file_type().is_dir())
        .collect();
    assert_eq!(folders.len(), 1, "{folders:?}");
    folders.into_iter().next().unwrap()
}

fn lines(folder: &Path) -> Vec<Value> {
    std::fs::read_to_string(folder.join("metrics.jsonl"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn seconds_received(info: &Value) -> Vec<u64> {
    info["seconds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_u64().unwrap())
        .collect()
}

/// `values` with repeats that follow each other removed.
fn without_repeats(values: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for value in values {
        if out.last() != Some(&value) {
            out.push(value);
        }
    }
    out
}

/// The `link` states the page saw from the session (part 1 on), repeats removed.
fn session_links(info: &Value) -> Vec<String> {
    without_repeats(
        info["links"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|l| l["part"].as_u64().unwrap() >= 1)
            .map(|l| l["state"].as_str().unwrap().to_string())
            .collect(),
    )
}

fn phases(info: &Value) -> Vec<&str> {
    info["phases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap())
        .collect()
}

fn focus_scenario(dir: &Path) -> Value {
    json!({
        "name": "session",
        "parts": [text(&stepped_dir(dir))],
        "speed": 16,
        "gap_s": 0,
        "switch_at": 90,
        "args": { "kind": "focus", "task": "write", "save": true },
    })
}

/// What both runs of the focus session must show: every line arrived and was saved.
fn assert_whole_focus_session(run: &Run) -> Value {
    let info = run.info("session").clone();
    let all: Vec<u64> = (1..=160).collect();
    assert_eq!(seconds_received(&info), all);
    assert_eq!(info["counts"]["metrics"], 160);
    let folder = session_folder(&run.dir);
    let saved = lines(&folder);
    assert_eq!(saved.len(), 160);
    let file = read_session_file(&folder).unwrap();
    assert!(file.finished);
    info
}

#[test]
fn a_focus_session_runs_end_to_end_in_the_app() {
    let dir = TempDir::new("app-focus");
    let run = run_scenario(&dir, &focus_scenario(&dir), &[]);
    let info = assert_whole_focus_session(&run);
    assert!(
        info["contacts_before"].as_array().unwrap().len() >= 2,
        "{}",
        info["contacts_before"]
    );
    assert_eq!(info["metrics_before_start"], false);
    assert_eq!(info["visibility"], "visible");
    // Reported for the record: how many of each event the page received.
    println!(
        "events the page received at 16 times speed: {}",
        info["counts"]
    );

    let folder = session_folder(&run.dir);
    assert_eq!(names(&folder), ["metrics.jsonl", "part-01", "session.json"]);
    let mut files = names(&folder.join("part-01"));
    let mut expected: Vec<String> = RECORDING_FILES.iter().map(|f| f.to_string()).collect();
    files.sort();
    expected.sort();
    assert_eq!(files, expected);
    let saved = lines(&folder);
    for line in &saved {
        let second = line["second"].as_u64().unwrap();
        if (70..=113).contains(&second) {
            assert_eq!(line["state"], "focused", "second {second}");
        }
    }
    let part = read_recording(&folder.join("part-01")).unwrap();
    assert_eq!(part.data.len(), 40000);
    let labels: Vec<&str> = part.markers.iter().map(|m| m.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "session start",
            "task: write",
            "baseline end",
            "task: read",
            "marker: door"
        ]
    );
    let file = read_session_file(&folder).unwrap();
    assert!(file.finished);
    assert_eq!(file.tasks.len(), 2);
    let list = info["list"]["sessions"].as_array().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["seconds"]["own"]["focused"], 44);
    assert_eq!(info["detail_seconds"], list[0]["seconds"]);
    assert_eq!(info["detail_lines"], 160);
    assert_eq!(
        info["csv"],
        json!({ "file_name": "open-eno-work-log.csv", "rows": 2 })
    );
    // The self-test's CSV is written into the run folder, under the name the page gave.
    assert!(run.dir.join("open-eno-work-log.csv").is_file());
    assert!(!run.dir.join("sessions/open-eno-work-log.csv").exists());
    let write = file.tasks[0].end_s.unwrap() - file.tasks[0].start_s;
    let read = file.tasks[1].end_s.unwrap() - file.tasks[1].start_s;
    assert!((90.0..=92.0).contains(&write), "{write}");
    assert_eq!(write + read, 160.0);
    assert_eq!(phases(&info), ["baseline", "running", "ended"]);
    assert_eq!(session_links(&info), ["connected", "lost", "ended"]);
    assert_eq!(info["started"]["saved"], true);
    assert_eq!(info["last_session"]["ended_by"], "source_ended");
    // Nothing was written outside the run folder: the settings file, if written, is here,
    // and the run folder holds only what a run writes.
    let mut top = names(&run.dir);
    top.retain(|name| name != "settings.json");
    assert_eq!(
        top,
        [
            "open-eno-work-log.csv",
            "progress.json",
            "results.json",
            "sessions"
        ]
    );
}

#[test]
fn with_the_window_hidden_the_session_still_runs_and_saves() {
    let dir = TempDir::new("app-hidden");
    let run = run_scenario(
        &dir,
        &focus_scenario(&dir),
        &[("OPEN_ENO_APP_SELFTEST_WINDOW", "hidden")],
    );
    let info = assert_whole_focus_session(&run);
    assert_eq!(info["visibility"], "hidden");
    println!(
        "events the page received with the window hidden: {}",
        info["counts"]
    );
}

#[test]
fn the_worn_recording_is_reported_as_no_reading_in_the_app() {
    let dir = TempDir::new("app-worn");
    let worn = dir.join("worn");
    recording(&worn, &fixture("worn_cues_40s.bin"));
    let scenario = json!({
        "name": "session",
        "parts": [text(&worn)],
        "speed": 8,
        "gap_s": 0,
        "args": { "kind": "focus", "save": true },
    });
    let run = run_scenario(&dir, &scenario, &[]);
    let info = run.info("session");
    assert_eq!(info["counts"]["metrics"], 39);
    let saved = lines(&session_folder(&run.dir));
    assert_eq!(saved.len(), 39);
    for line in &saved {
        assert!(line["focus"].is_null() && line["state"].is_null(), "{line}");
        assert_eq!(line["app_state"], "no_reading");
        assert_eq!(line["app_clean"], false);
    }
    let last = &info["last_session"];
    assert_eq!(last["phase"], "ended");
    let zero = json!({
        "baseline": 0, "focused": 0, "calm": 0, "neither": 0,
        "no_reading": 0, "unassigned": 0, "no_index": 0
    });
    let mut own = zero.clone();
    own["baseline"] = 39.into();
    own["no_index"] = 39.into();
    let mut app = zero;
    app["no_reading"] = 39.into();
    app["no_index"] = 9.into();
    assert_eq!(last["seconds"]["own"], own);
    assert_eq!(last["seconds"]["app"], app);
    assert_eq!(
        last["baseline"],
        json!({ "setting_s": 60, "readings_s": 0, "needed": 45, "closed_at_s": null })
    );
    let contacts = info["contacts"].as_array().unwrap();
    assert_eq!(contacts.len(), 39);
    for event in contacts {
        if event["second"].as_u64().unwrap() >= 2 {
            assert_eq!(event["contact"][0], "off", "{event}");
        }
    }
}

#[test]
fn a_lost_link_makes_two_parts_in_the_app() {
    let dir = TempDir::new("app-two-parts");
    let parts = two_part_dirs(&dir);
    let scenario = json!({
        "name": "session",
        "parts": [text(&parts[0]), text(&parts[1])],
        "speed": 16,
        "gap_s": 30.0,
        "args": { "kind": "focus", "save": true },
    });
    let run = run_scenario(&dir, &scenario, &[]);
    let info = run.info("session");
    let folder = session_folder(&run.dir);
    assert_eq!(
        names(&folder),
        ["metrics.jsonl", "part-01", "part-02", "session.json"]
    );
    assert_eq!(
        read_recording(&folder.join("part-01")).unwrap().data.len(),
        30000
    );
    assert_eq!(
        read_recording(&folder.join("part-02")).unwrap().data.len(),
        2500
    );
    assert_eq!(
        session_links(info),
        [
            "connected",
            "lost",
            "reconnecting",
            "connected",
            "lost",
            "ended"
        ]
    );
    assert!(phases(info).contains(&"reconnecting"), "{}", info["phases"]);
    let saved = lines(&folder);
    assert_eq!(saved.len(), 160);
    for line in &saved {
        let second = line["second"].as_u64().unwrap();
        if (125..=155).contains(&second) {
            assert_eq!(line["state"], "no_reading", "second {second}");
        }
    }
    let all: Vec<u64> = (1..=160).collect();
    assert_eq!(seconds_received(info), all);
    assert_eq!(info["list"]["sessions"][0]["parts"], 2);
}

#[test]
fn a_recording_opened_for_viewing_runs_a_whole_session_and_saves_nothing() {
    let dir = TempDir::new("app-replay");
    let stepped = stepped_dir(&dir);
    let scenario = json!({
        "name": "replay",
        "path": text(&stepped),
        "replay_speed": 20,
        "args": { "kind": "focus", "save": true },
    });
    let run = run_scenario(&dir, &scenario, &[]);
    let info = run.info("replay");
    let replay = &info["replay"];
    let name = replay["name"].as_str().unwrap();
    assert_eq!(name, stepped.file_name().unwrap().to_str().unwrap());
    assert!(!name.contains('/'));
    assert_eq!(replay["seconds"], 160.0);
    assert_eq!(replay["samples"], 40000);
    assert_eq!(replay["lost"], 0);
    assert_eq!(replay["finished"], true);
    assert_eq!(replay["speed"], 20.0);
    assert_eq!(info["saved"], false);
    assert!(info["folder_name"].is_null());
    assert!(info["list"]["sessions"].as_array().unwrap().is_empty());
    let all: Vec<u64> = (1..=160).collect();
    assert_eq!(seconds_received(info), all);
    assert_eq!(info["last_session"]["saved"], false);
    // Nothing was saved: no session folder, and no sessions folder holding anything.
    let sessions = run.dir.join("sessions");
    assert!(!sessions.exists() || names(&sessions).is_empty());
}

#[test]
fn commands_out_of_order_are_refused_with_sentences() {
    let dir = TempDir::new("app-order");
    let stepped = stepped_dir(&dir);
    // A folder outside the run folder, which no command may write to or show.
    let elsewhere = dir.join("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    let bad_csv_names = [
        "../x.csv".to_string(),
        "a/b.csv".to_string(),
        elsewhere.join("x.csv").to_str().unwrap().to_string(),
        "x.txt".to_string(),
        ".csv".to_string(),
        "..".to_string(),
        String::new(),
        "linked.csv".to_string(),
    ];
    let scenario = json!({
        "name": "order",
        "parts": [text(&stepped)],
        "speed": 16,
        "path": text(&stepped),
        "elsewhere": text(&elsewhere),
        "bad_csv_names": bad_csv_names,
        "args": { "kind": "focus", "save": true },
    });
    // Before the run: a name in the run folder that is a link to a file elsewhere, and a
    // name in the sessions folder that is a link to a folder elsewhere.
    let (run_dir, _) = environment(&dir, &scenario);
    std::fs::create_dir_all(run_dir.join("sessions")).unwrap();
    let target = elsewhere.join("target.csv");
    std::fs::write(&target, "untouched").unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&target, run_dir.join("linked.csv")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, run_dir.join("sessions/a-link")).unwrap();
    }
    let run = run_scenario(&dir, &scenario, &[]);
    let info = run.info("order");
    let by_chooser = "The sessions folder is chosen with the folder chooser.";
    let not_a_name = "That is not the name of a saved session.";
    let expected = [
        (
            "start_without_source",
            "Nothing is connected. Open a recording first.",
        ),
        ("end_without_session", "No session is running."),
        ("switch_without_session", "No session is running."),
        ("marker_without_session", "No session is running."),
        ("sessions_dir_from_page", by_chooser),
        ("second_start", "A session is already running."),
        (
            "source_while_running",
            "A session is running. End it first.",
        ),
        (
            "replay_while_running",
            "A session is running. End it first.",
        ),
        ("switch_after_end", "No session is running."),
        ("read_bad_id", not_a_name),
        ("read_absolute_id", not_a_name),
        ("reveal_bad_id", not_a_name),
        ("reveal_absolute_id", not_a_name),
        ("reveal_nobody", "There is no saved session named nobody."),
        ("reveal_a_link", "There is no saved session named a-link."),
    ];
    for (key, sentence) in expected {
        assert_eq!(info[key], sentence, "{key}");
    }
    for key in ["bad_baseline", "long_marker", "marker_with_a_line_break"] {
        let why = info[key]
            .as_str()
            .unwrap_or_else(|| panic!("{key} was not refused"));
        assert!(why.ends_with('.'), "{key}: {why}");
    }
    // The settings: what the page may change was stored, in the run folder; the sessions
    // folder stayed the run's own.
    assert_eq!(info["loaded"]["baseline_s"], 60);
    assert!(info["loaded"]["sessions_dir"].is_null());
    assert_eq!(info["saved_baseline_s"], 90);
    assert_eq!(info["after"]["baseline_s"], 90);
    assert!(info["after"]["sessions_dir"].is_null());
    assert_eq!(info["started"]["baseline_s"], 90);
    assert!(run.dir.join("settings.json").is_file());
    assert_eq!(info["ended_by"], "user");
    assert_eq!(info["end_twice_same"], true);
    // The CSV names.
    for name in &bad_csv_names {
        let why = info["csv_names"][name]
            .as_str()
            .unwrap_or_else(|| panic!("{name:?} was not refused"));
        assert_eq!(
            why,
            "The file's name must be a plain name that ends with .csv."
        );
    }
    assert_eq!(info["csv"], json!({ "file_name": "log.csv", "rows": 1 }));
    assert!(run.dir.join("log.csv").is_file());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "untouched");
    assert_eq!(names(&elsewhere), ["target.csv"]);
    let folder = session_folder(&run.dir);
    assert!(read_session_file(&folder).unwrap().finished);
}

#[test]
fn a_killed_app_leaves_a_readable_unfinished_session() {
    let dir = TempDir::new("app-crash");
    let scenario = json!({
        "name": "crash",
        "parts": [text(&stepped_dir(&dir))],
        "speed": 8,
        "args": { "kind": "focus", "save": true },
    });
    let (run_dir, file) = environment(&dir, &scenario);
    let env = [
        ("OPEN_ENO_APP_SELFTEST_PAGE", "selftest-session.html"),
        ("OPEN_ENO_APP_SELFTEST_TIMEOUT_S", "120"),
        ("OPEN_ENO_APP_SELFTEST_SCENARIO", file.to_str().unwrap()),
    ];
    let mut child = spawn_app_in(BIN, &run_dir, &env);
    let began = Instant::now();
    let count = || -> usize {
        let Ok(folders) = std::fs::read_dir(run_dir.join("sessions")) else {
            return 0;
        };
        folders
            .filter_map(Result::ok)
            .filter_map(|f| std::fs::read_to_string(f.path().join("metrics.jsonl")).ok())
            .map(|text| text.lines().count())
            .max()
            .unwrap_or(0)
    };
    while count() < 30 {
        if began.elapsed() > Duration::from_secs(60) {
            let _ = child.kill();
            let _ = child.wait();
            panic!(
                "no 30 lines after 60 s ({} so far); progress: {:#}",
                count(),
                read_json(&run_dir.join("progress.json"))
            );
        }
        assert!(
            child.try_wait().unwrap().is_none(),
            "the app ended by itself; results: {:#}",
            read_json(&run_dir.join("results.json"))
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    child.kill().unwrap();
    child.wait().unwrap();

    let folder = session_folder(&run_dir);
    let file = read_session_file(&folder).unwrap();
    assert!(!file.finished);
    let part = read_recording(&folder.join("part-01")).unwrap();
    assert!(!part.meta.finished);
    assert!(part.data.len() >= 7500, "{}", part.data.len());
    let markers = std::fs::read_to_string(folder.join("part-01/markers.jsonl")).unwrap();
    assert!(markers.contains("session start"), "{markers}");

    // A second run on the same run folder lists it.
    let _ = std::fs::remove_file(run_dir.join("results.json"));
    let _ = std::fs::remove_file(run_dir.join("progress.json"));
    let run = run_scenario(&dir, &json!({ "name": "log" }), &[]);
    let info = run.info("log");
    let list = info["list"]["sessions"].as_array().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["finished"], false);
    assert!(list[0]["actual_s"].as_f64().unwrap() >= 30.0, "{}", list[0]);
    assert!(info["detail"]["metrics"].as_array().unwrap().len() >= 30);
    assert_eq!(info["detail"]["session"]["finished"], false);
    assert!(info["list"]["skipped"].as_array().unwrap().is_empty());
}

/// Quitting the app, or closing its window, while a session runs: the session is ended as
/// when the person ends it, and its folder is whole.
#[test]
fn a_quit_or_a_closed_window_ends_the_session_and_leaves_it_whole() {
    for how in ["exit", "close"] {
        let dir = TempDir::new("app-quit");
        let scenario = json!({
            "name": "quit",
            "how": how,
            "quit_at": 30,
            "parts": [text(&stepped_dir(&dir))],
            "speed": 8,
            "args": { "kind": "focus", "save": true, "task": "write" },
        });
        let (run_dir, file) = environment(&dir, &scenario);
        let env = [
            ("OPEN_ENO_APP_SELFTEST_PAGE", "selftest-session.html"),
            ("OPEN_ENO_APP_SELFTEST_TIMEOUT_S", "120"),
            ("OPEN_ENO_APP_SELFTEST_SCENARIO", file.to_str().unwrap()),
        ];
        let mut child = spawn_app_in(BIN, &run_dir, &env);
        let began = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if began.elapsed() > Duration::from_secs(60) {
                let _ = child.kill();
                let _ = child.wait();
                panic!(
                    "{how}: the app had not quit after 60 s; progress: {:#}",
                    read_json(&run_dir.join("progress.json"))
                );
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        assert_eq!(status.code(), Some(0), "{how}");

        let folder = session_folder(&run_dir);
        let file = read_session_file(&folder).unwrap();
        assert!(file.finished, "{how}");
        assert_eq!(file.ended_by, Some(EndedBy::Quit), "{how}");
        assert!(file.scores.is_some() && file.seconds.is_some(), "{how}");
        assert!(file.save_error.is_none(), "{how}: {:?}", file.save_error);
        let actual_s = file.actual_s.unwrap();
        assert!((30.0..60.0).contains(&actual_s), "{how}: {actual_s}");
        let part = read_recording(&folder.join("part-01")).unwrap();
        assert!(part.meta.finished, "{how}");
        assert_eq!(part.meta.samples as f64 / 250.0, actual_s, "{how}");
        assert!(folder.join("part-01/recording.bdf").is_file(), "{how}");
        let labels: Vec<&str> = part.markers.iter().map(|m| m.label.as_str()).collect();
        assert_eq!(labels.first(), Some(&"session start"), "{how}");
        assert_eq!(labels.last(), Some(&"session end"), "{how}");
        let lines = read_metrics(&folder).unwrap();
        assert!(lines.len() >= 30, "{how}: {}", lines.len());
        let found = scan(&run_dir.join("sessions")).unwrap();
        assert!(found.skipped.is_empty(), "{how}: {:?}", found.skipped);
        assert!(found.sessions[0].finished, "{how}");
        assert_eq!(found.sessions[0].ended_by, Some(EndedBy::Quit), "{how}");
    }
}

/// Start the app on a quit scenario and wait for it to end by itself.
fn run_to_quit(dir: &TempDir, scenario: &Value, more: &[(&str, &str)]) -> PathBuf {
    let (run_dir, file) = environment(dir, scenario);
    let mut env = vec![
        ("OPEN_ENO_APP_SELFTEST_PAGE", "selftest-session.html"),
        ("OPEN_ENO_APP_SELFTEST_TIMEOUT_S", "120"),
        ("OPEN_ENO_APP_SELFTEST_SCENARIO", file.to_str().unwrap()),
    ];
    env.extend_from_slice(more);
    let mut child = spawn_app_in(BIN, &run_dir, &env);
    let began = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if began.elapsed() > Duration::from_secs(60) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the app had not quit after 60 s");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    run_dir
}

/// A quit asked for while the session is still being started: the start is refused and
/// nothing is made, or the session it made is ended whole. Never a session left running.
#[test]
fn a_quit_during_the_start_leaves_no_session_or_a_whole_one() {
    for round in 0..3 {
        let dir = TempDir::new("app-quit-at-start");
        let scenario = json!({
            "name": "quit",
            "how": "exit",
            "quit_at": 0,
            "parts": [text(&stepped_dir(&dir))],
            "speed": 8,
            "args": { "kind": "focus", "save": true },
        });
        let run_dir = run_to_quit(&dir, &scenario, &[]);
        let found = scan(&run_dir.join("sessions")).unwrap();
        assert!(found.skipped.is_empty(), "{:?}", found.skipped);
        println!(
            "round {round}: a quit during the start left {} session(s)",
            found.sessions.len()
        );
        for session in &found.sessions {
            assert!(session.finished, "round {round}: {session:?}");
            assert_eq!(session.ended_by, Some(EndedBy::Quit));
        }
    }
}

/// The wait at a quit runs out before the session has ended (here 1 ms): the app quits all
/// the same, and what is on the disk is a session the Log reads.
#[test]
fn a_quit_that_cannot_wait_leaves_a_session_the_log_reads() {
    let dir = TempDir::new("app-quit-no-wait");
    let scenario = json!({
        "name": "quit",
        "how": "exit",
        "quit_at": 30,
        "parts": [text(&stepped_dir(&dir))],
        "speed": 8,
        "args": { "kind": "focus", "save": true },
    });
    let began = Instant::now();
    let run_dir = run_to_quit(
        &dir,
        &scenario,
        &[("OPEN_ENO_APP_SELFTEST_QUIT_WAIT_MS", "1")],
    );
    // 30 s of signal at speed 8 and the start of the app: not the 10 s of a full wait more.
    assert!(
        began.elapsed() < Duration::from_secs(20),
        "{:?}",
        began.elapsed()
    );
    let found = scan(&run_dir.join("sessions")).unwrap();
    assert!(found.skipped.is_empty(), "{:?}", found.skipped);
    assert_eq!(found.sessions.len(), 1);
    let session = &found.sessions[0];
    println!(
        "a quit with 1 ms to wait left the session finished: {}",
        session.finished
    );
    assert!(session.actual_s >= 29.0, "{}", session.actual_s);
    let whole = open_eno_app::log::read(&run_dir.join("sessions"), &session.id).unwrap();
    assert!(whole.metrics.len() >= 29);
    let part = read_recording(&session_folder(&run_dir).join("part-01")).unwrap();
    assert!(part.data.len() >= 7000, "{}", part.data.len());
    if !session.finished {
        assert_eq!(session.ended_by, None);
        assert!(
            !read_session_file(&session_folder(&run_dir))
                .unwrap()
                .finished
        );
    }
}

#[test]
fn a_start_that_is_refused_leaves_the_recording_open_as_before() {
    let dir = TempDir::new("app-failed-start");
    let scenario = json!({
        "name": "failed_start",
        "parts": [text(&stepped_dir(&dir))],
        "speed": 16,
        "args": { "kind": "focus", "save": true },
    });
    let run = run_scenario(&dir, &scenario, &[]);
    let info = run.info("failed_start");
    assert_eq!(
        info["refused"],
        "The planned length must be at least one second."
    );
    // The preview goes on after the refusal: seconds of contact keep coming.
    let (before, after) = (
        info["contact_before"].as_u64().unwrap(),
        info["contact_after"].as_u64().unwrap(),
    );
    assert!(after >= before + 10, "{before} then {after}");
    // And a session can be started on it without opening it again.
    assert_eq!(info["saved"], true);
    let found = scan(&run.dir.join("sessions")).unwrap();
    assert_eq!(found.sessions.len(), 1);
    assert!(found.sessions[0].finished);
}
