//! The Log built from session folders, reading one session whole, and the CSV export.

mod support;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use open_eno::analysis::state::SessionKind;
use open_eno_app::engine::SessionSummary;
use open_eno_app::log::{
    check_id, csv_seconds, csv_text, export_csv, read, scan, CSV_HEADER, MAX_LINES, MAX_LINE_BYTES,
    MAX_SESSION_S, MAX_TASKS,
};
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

/// Change the session file of `folder` as JSON.
fn edit(folder: &Path, change: impl FnOnce(&mut Value)) {
    let path = folder.join("session.json");
    let mut json: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    change(&mut json);
    std::fs::write(&path, serde_json::to_string_pretty(&json).unwrap()).unwrap();
}

/// A copy of session C under `name`, changed by `change`.
fn copy_of_c(sessions: &Path, name: &str, change: impl FnOnce(&mut Value)) -> PathBuf {
    let folder = sessions.join(name);
    copy_tree(&sessions.join(&made().c), &folder);
    edit(&folder, change);
    folder
}

#[test]
fn text_a_spreadsheet_would_run_is_neutralised_in_the_csv() {
    // The rule itself. A text field is always in quotes. Tabs, carriage returns and line
    // feeds in it become spaces. Then a single quote goes in front of =, +, -, @ (and their
    // full-width forms) where one is the first character that is not a space of the text,
    // or of a piece of it after a comma or a semicolon. Numbers the app formats are not
    // text and stay numbers.
    let q = |inside: &str| format!("\"{inside}\"");
    assert_eq!(csv_text("=1+1"), q("'=1+1"));
    assert_eq!(csv_text("+1"), q("'+1"));
    assert_eq!(csv_text("-x"), q("'-x"));
    assert_eq!(csv_text("-3.2"), q("'-3.2"));
    assert_eq!(csv_text("@a"), q("'@a"));
    assert_eq!(csv_text("\tq"), q(" q"));
    assert_eq!(csv_text("\rq"), q(" q"));
    assert_eq!(csv_text("\t=q"), q(" '=q"));
    assert_eq!(csv_text("write"), q("write"));
    assert_eq!(csv_text("a=b"), q("a=b"));
    assert_eq!(csv_text(""), q(""));
    assert_eq!(csv_text("=a,\"b\""), q("'=a,\"\"b\"\""));
    assert_eq!(csv_text("x;=1+1"), q("x;'=1+1"));
    assert_eq!(csv_text("x; =1+1"), q("x; '=1+1"));
    assert_eq!(csv_text("x,+1"), q("x,'+1"));
    assert_eq!(csv_text("a, -b;@c"), q("a, '-b;'@c"));
    // The tab is gone, so nothing can split the text there: the = is inside a word run.
    assert_eq!(csv_text("x\t=1+1"), q("x =1+1"));
    assert_eq!(csv_text("\n=1+1"), q(" '=1+1"));
    assert_eq!(csv_text("a\r\n=1+1"), q("a  =1+1"));
    assert_eq!(csv_text("\u{FF1D}1+1"), q("'\u{FF1D}1+1"));
    assert_eq!(csv_text("x;\u{FF0B}1"), q("x;'\u{FF0B}1"));
    assert_eq!(csv_text("\u{FF0D}1"), q("'\u{FF0D}1"));
    assert_eq!(csv_text("\u{FF20}a"), q("'\u{FF20}a"));
    // A double quote and any white space are looked through when finding the start of a
    // piece; control characters become spaces first.
    assert_eq!(csv_text("x;\"=1+1;"), q("x;\"\"'=1+1;"));
    assert_eq!(csv_text("\"=1+1"), q("\"\"'=1+1"));
    assert_eq!(csv_text("x,\"\"@a"), q("x,\"\"\"\"'@a"));
    assert_eq!(csv_text("\u{1}=1"), q(" '=1"));
    assert_eq!(csv_text("\u{A0}=1"), q("\u{A0}'=1"));
    assert_eq!(csv_text("\u{2003}\" \"-1"), q("\u{2003}\"\" \"\"'-1"));
    assert_eq!(csv_text("a\u{7F}b"), q("a b"));
    // A hyphen inside a word is not at the start of anything: the label stays as typed.
    assert_eq!(csv_text("deep-work"), q("deep-work"));
    assert_eq!(
        csv_text("e-mail, then deep-work"),
        q("e-mail, then deep-work")
    );
    assert_eq!(csv_seconds(-3.2), "-3.2");
    assert_eq!(csv_seconds(39.984), "39.984");
    assert_eq!(csv_seconds(160.0), "160");

    // Through the export, from session files as another person might have made them.
    let m = made();
    let (_dir, sessions) = sessions("log-formula");
    std::fs::remove_dir_all(sessions.join(&m.a)).unwrap();
    std::fs::remove_dir_all(sessions.join(&m.b)).unwrap();
    // Each label and what the file must give back for it.
    let labels = [
        (
            "=HYPERLINK(\"http://example.invalid\",\"x\")",
            "'=HYPERLINK(\"http://example.invalid\",\"x\")",
        ),
        ("+1", "'+1"),
        ("-x", "'-x"),
        ("@a", "'@a"),
        ("\tq", " q"),
        ("\r=q", " '=q"),
        ("x;=1+1", "x;'=1+1"),
        ("x\t=1+1", "x =1+1"),
        ("\n=1+1", " '=1+1"),
        ("\u{FF1D}1+1", "'\u{FF1D}1+1"),
        ("deep-work", "deep-work"),
    ];
    for (n, (label, _)) in labels.iter().enumerate() {
        copy_of_c(&sessions, &format!("copy-{n:02}"), |json| {
            json["tasks"][0]["label"] = (*label).into();
            // Later than C, in the order of the labels.
            json["started_unix"] = (json["started_unix"].as_f64().unwrap() + 1.0 + n as f64).into();
        });
    }
    copy_of_c(&sessions, "=cmd|x", |json| {
        json["started_unix"] = (json["started_unix"].as_f64().unwrap() + 60.0).into();
    });
    let written = export_csv(&sessions, None).unwrap();
    assert_eq!(written.rows, labels.len() + 2);
    let rows = csv_rows(Path::new(&written.path));
    assert_eq!(rows[0]["task"], "");
    for (n, (_, safe)) in labels.iter().enumerate() {
        assert_eq!(rows[n + 1]["task"], *safe);
        assert_eq!(rows[n + 1]["session_id"], format!("copy-{n:02}"));
    }
    assert_eq!(rows[labels.len() + 1]["session_id"], "'=cmd|x");
    // Every text field is in quotes in the file itself, and no line holds a tab.
    let text = std::fs::read_to_string(&written.path).unwrap();
    for line in text.split("\r\n").skip(1).filter(|l| !l.is_empty()) {
        assert!(line.starts_with('"'), "{line}");
        assert!(!line.contains('\t'), "{line}");
        // session_id, kind, finished, session_start_utc, task: the task's quotes follow
        // the fourth comma outside quotes.
        assert!(line.contains("Z,\""), "{line}");
    }
    // No field of the file begins with a character a spreadsheet acts on, except a number.
    for row in &rows {
        for (key, value) in row {
            let risky = value.starts_with(['=', '+', '-', '@', '\t', '\r']);
            assert!(!risky || value.parse::<f64>().is_ok(), "{key}: {value:?}");
        }
        assert_eq!(row["duration_s"], "39.984");
    }
}

/// The folders `scan` skipped, in name order.
fn skipped_names(sessions: &Path) -> Vec<String> {
    let mut names: Vec<String> = scan(sessions)
        .unwrap()
        .skipped
        .into_iter()
        .map(|s| {
            assert!(
                s.reason.ends_with('.') && s.reason.len() > 20,
                "{}",
                s.reason
            );
            assert!(
                !s.reason.contains(std::env::temp_dir().to_str().unwrap()),
                "{}",
                s.reason
            );
            assert!(!s.reason.contains("  "), "{}", s.reason);
            s.folder
        })
        .collect();
    names.sort();
    names
}

#[test]
fn a_session_file_with_impossible_numbers_is_skipped_quickly() {
    let m = made();
    let (_dir, sessions) = sessions("log-numbers");
    let began = std::time::Instant::now();
    let mut expected = Vec::new();
    let mut bad = |name: &str, change: &dyn Fn(&mut Value)| -> PathBuf {
        expected.push(name.to_string());
        copy_of_c(&sessions, name, change)
    };
    bad("length-1e18", &|j| j["actual_s"] = 1e18.into());
    bad("length-negative", &|j| j["actual_s"] = (-4.0).into());
    bad("length-over-limit", &|j| {
        j["actual_s"] = (MAX_SESSION_S + 1.0).into()
    });
    bad("started-1e300", &|j| j["started_unix"] = 1e300.into());
    bad("started-negative", &|j| j["started_unix"] = (-1.0).into());
    bad("part-at-the-end-of-u64", &|j| {
        j["finished"] = false.into();
        j["parts"][0]["first_session_sample"] = (u64::MAX - 5).into();
    });
    bad("part-samples-huge", &|j| {
        j["parts"][0]["samples"] = u64::MAX.into()
    });
    bad("part-lost-huge", &|j| {
        j["parts"][0]["lost"] = (u64::MAX / 2).into()
    });
    bad("part-gap-negative", &|j| {
        j["parts"][0]["gap_before_s"] = (-1.0).into()
    });
    bad("task-start-negative", &|j| {
        j["tasks"][0]["start_s"] = (-3.2).into()
    });
    bad("task-end-1e18", &|j| j["tasks"][0]["end_s"] = 1e18.into());
    bad("task-ends-before-it-starts", &|j| {
        j["tasks"][0]["start_s"] = 20.0.into();
        j["tasks"][0]["end_s"] = 10.0.into();
    });
    bad("too-many-tasks", &|j| {
        let task = j["tasks"][0].clone();
        j["tasks"] = Value::Array(vec![task; MAX_TASKS + 1]);
    });
    bad("tasks-out-of-order", &|j| {
        let mut later = j["tasks"][0].clone();
        later["start_s"] = 30.0.into();
        let first = j["tasks"][0].clone();
        j["tasks"] = Value::Array(vec![later, first]);
    });
    bad("too-many-parts", &|j| {
        let part = j["parts"][0].clone();
        j["parts"] = Value::Array(vec![part; 2000]);
    });
    // NaN is not JSON: the file is not a session file.
    let folder = bad("length-nan", &|_| {});
    let path = folder.join("session.json");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"actual_s\": 39.984"));
    std::fs::write(
        &path,
        text.replace("\"actual_s\": 39.984", "\"actual_s\": NaN"),
    )
    .unwrap();
    // The lines.
    let with_lines = |folder: &Path, change: &dyn Fn(&mut Vec<Value>)| {
        let path = folder.join("metrics.jsonl");
        let mut lines: Vec<Value> = std::fs::read_to_string(&path)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        change(&mut lines);
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        std::fs::write(&path, text).unwrap();
    };
    let folder = bad("line-second-huge", &|_| {});
    with_lines(&folder, &|l| {
        l[38]["second"] = 1_000_000_000_000_000_000u64.into()
    });
    let folder = bad("line-second-huge-unfinished", &|j| {
        j["finished"] = false.into()
    });
    with_lines(&folder, &|l| l[38]["second"] = u64::MAX.into());
    let folder = bad("line-second-zero", &|_| {});
    with_lines(&folder, &|l| l[0]["second"] = 0.into());
    let folder = bad("line-seconds-go-back", &|_| {});
    with_lines(&folder, &|l| l[20]["second"] = 5.into());
    let folder = bad("line-second-not-a-number", &|_| {});
    with_lines(&folder, &|l| l[3]["second"] = "four".into());
    let folder = bad("line-not-an-object", &|_| {});
    with_lines(&folder, &|l| l[3] = Value::Array(vec![]));
    // The recording's own metadata, used when the session file has no counts.
    let folder = bad("meta-samples-huge", &|j| {
        j["parts"][0]["samples"] = Value::Null;
        j["parts"][0]["lost"] = Value::Null;
    });
    let meta = folder.join("part-01/meta.json");
    let mut json: Value = serde_json::from_str(&std::fs::read_to_string(&meta).unwrap()).unwrap();
    json["samples"] = 1_000_000_000_000_000_000u64.into();
    std::fs::write(&meta, json.to_string()).unwrap();
    // Files larger than the Log reads.
    let folder = bad("session-file-too-large", &|_| {});
    let path = folder.join("session.json");
    let mut text = std::fs::read_to_string(&path).unwrap();
    text.push_str(&" ".repeat(5 * 1024 * 1024));
    std::fs::write(&path, text).unwrap();
    let folder = bad("markers-too-large", &|_| {});
    let path = folder.join("part-01/markers.jsonl");
    let mut text = std::fs::read_to_string(&path).unwrap();
    text.push_str(&"\n".repeat(5 * 1024 * 1024));
    std::fs::write(&path, text).unwrap();

    let made_in = began.elapsed();
    let began = std::time::Instant::now();
    let list = scan(&sessions).unwrap();
    let mut ids: Vec<&str> = list.sessions.iter().map(|s| s.id.as_str()).collect();
    ids.sort();
    let mut real = vec![
        m.a.as_str(),
        m.b.as_str(),
        m.c.as_str(),
        "markers-too-large",
    ];
    real.sort();
    // (The markers are read only when a session is read whole: its entry is listed.)
    assert_eq!(ids, real);
    expected.retain(|name| name != "markers-too-large");
    expected.sort();
    assert_eq!(skipped_names(&sessions), expected);
    for name in &expected {
        let why = read(&sessions, name)
            .err()
            .unwrap_or_else(|| panic!("{name} was read"));
        assert!(why.ends_with('.'), "{why}");
    }
    let why = read(&sessions, "markers-too-large").err().unwrap();
    assert!(why.ends_with('.'), "{why}");
    assert_eq!(export_csv(&sessions, None).unwrap().rows, 4 + 1);
    let took = began.elapsed();
    assert!(
        took < std::time::Duration::from_secs(10),
        "{took:?} (the folders took {made_in:?} to make)"
    );
    // The limit itself is in range: a session of exactly that length is listed.
    copy_of_c(&sessions, "at-the-limit", |j| {
        j["actual_s"] = MAX_SESSION_S.into();
        j["seconds"] = Value::Null;
        j["finished"] = false.into();
        j["parts"][0]["first_session_sample"] = ((MAX_SESSION_S as u64) * 250).into();
    });
    let began = std::time::Instant::now();
    let list = scan(&sessions).unwrap();
    let entry = list
        .sessions
        .iter()
        .find(|s| s.id == "at-the-limit")
        .unwrap();
    assert_eq!(entry.actual_s, MAX_SESSION_S);
    assert_eq!(entry.seconds.gap_without_lines, MAX_SESSION_S as u64 - 39);
    assert!(began.elapsed() < std::time::Duration::from_secs(10));
}

#[cfg(unix)]
#[test]
fn a_part_name_that_leads_elsewhere_is_refused() {
    use std::os::unix::fs::symlink;
    let m = made();
    let (dir, sessions) = sessions("log-part-names");
    // A whole session outside the sessions folder, which nothing may read.
    let outside = dir.join("outside");
    copy_tree(&sessions.join(&m.a), &outside);
    let outside_part = outside.join("part-01");
    let mut expected = Vec::new();
    let mut bad = |name: &str, dir_name: &str| -> PathBuf {
        expected.push(name.to_string());
        let dir_name = dir_name.to_string();
        copy_of_c(&sessions, name, move |j| {
            j["parts"][0]["dir"] = dir_name.into()
        })
    };
    bad("dir-up", "..");
    // `../<a real session>/part-01` exists, and so does `../x`.
    bad("dir-up-and-over", &format!("../{}/part-01", m.a));
    std::fs::create_dir_all(sessions.join("x")).unwrap();
    bad("dir-up-x", "../x");
    bad("dir-absolute", outside_part.to_str().unwrap());
    bad("dir-down-and-up", "part-01/../..");
    bad("dir-in-and-out", "part-01/../part-01");
    bad("dir-other-name", "part-02");
    bad("dir-empty", "");
    bad("dir-dot", ".");
    // The right name, as a link to a part folder outside.
    let folder = bad("part-is-a-link", "part-01");
    std::fs::remove_dir_all(folder.join("part-01")).unwrap();
    symlink(&outside_part, folder.join("part-01")).unwrap();
    // Files that are links to files outside.
    let folder = bad("session-file-is-a-link", "part-01");
    std::fs::remove_file(folder.join("session.json")).unwrap();
    symlink(outside.join("session.json"), folder.join("session.json")).unwrap();
    let folder = bad("lines-are-a-link", "part-01");
    std::fs::remove_file(folder.join("metrics.jsonl")).unwrap();
    symlink(outside.join("metrics.jsonl"), folder.join("metrics.jsonl")).unwrap();
    let folder = bad("meta-is-a-link", "part-01");
    edit(&folder, |j| {
        j["parts"][0]["samples"] = Value::Null;
        j["parts"][0]["lost"] = Value::Null;
    });
    std::fs::remove_file(folder.join("part-01/meta.json")).unwrap();
    symlink(
        outside_part.join("meta.json"),
        folder.join("part-01/meta.json"),
    )
    .unwrap();
    // A session folder that is itself a link to the session outside.
    expected.push("folder-is-a-link".to_string());
    symlink(&outside, sessions.join("folder-is-a-link")).unwrap();

    expected.sort();
    assert_eq!(skipped_names(&sessions), expected);
    let list = scan(&sessions).unwrap();
    assert_eq!(list.sessions.len(), 3);
    for name in &expected {
        let why = read(&sessions, name)
            .err()
            .unwrap_or_else(|| panic!("{name} was read"));
        assert!(why.ends_with('.'), "{why}");
        assert!(!why.contains(dir.to_str().unwrap()), "{why}");
    }
    assert_eq!(export_csv(&sessions, None).unwrap().rows, 4);

    // Markers that are a link are not read: the session is listed, and reading it whole is
    // refused rather than giving the markers of the session outside.
    let folder = copy_of_c(&sessions, "markers-are-a-link", |_| {});
    std::fs::remove_file(folder.join("part-01/markers.jsonl")).unwrap();
    symlink(
        outside_part.join("markers.jsonl"),
        folder.join("part-01/markers.jsonl"),
    )
    .unwrap();
    assert!(scan(&sessions)
        .unwrap()
        .sessions
        .iter()
        .any(|s| s.id == "markers-are-a-link"));
    let why = read(&sessions, "markers-are-a-link").err().unwrap();
    assert!(
        why.ends_with('.') && !why.contains(dir.to_str().unwrap()),
        "{why}"
    );
}

/// Write `metrics.jsonl` of `folder` as `text`.
fn write_lines(folder: &Path, text: &str) {
    std::fs::write(folder.join("metrics.jsonl"), text).unwrap();
}

/// The lines the engine wrote for session C, as text.
fn real_lines() -> Vec<String> {
    let m = made();
    std::fs::read_to_string(m.dir.join("sessions").join(&m.c).join("metrics.jsonl"))
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

/// The engine's line of second 1 of session C with its second set to `second`: a real line
/// of the analysis, and a short one.
fn real_line(second: u64) -> String {
    let mut line: Value = serde_json::from_str(&real_lines()[0]).unwrap();
    line["second"] = second.into();
    line.to_string()
}

#[test]
fn the_lines_the_engine_writes_are_well_inside_the_line_limit() {
    let m = made();
    let mut longest = 0;
    for id in [&m.a, &m.b, &m.c] {
        let text =
            std::fs::read_to_string(m.dir.join("sessions").join(id).join("metrics.jsonl")).unwrap();
        longest = longest.max(text.lines().map(str::len).max().unwrap());
    }
    println!("the longest line of the three sessions: {longest} bytes");
    assert!(longest > 1000, "{longest}");
    assert!(longest * 3 <= MAX_LINE_BYTES, "{longest}");
}

#[test]
fn lines_are_read_one_at_a_time_within_limits() {
    let (_dir, sessions) = sessions("log-lines");
    let unfinished = |j: &mut Value| j["finished"] = false.into();
    // One line longer than any the app writes: 200 MB of it would be refused the same way,
    // after the same number of bytes read.
    let folder = copy_of_c(&sessions, "line-too-long", |_| {});
    let line = real_line(1);
    let long = format!("{line}{}\n{}\n", " ".repeat(MAX_LINE_BYTES), real_line(2));
    write_lines(&folder, &long);
    // A line exactly at the limit is read.
    let folder = copy_of_c(&sessions, "line-at-the-limit", unfinished);
    let padded = format!("{line}{}", " ".repeat(MAX_LINE_BYTES - line.len()));
    assert_eq!(padded.len(), MAX_LINE_BYTES);
    write_lines(&folder, &format!("{padded}\n{}\n", real_line(2)));
    // More lines than the Log reads.
    let folder = copy_of_c(&sessions, "too-many-lines", |_| {});
    let mut many = String::new();
    for second in 1..=MAX_LINES as u64 + 1 {
        many.push_str(&real_line(1).replacen("\"second\":1,", &format!("\"second\":{second},"), 1));
        many.push('\n');
    }
    assert!(many.starts_with(&format!("{}\n{}\n", real_line(1), real_line(2))));
    write_lines(&folder, &many);
    // Seconds that do not rise.
    let folder = copy_of_c(&sessions, "seconds-repeat", |_| {});
    write_lines(
        &folder,
        &format!("{}\n{}\n{}\n", real_line(1), real_line(2), real_line(2)),
    );
    // A line that is not JSON with lines after it (the last line alone may be cut short).
    let folder = copy_of_c(&sessions, "line-broken-in-the-middle", |_| {});
    write_lines(
        &folder,
        &format!("{}\n{{\"seco\n{}\n", real_line(1), real_line(3)),
    );
    let folder = copy_of_c(&sessions, "last-line-cut-short", unfinished);
    write_lines(
        &folder,
        &format!("{}\n{}\n{{\"seco", real_line(1), real_line(2)),
    );

    // Lines that are JSON but not what the analysis writes. Each is the last line of its
    // file, where only a line cut short is forgiven.
    let with = |change: &dyn Fn(&mut Value)| -> String {
        // Line 12 of session C has app-style values.
        let mut line: Value = serde_json::from_str(&real_lines()[11]).unwrap();
        assert!(line["app"].is_object());
        line["second"] = 2.into();
        change(&mut line);
        let text = line.to_string();
        assert!(text.len() <= MAX_LINE_BYTES, "{}", text.len());
        format!("{}\n{text}\n", real_line(1))
    };
    let folder = copy_of_c(&sessions, "unknown-key-nested-deep", |_| {});
    write_lines(
        &folder,
        &with(&|line| {
            let mut nest = Value::Null;
            for _ in 0..100 {
                nest = serde_json::json!({ "a": nest });
            }
            line["extra"] = nest;
        }),
    );
    let folder = copy_of_c(&sessions, "unknown-key-long-text", |_| {});
    write_lines(
        &folder,
        &with(&|line| line["note"] = "x".repeat(7 * 1024).into()),
    );
    let folder = copy_of_c(&sessions, "unknown-key-inside-a-known-one", |_| {});
    write_lines(&folder, &with(&|line| line["app"]["extra"] = 1.into()));
    let folder = copy_of_c(&sessions, "array-for-a-number", |_| {});
    write_lines(
        &folder,
        &with(&|line| line["usable_fraction"] = Value::Array(vec![1.into(); 2000])),
    );
    let folder = copy_of_c(&sessions, "a-key-missing", |_| {});
    write_lines(
        &folder,
        &with(&|line| {
            line.as_object_mut().unwrap().remove("usable_fraction");
        }),
    );
    let folder = copy_of_c(&sessions, "a-key-twice", |_| {});
    let twice = with(&|_| {}).replacen("\"second\":2,", "\"second\":2,\"second\":2,", 1);
    assert!(twice.contains("\"second\":2,\"second\":2,"));
    write_lines(&folder, &twice);

    let began = std::time::Instant::now();
    let list = scan(&sessions).unwrap();
    let took = began.elapsed();
    assert!(took < std::time::Duration::from_secs(30), "{took:?}");
    let reason = |name: &str| -> String {
        list.skipped
            .iter()
            .find(|s| s.folder == name)
            .unwrap_or_else(|| panic!("{name} was not skipped: {:?}", list.skipped))
            .reason
            .clone()
    };
    let says = |name: &str, words: &str| {
        let why = reason(name);
        assert!(why.contains(words), "{name}: {why}");
        assert!(why.ends_with('.') && why.len() < 300, "{name}: {why}");
    };
    says("line-too-long", "a line longer than");
    says("too-many-lines", "more lines than");
    says("seconds-repeat", "line 3");
    says("seconds-repeat", "not in order");
    says("line-broken-in-the-middle", "line 2");
    says(
        "unknown-key-nested-deep",
        "line 2 holds something that is not part of a line",
    );
    says(
        "unknown-key-long-text",
        "line 2 holds something that is not part of a line",
    );
    says(
        "unknown-key-inside-a-known-one",
        "line 2 holds something that is not part of a line",
    );
    says("array-for-a-number", "line 2 is not a line of the analysis");
    says("a-key-missing", "line 2 is not a line of the analysis");
    says("a-key-twice", "line 2 is not a line of the analysis");
    assert_eq!(list.skipped.len(), 10);
    let entry = |name: &str| list.sessions.iter().find(|s| s.id == name).unwrap();
    assert_eq!(entry("line-at-the-limit").actual_s, 2.0);
    assert_eq!(entry("last-line-cut-short").actual_s, 2.0);
    assert_eq!(
        read(&sessions, "last-line-cut-short")
            .unwrap()
            .metrics
            .len(),
        2
    );
    assert!(read(&sessions, "line-too-long").is_err());
}

/// The characters a spreadsheet may take as the start of a formula.
const TRIGGERS: [char; 8] = [
    '=', '+', '-', '@', '\u{FF1D}', '\u{FF0B}', '\u{FF0D}', '\u{FF20}',
];

#[test]
fn no_piece_of_a_text_field_begins_as_a_formula() {
    // A few thousand strings from the characters that matter, by a fixed rule.
    let alphabet: Vec<char> = "=+-@\u{FF1D}\u{FF0B}\u{FF0D}\u{FF20}\"',; \t\r\na1"
        .chars()
        .collect();
    let mut state: u64 = 20_261_219;
    let mut next = |below: usize| -> usize {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((state >> 33) as usize) % below
    };
    let mut strings = Vec::new();
    for _ in 0..5000 {
        let len = next(15);
        strings.push(
            (0..len)
                .map(|_| alphabet[next(alphabet.len())])
                .collect::<String>(),
        );
    }
    let mut text = String::new();
    for s in &strings {
        text.push_str(&csv_text(s));
        text.push_str(",1\r\n");
    }
    let rows = parse_csv(&text);
    assert_eq!(rows.len(), strings.len());
    let mut neutralised = 0;
    for (row, original) in rows.iter().zip(&strings) {
        assert_eq!(row.len(), 2, "{original:?}");
        assert_eq!(row[1], "1");
        let field = &row[0];
        assert!(
            !field.contains(['\t', '\r', '\n']),
            "{original:?} -> {field:?}"
        );
        for piece in field.split([',', ';']) {
            let bare = piece.trim_start_matches(|c: char| c.is_whitespace() || c == '"');
            assert!(
                !bare.starts_with(TRIGGERS),
                "{original:?} -> {field:?}: the piece {piece:?}"
            );
        }
        // Nothing but quotes for the triggers and spaces for the control characters.
        let spaced: String = original
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        assert_eq!(
            field.replace('\'', ""),
            spaced.replace('\'', ""),
            "{original:?}"
        );
        neutralised += usize::from(*field != spaced);
    }
    assert!(neutralised > 1000, "{neutralised}");
}

#[cfg(unix)]
#[test]
fn the_csv_is_not_written_through_a_link() {
    let (dir, sessions) = sessions("log-csv-link");
    let target = dir.join("someone-elses.csv");
    std::fs::write(&target, "untouched").unwrap();
    // The default place.
    std::os::unix::fs::symlink(&target, sessions.join("open-eno-work-log.csv")).unwrap();
    let why = export_csv(&sessions, None).unwrap_err();
    assert!(
        why.ends_with('.') && why.contains("open-eno-work-log.csv"),
        "{why}"
    );
    assert!(!why.contains(dir.to_str().unwrap()), "{why}");
    // A place that was given.
    let link = dir.join("given.csv");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    assert!(export_csv(&sessions, Some(&link)).is_err());
    // A folder of that name.
    let folder = dir.join("folder.csv");
    std::fs::create_dir(&folder).unwrap();
    assert!(export_csv(&sessions, Some(&folder)).is_err());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "untouched");
    // A link under the name the file is first written as, beside a plain place.
    let beside = dir.join("beside.csv");
    std::os::unix::fs::symlink(&target, dir.join("beside.csv.tmp")).unwrap();
    assert_eq!(export_csv(&sessions, Some(&beside)).unwrap().rows, 4);
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "untouched");
    assert!(std::fs::read_to_string(&beside)
        .unwrap()
        .starts_with(CSV_HEADER));
    // A plain file that is already there is replaced.
    let plain = dir.join("plain.csv");
    std::fs::write(&plain, "old").unwrap();
    assert_eq!(export_csv(&sessions, Some(&plain)).unwrap().rows, 4);
    assert!(std::fs::read_to_string(&plain)
        .unwrap()
        .starts_with(CSV_HEADER));
}

#[test]
fn jumps_are_checked_and_a_part_without_a_recording_is_not_looked_for() {
    let (_dir, sessions) = sessions("log-jumps");
    // A jump in order and in range is read.
    copy_of_c(&sessions, "good-jump", |j| {
        j["parts"][0]["jumps"] = serde_json::json!([
            { "sample": 100, "session_sample": 5000, "baseline_end_s": null }
        ]);
    });
    let mut expected = Vec::new();
    let mut bad = |name: &str, jumps: Value| {
        expected.push(name.to_string());
        copy_of_c(&sessions, name, move |j| j["parts"][0]["jumps"] = jumps);
    };
    let jump = |sample: u64, session_sample: u64| serde_json::json!({ "sample": sample, "session_sample": session_sample, "baseline_end_s": null });
    bad(
        "jump-backwards",
        serde_json::json!([jump(200, 9000), jump(100, 9500)]),
    );
    bad(
        "jump-back-in-time",
        serde_json::json!([jump(100, 9000), jump(200, 8000)]),
    );
    bad("jump-huge", serde_json::json!([jump(100, u64::MAX)]));
    bad("jump-huge-sample", serde_json::json!([jump(u64::MAX, 100)]));
    bad(
        "jumps-too-many",
        Value::Array((0..1001u64).map(|n| jump(n, n)).collect()),
    );
    // A part that says it has no recording: its folder is not looked for, whatever has its
    // name, and the session is listed.
    let folder = copy_of_c(&sessions, "unrecorded", |j| {
        j["parts"][0]["recorded"] = false.into();
        j["save_error"] = "The recording in part-01 could not be started:\n x.".into();
        j["note"] = "n".repeat(5000).into();
    });
    std::fs::remove_dir_all(folder.join("part-01")).unwrap();
    std::os::unix::fs::symlink("/", folder.join("part-01")).unwrap();
    expected.sort();
    assert_eq!(skipped_names(&sessions), expected);
    let list = scan(&sessions).unwrap();
    let entry = list.sessions.iter().find(|s| s.id == "unrecorded").unwrap();
    // The sentences of the file are passed on without control characters and cut short.
    assert_eq!(
        entry.save_error.as_deref(),
        Some("The recording in part-01 could not be started:  x.")
    );
    assert_eq!(entry.note.as_ref().unwrap().chars().count(), 500);
    assert!(read(&sessions, "unrecorded").unwrap().markers.is_empty());
    assert!(list.sessions.iter().any(|s| s.id == "good-jump"));
}

#[test]
fn the_parts_of_one_session_share_one_budget() {
    let (_dir, sessions) = sessions("log-budget");
    // Seven parts, each with 3 MB of markers: each file is within the limit for one file,
    // and together they are 21 MB, more than the 16 MB read of one session.
    let folder = copy_of_c(&sessions, "many-markers", |j| {
        let part = j["parts"][0].clone();
        let parts: Vec<Value> = (1..=7u32)
            .map(|n| {
                let mut p = part.clone();
                p["dir"] = format!("part-{n:02}").into();
                p
            })
            .collect();
        j["parts"] = parts.into();
    });
    // One marker and lines that are none (which the Log leaves out), so that the bytes and
    // not the number of markers are what is too much.
    let line = "{\"label\":\"marker: x\",\"sample\":1,\"unix_time\":1.0}\n";
    let other = format!("{}\n", "x".repeat(999));
    let markers = format!("{line}{}", other.repeat(3000));
    for n in 1..=7u32 {
        let part = folder.join(format!("part-{n:02}"));
        if n > 1 {
            copy_tree(&folder.join("part-01"), &part);
        }
        std::fs::write(part.join("markers.jsonl"), &markers).unwrap();
    }
    // Listing does not read markers; reading the session whole stops at the budget.
    assert!(skipped_names(&sessions).is_empty());
    let began = std::time::Instant::now();
    let why = read(&sessions, "many-markers").unwrap_err();
    assert!(began.elapsed() < std::time::Duration::from_secs(5));
    assert!(why.contains("16 MB") && why.ends_with('.'), "{why}");
    // Five parts are 15 MB: read.
    edit(&folder, |j| {
        j["parts"].as_array_mut().unwrap().truncate(5);
    });
    let whole = read(&sessions, "many-markers").unwrap();
    assert_eq!(whole.markers.len(), 5);
    // And the markers of all parts together are at most the most of one session: 60 000 in
    // each of two parts give 100 000.
    for n in 1..=2u32 {
        std::fs::write(
            folder.join(format!("part-{n:02}/markers.jsonl")),
            line.repeat(60_000),
        )
        .unwrap();
    }
    edit(&folder, |j| {
        j["parts"].as_array_mut().unwrap().truncate(2);
    });
    let whole = read(&sessions, "many-markers").unwrap();
    assert_eq!(whole.markers.len(), 100_000);
    // And it says that there were more.
    let cut = whole.cut.expect("a sentence");
    assert!(cut.contains("100000") && cut.ends_with('.'), "{cut}");
    // With exactly the most, nothing is cut and nothing is said.
    std::fs::write(folder.join("part-02/markers.jsonl"), line.repeat(40_000)).unwrap();
    let whole = read(&sessions, "many-markers").unwrap();
    assert_eq!((whole.markers.len(), whole.cut), (100_000, None));
}

#[test]
fn a_session_file_from_before_jumps_and_unrecorded_parts_still_reads() {
    let (_dir, sessions) = sessions("log-older-file");
    // As the app wrote it before these fields existed.
    let folder = copy_of_c(&sessions, "older", |j| {
        let file = j.as_object_mut().unwrap();
        assert!(file.remove("save_error").is_some());
        assert!(file.remove("note").is_some());
        for part in j["parts"].as_array_mut().unwrap() {
            let part = part.as_object_mut().unwrap();
            assert!(part.remove("jumps").is_some());
            assert!(part.remove("recorded").is_some());
        }
    });
    assert!(skipped_names(&sessions).is_empty());
    let whole = read(&sessions, "older").unwrap();
    assert!(whole.session.parts[0].recorded);
    assert!(whole.session.parts[0].jumps.is_empty());
    assert_eq!((whole.entry.save_error, whole.entry.note), (None, None));
    assert_eq!(
        open_eno_app::session_files::read_session_file(&folder)
            .unwrap()
            .parts[0]
            .session_sample(250),
        250
    );
}
