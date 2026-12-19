//! The Log built from session folders, reading one session whole, and the CSV export.

mod support;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use open_eno::analysis::state::SessionKind;
use open_eno_app::engine::SessionSummary;
use open_eno_app::log::{check_id, export_csv, read, scan, CSV_HEADER};
use open_eno_app::session_files::StateSeconds;
use serde_json::Value;
use support::session::{args, args_with_task, link, run, stepped_dir, two_parts};
use support::{fixture, recording, TempDir};

/// The three sessions every test starts from, made once with the real engine at speed 50.
struct Made {
    dir: TempDir,
    a: String,
    b: String,
    c: String,
    a_summary: SessionSummary,
}

fn made() -> &'static Made {
    static MADE: OnceLock<Made> = OnceLock::new();
    MADE.get_or_init(|| {
        let dir = TempDir::new("log-made");
        let sessions = dir.join("sessions");
        // A: two tasks, `write`, then `read` after second 70, to the source's end.
        let mut a = run(
            link(vec![stepped_dir(&dir)], 0.0),
            args_with_task(SessionKind::Focus, "write"),
            &sessions,
        );
        a.events.wait_for_second(70);
        a.engine.switch_task(Some("read".into())).unwrap();
        let a_summary = a.engine.wait();
        // B: two parts with a gap of 30 s.
        let b = run(two_parts(&dir, 30.0), args(SessionKind::Focus), &sessions);
        b.engine.wait();
        // C: a record-only session of the worn recording.
        let worn = dir.join("worn");
        recording(&worn, &fixture("worn_cues_40s.bin"));
        let c = run(
            link(vec![worn], 0.0),
            args(SessionKind::RecordOnly),
            &sessions,
        );
        c.engine.wait();
        Made {
            a: a.started.id.clone(),
            b: b.started.id.clone(),
            c: c.started.id.clone(),
            a_summary,
            dir,
        }
    })
}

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

/// A copy of the three sessions in a sessions folder of the test's own.
fn sessions(tag: &str) -> (TempDir, PathBuf) {
    let dir = TempDir::new(tag);
    let sessions = dir.join("sessions");
    copy_tree(&made().dir.join("sessions"), &sessions);
    (dir, sessions)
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

fn add(a: StateSeconds, b: StateSeconds) -> StateSeconds {
    StateSeconds {
        baseline: a.baseline + b.baseline,
        focused: a.focused + b.focused,
        calm: a.calm + b.calm,
        neither: a.neither + b.neither,
        no_reading: a.no_reading + b.no_reading,
        unassigned: a.unassigned + b.unassigned,
        no_index: a.no_index + b.no_index,
    }
}

#[test]
fn the_log_lists_what_the_folders_hold() {
    let m = made();
    let (_dir, sessions) = sessions("log-list");
    let list = scan(&sessions).unwrap();
    assert!(list.skipped.is_empty(), "{:?}", list.skipped);
    let ids: Vec<&str> = list.sessions.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, [m.c.as_str(), m.b.as_str(), m.a.as_str()]);
    let (c, b, a) = (&list.sessions[0], &list.sessions[1], &list.sessions[2]);

    assert_eq!(a.actual_s, 160.0);
    assert_eq!(a.parts, 1);
    assert!(a.finished);
    assert_eq!(a.tasks.len(), 2);
    assert_eq!(a.stretches.len(), 2);
    assert_eq!(
        add(a.stretches[0].state.own, a.stretches[1].state.own),
        a.seconds.own
    );
    assert_eq!(
        add(a.stretches[0].state.app, a.stretches[1].state.app),
        a.seconds.app
    );
    assert_eq!(a.seconds, m.a_summary.seconds);
    assert_eq!(a.scores, m.a_summary.scores);
    assert_eq!((a.samples, a.lost), (40000, 0));
    assert_eq!(a.model, "fsaverage-eloreta-5areas-1");
    assert_eq!(serde_json::to_value(a.kind).unwrap(), "focus");

    assert_eq!(b.parts, 2);
    assert_eq!(b.lost, 0);
    assert_eq!(b.samples, 32500);
    assert_eq!(b.seconds.own.no_reading, 31);
    assert_eq!(b.actual_s, 160.0);

    assert_eq!(serde_json::to_value(c.kind).unwrap(), "record_only");
    assert_eq!(
        c.seconds.own,
        StateSeconds {
            baseline: 39,
            no_index: 39,
            ..StateSeconds::default()
        }
    );
    assert_eq!(
        c.seconds.app,
        StateSeconds {
            unassigned: 39,
            no_index: 9,
            ..StateSeconds::default()
        }
    );

    std::fs::remove_dir_all(sessions.join(&m.b)).unwrap();
    let list = scan(&sessions).unwrap();
    let ids: Vec<&str> = list.sessions.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, [m.c.as_str(), m.a.as_str()]);

    // A sessions folder that is not there yet is an empty Log.
    let none = scan(&sessions.join("not-made-yet")).unwrap();
    assert!(none.sessions.is_empty() && none.skipped.is_empty());
}

#[test]
fn other_things_in_the_folder_do_not_break_the_log() {
    let m = made();
    let (_dir, sessions) = sessions("log-other");
    std::fs::create_dir(sessions.join("an-empty-folder")).unwrap();
    std::fs::create_dir(sessions.join("just-notes")).unwrap();
    std::fs::write(sessions.join("just-notes/notes.txt"), "not a session").unwrap();
    std::fs::write(sessions.join("stray.csv"), "a,b\r\n").unwrap();
    std::fs::create_dir(sessions.join("cut-short")).unwrap();
    std::fs::write(
        sessions.join("cut-short/session.json"),
        "{\"format\": \"open-eno-session\", \"vers",
    )
    .unwrap();
    copy_tree(&sessions.join(&m.a), &sessions.join("no-part"));
    std::fs::remove_dir_all(sessions.join("no-part/part-01")).unwrap();

    let list = scan(&sessions).unwrap();
    let mut ids: Vec<&str> = list.sessions.iter().map(|s| s.id.as_str()).collect();
    ids.sort();
    let mut expected = [m.a.as_str(), m.b.as_str(), m.c.as_str()];
    expected.sort();
    assert_eq!(ids, expected);
    let mut skipped: Vec<&str> = list.skipped.iter().map(|s| s.folder.as_str()).collect();
    skipped.sort();
    assert_eq!(skipped, ["cut-short", "no-part"]);
    for item in &list.skipped {
        assert!(item.reason.ends_with('.'), "{}", item.reason);
        assert!(item.reason.len() > 20, "{}", item.reason);
        assert!(!item.reason.contains('/'), "{}", item.reason);
    }
    // A session file of another format is named too.
    std::fs::create_dir(sessions.join("other-format")).unwrap();
    std::fs::write(
        sessions.join("other-format/session.json"),
        "{\"format\": \"something-else\"}",
    )
    .unwrap();
    assert_eq!(scan(&sessions).unwrap().skipped.len(), 3);
}

#[test]
fn an_unfinished_session_is_listed_as_unfinished() {
    let m = made();
    let (_dir, sessions) = sessions("log-unfinished");
    let copy = sessions.join("still-running");
    copy_tree(&sessions.join(&m.a), &copy);
    // The session file as it stands while a session runs.
    let path = copy.join("session.json");
    let mut json: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    json["finished"] = false.into();
    for key in ["actual_s", "ended_by", "seconds", "scores"] {
        json[key] = Value::Null;
    }
    let last = json["tasks"].as_array().unwrap().len() - 1;
    json["tasks"][last]["end"] = Value::Null;
    json["tasks"][last]["end_s"] = Value::Null;
    std::fs::write(&path, serde_json::to_string_pretty(&json).unwrap()).unwrap();
    // The last 60 lines are gone, and half of the line before them.
    let text = std::fs::read_to_string(copy.join("metrics.jsonl")).unwrap();
    let rows: Vec<&str> = text.lines().collect();
    assert_eq!(rows.len(), 160);
    let mut cut = rows[..99].join("\n");
    cut.push('\n');
    cut.push_str(&rows[99][..rows[99].len() / 2]);
    std::fs::write(copy.join("metrics.jsonl"), cut).unwrap();

    let list = scan(&sessions).unwrap();
    assert!(list.skipped.is_empty(), "{:?}", list.skipped);
    assert_eq!(list.sessions.len(), 4);
    let entry = list
        .sessions
        .iter()
        .find(|s| s.id == "still-running")
        .unwrap();
    assert!(!entry.finished);
    assert_eq!(entry.ended_by, None);
    assert_eq!(entry.actual_s, 99.0);
    assert_eq!(entry.seconds.own, own(60, 30, 9, 0, 5));
    assert_eq!(entry.seconds.gap_without_lines, 0);
    assert_eq!(entry.scores.counted_s, 90);
    let last = entry.tasks.last().unwrap();
    assert_eq!(last.end_s, Some(99.0));
    assert_eq!(last.end, None);
    assert_eq!(entry.stretches.last().unwrap().end_s, 99.0);
    let detail = read(&sessions, "still-running").unwrap();
    assert_eq!(detail.metrics.len(), 99);
    assert!(!detail.session.finished);
}

#[test]
fn a_session_is_read_whole() {
    let m = made();
    let (_dir, sessions) = sessions("log-read");
    let detail = read(&sessions, &m.a).unwrap();
    assert_eq!(detail.metrics.len(), 160);
    assert_eq!(detail.entry.id, m.a);
    assert_eq!(detail.entry.seconds, m.a_summary.seconds);
    assert_eq!(detail.entry.scores, m.a_summary.scores);
    assert_eq!(detail.longest_s, m.a_summary.longest_s);
    assert_eq!(detail.tasks, m.a_summary.tasks);
    let labels: Vec<Option<&str>> = detail.tasks.iter().map(|t| t.label.as_deref()).collect();
    assert_eq!(labels, [Some("write"), Some("read")]);
    assert_eq!(detail.tasks[0].seconds + detail.tasks[1].seconds, 160.0);
    let markers: Vec<(u32, &str)> = detail
        .markers
        .iter()
        .map(|m| (m.part, m.label.as_str()))
        .collect();
    assert_eq!(
        markers,
        [
            (1, "session start"),
            (1, "task: write"),
            (1, "baseline end"),
            (1, "task: read")
        ]
    );
    assert!(detail.session.finished);
    assert_eq!(detail.session.id, m.a);

    let detail = read(&sessions, &m.b).unwrap();
    let markers: Vec<(u32, &str)> = detail
        .markers
        .iter()
        .map(|m| (m.part, m.label.as_str()))
        .collect();
    assert_eq!(
        markers,
        [
            (1, "session start"),
            (1, "task: (none)"),
            (1, "baseline end"),
            (2, "task: (none)")
        ]
    );
    assert_eq!(detail.entry.parts, 2);
    assert_eq!(detail.metrics.len(), 160);
}

#[test]
fn an_id_that_is_not_a_folder_name_is_refused() {
    let m = made();
    let (dir, sessions) = sessions("log-ids");
    // Session files outside the sessions folder, which must never come back: one in its
    // parent, and a whole session beside it under the name of a real one.
    copy_tree(&sessions.join(&m.c), &dir.join(&m.a));
    std::fs::copy(
        sessions.join(&m.c).join("session.json"),
        dir.join("session.json"),
    )
    .unwrap();
    std::fs::copy(
        sessions.join(&m.c).join("metrics.jsonl"),
        dir.join("metrics.jsonl"),
    )
    .unwrap();
    let absolute = sessions.join(&m.a);
    let outside = [
        format!("../{}", m.a),
        format!("{0}/../{0}", m.a),
        ".".to_string(),
        "..".to_string(),
        ".hidden".to_string(),
        absolute.to_str().unwrap().to_string(),
        format!("..\\{}", m.a),
        String::new(),
    ];
    for id in &outside {
        let why = check_id(id).unwrap_err();
        assert!(why.ends_with('.'), "{why}");
        let why = read(&sessions, id)
            .err()
            .unwrap_or_else(|| panic!("{id:?} was read"));
        assert!(why.ends_with('.'), "{why}");
        assert!(!why.contains(dir.to_str().unwrap()), "{why}");
    }
    assert!(check_id("nobody").is_ok());
    let why = read(&sessions, "nobody").err().unwrap();
    assert!(why.ends_with('.') && why.contains("nobody"), "{why}");
    assert!(check_id(&m.a).is_ok());
    assert_eq!(read(&sessions, &m.a).unwrap().entry.id, m.a);
}

/// The fields of each row of a CSV text: quoted fields may hold commas, quotes (doubled)
/// and line breaks; rows end with CR LF.
fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => quoted = false,
                other => field.push(other),
            }
        } else {
            match c {
                '"' => quoted = true,
                ',' => row.push(std::mem::take(&mut field)),
                '\r' => {
                    assert_eq!(chars.next(), Some('\n'), "a CR without its LF");
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                }
                '\n' => panic!("a bare LF outside quotes"),
                other => field.push(other),
            }
        }
    }
    assert!(!quoted, "an open quote at the end");
    assert!(field.is_empty() && row.is_empty(), "no CR LF at the end");
    rows
}

/// The rows of a CSV as maps from the header's names.
fn csv_rows(path: &Path) -> Vec<std::collections::HashMap<String, String>> {
    let text = std::fs::read_to_string(path).unwrap();
    assert_eq!(text.lines().next().unwrap(), CSV_HEADER);
    let rows = parse_csv(&text);
    let header = rows[0].clone();
    assert_eq!(header.len(), 25);
    rows[1..]
        .iter()
        .map(|row| {
            assert_eq!(row.len(), 25, "{row:?}");
            header.iter().cloned().zip(row.iter().cloned()).collect()
        })
        .collect()
}

fn is_utc(text: &str) -> bool {
    // ^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$
    let pattern = "dddd-dd-ddTdd:dd:ddZ";
    text.len() == pattern.len()
        && text.chars().zip(pattern.chars()).all(|(c, p)| match p {
            'd' => c.is_ascii_digit(),
            other => c == other,
        })
}

#[test]
fn the_csv_has_one_row_per_stretch() {
    let m = made();
    let (_dir, sessions) = sessions("log-csv");
    let written = export_csv(&sessions, None).unwrap();
    assert_eq!(written.rows, 4);
    assert_eq!(written.file_name, "open-eno-work-log.csv");
    assert_eq!(
        Path::new(&written.path),
        sessions.join("open-eno-work-log.csv")
    );
    assert_eq!(CSV_HEADER.split(',').count(), 25);
    let rows = csv_rows(Path::new(&written.path));
    assert_eq!(rows.len(), 4);
    let number = |row: &std::collections::HashMap<String, String>, key: &str| -> f64 {
        row[key]
            .parse()
            .unwrap_or_else(|_| panic!("{key}: {:?}", row[key]))
    };
    for row in &rows {
        assert!(
            is_utc(&row["session_start_utc"]),
            "{}",
            row["session_start_utc"]
        );
        assert!(
            is_utc(&row["stretch_start_utc"]),
            "{}",
            row["stretch_start_utc"]
        );
        assert_eq!(row["finished"], "true");
        for key in ["start_s", "end_s", "duration_s"] {
            let text = &row[key];
            let decimals = text.split('.').nth(1).map_or(0, str::len);
            assert!(decimals <= 3, "{key}: {text}");
        }
    }
    // Oldest session first: A's two rows, B's, C's.
    let ids: Vec<&str> = rows.iter().map(|r| r["session_id"].as_str()).collect();
    assert_eq!(
        ids,
        [m.a.as_str(), m.a.as_str(), m.b.as_str(), m.c.as_str()]
    );

    let a = &rows[..2];
    assert_eq!(
        (a[0]["task"].as_str(), a[1]["task"].as_str()),
        ("write", "read")
    );
    assert_eq!(a[0]["kind"], "focus");
    assert_eq!(
        number(&a[0], "duration_s") + number(&a[1], "duration_s"),
        160.0
    );
    assert_eq!(number(&a[0], "start_s"), 0.0);
    assert_eq!(number(&a[0], "end_s"), number(&a[1], "start_s"));
    assert_eq!(number(&a[1], "end_s"), 160.0);
    assert_eq!(
        number(&a[0], "own_focused_s") + number(&a[1], "own_focused_s"),
        44.0
    );
    let app = m.a_summary.seconds.app;
    for (key, total) in [
        ("focused_s", app.focused),
        ("calm_s", app.calm),
        ("neither_s", app.neither),
        ("no_reading_s", app.no_reading),
        ("unassigned_s", app.unassigned),
    ] {
        assert_eq!(
            number(&a[0], key) + number(&a[1], key),
            total as f64,
            "{key}"
        );
    }
    assert_eq!(number(&a[0], "own_baseline_s"), 60.0);
    assert_eq!(a[1]["start_part"], "1");
    assert_eq!(a[0]["end_sample"], a[1]["start_sample"]);
    assert_eq!(a[1]["end_sample"], "40000");

    let b = &rows[2];
    assert_eq!(
        (b["start_part"].as_str(), b["end_part"].as_str()),
        ("1", "2")
    );
    assert_eq!(b["end_sample"], "2500");
    assert_eq!(b["own_no_reading_s"], "31");
    assert_eq!(b["task"], "");

    let c = &rows[3];
    assert_eq!(c["task"], "");
    assert_eq!(c["kind"], "record_only");
    assert_eq!(c["own_no_index_s"], "39");
    assert_eq!(c["unassigned_s"], "39");
    assert_eq!(c["duration_s"], "39.984");

    // Exported again, the file is replaced and is not itself taken for a session.
    let again = export_csv(&sessions, None).unwrap();
    assert_eq!(again.rows, 4);
    // To a path that was given.
    let elsewhere = sessions.parent().unwrap().join("my export.csv");
    let written = export_csv(&sessions, Some(&elsewhere)).unwrap();
    assert_eq!(written.file_name, "my export.csv");
    assert_eq!(csv_rows(&elsewhere).len(), 4);
    // An unfinished session's open stretch has no end place.
    let path = sessions.join(&m.c).join("session.json");
    let mut json: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    json["finished"] = false.into();
    json["tasks"][0]["end"] = Value::Null;
    json["tasks"][0]["end_s"] = Value::Null;
    std::fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
    export_csv(&sessions, None).unwrap();
    let rows = csv_rows(&sessions.join("open-eno-work-log.csv"));
    let c = &rows[3];
    assert_eq!(c["finished"], "false");
    assert_eq!((c["end_part"].as_str(), c["end_sample"].as_str()), ("", ""));
    assert_eq!(c["end_s"], "39");
}

#[test]
fn a_label_with_a_comma_and_a_quote_survives_the_csv() {
    let dir = TempDir::new("log-csv-quote");
    let worn = dir.join("worn");
    recording(&worn, &fixture("worn_cues_40s.bin"));
    let sessions = dir.join("sessions");
    let s = run(
        link(vec![worn], 0.0),
        args_with_task(SessionKind::Focus, "a, \"b\""),
        &sessions,
    );
    s.engine.wait();
    let written = export_csv(&sessions, None).unwrap();
    assert_eq!(written.rows, 1);
    let text = std::fs::read_to_string(&written.path).unwrap();
    assert!(text.contains("\"a, \"\"b\"\"\""), "{text}");
    let rows = csv_rows(Path::new(&written.path));
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["task"], "a, \"b\"");
    assert!(text.ends_with("\r\n"));
    assert_eq!(text.matches("\r\n").count(), 2);
}
