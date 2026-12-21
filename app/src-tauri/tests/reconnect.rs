//! A lost link: the session waits, a short gap keeps the analysis, a long one starts a new
//! baseline, and every link records into its own numbered part.

mod support;

use std::path::{Path, PathBuf};

use open_eno::analysis::pipeline::Config;
use open_eno::analysis::state::SessionKind;
use open_eno::replay::read_recording;
use open_eno_app::engine::{Event, LinkState, Phase, NOT_PLAYING};
use open_eno_app::log::scan;
use open_eno_app::session_files::{EndedBy, Jump, Limits, SampleRef, StateSeconds};
use open_eno_app::summary::by_task;
use serde_json::Value;
use support::session::{
    args, args_with_task, assert_own_state, link, link_at, names, run, run_within, stepped_dir,
    two_part_direct, two_parts,
};
use support::{direct, fixture, packets, recording, signals, TempDir};

fn pairs(states: &[(&str, u32)]) -> Vec<(String, u32)> {
    states.iter().map(|(s, p)| (s.to_string(), *p)).collect()
}

#[test]
fn a_lost_link_makes_a_second_part_and_a_short_gap_is_no_reading() {
    let dir = TempDir::new("reconnect-short");
    let mut s = run(
        two_parts(&dir, 30.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
    );
    let summary = s.engine.wait();
    s.events.rest();
    let folder = s.folder();
    assert_eq!(
        names(&folder),
        ["metrics.jsonl", "part-01", "part-02", "session.json"]
    );
    let first = read_recording(&folder.join("part-01")).unwrap();
    let second = read_recording(&folder.join("part-02")).unwrap();
    assert_eq!((first.data.len(), second.data.len()), (30000, 2500));
    assert!(first.meta.finished && second.meta.finished);

    let file = s.session_file();
    assert_eq!(file.parts.len(), 2);
    let (a, b) = (&file.parts[0], &file.parts[1]);
    assert_eq!((a.dir.as_str(), b.dir.as_str()), ("part-01", "part-02"));
    assert_eq!((a.first_session_sample, b.first_session_sample), (0, 37500));
    assert_eq!((a.gap_before_s, b.gap_before_s), (0.0, 30.0));
    assert_eq!((a.new_baseline, b.new_baseline), (true, false));
    assert_eq!((a.samples, b.samples), (Some(30000), Some(2500)));
    assert_eq!((a.lost, b.lost), (Some(0), Some(0)));
    assert_eq!((a.baseline_end_s, b.baseline_end_s), (Some(60), None));
    assert!(b.began_unix > a.began_unix);
    assert_eq!(file.baseline_end_s, Some(60));

    // The analyzer was kept: the gap gives what a gap inside a recording gives.
    let lines = s.lines();
    assert_eq!(lines.len(), 160);
    assert_eq!(lines, two_part_direct(&dir, SessionKind::Focus));
    assert_eq!(s.events.metrics(), lines);
    assert_own_state(&lines, 70, 113, "focused");
    assert_own_state(&lines, 121, 124, "neither");
    assert_own_state(&lines, 125, 155, "no_reading");
    assert_own_state(&lines, 156, 160, "neither");
    assert_eq!(
        summary.seconds.own,
        StateSeconds {
            baseline: 60,
            focused: 44,
            neither: 25,
            no_reading: 31,
            no_index: 36,
            ..StateSeconds::default()
        }
    );
    assert_eq!(summary.seconds.gap_without_lines, 0);
    assert_eq!(summary.actual_s, 160.0);
    assert_eq!(summary.parts, 2);
    assert_eq!(summary.ended_by, EndedBy::SourceEnded);
    assert_eq!(summary.save_error, None);
    assert_eq!(lines.iter().filter(|l| !l["baseline"].is_null()).count(), 1);

    let second_markers = s.markers(2);
    assert_eq!(second_markers[0].label, "task: (none)");
    assert_eq!(second_markers[0].sample, 0);
    assert_eq!(second_markers.len(), 1);
    assert_eq!(
        s.marker_labels(1),
        ["session start", "task: (none)", "baseline end"]
    );

    assert_eq!(
        s.events.link_states(),
        pairs(&[
            ("connected", 1),
            ("lost", 1),
            ("reconnecting", 1),
            ("connected", 2),
            ("lost", 2),
            ("ended", 2)
        ])
    );
    let lost: Vec<_> = s
        .events
        .links()
        .into_iter()
        .filter(|l| l.state == LinkState::Lost)
        .collect();
    assert_eq!(lost.len(), 2);
    for event in lost {
        assert_eq!(event.reason.as_deref(), Some("The recording ended."));
        assert_eq!(event.source, "replay");
    }
    let phases: Vec<Phase> = s.events.sessions().iter().map(|e| e.phase).collect();
    assert!(phases.contains(&Phase::Reconnecting));
    assert_eq!(phases.last(), Some(&Phase::Ended));
    // The traces start again on the second part, at its place on the session timeline.
    let firsts: Vec<u64> = s.events.traces().iter().map(|t| t.first_sample).collect();
    assert_eq!(firsts.len(), 240 + 20);
    assert_eq!(firsts[240], 37500);
}

#[test]
fn one_stretch_runs_across_the_gap() {
    let dir = TempDir::new("reconnect-stretch");
    let s = run(
        two_parts(&dir, 30.0),
        args_with_task(SessionKind::Focus, "write"),
        &dir.join("sessions"),
    );
    let summary = s.engine.wait();
    let file = s.session_file();
    assert_eq!(file.tasks.len(), 1);
    let task = &file.tasks[0];
    assert_eq!(task.label.as_deref(), Some("write"));
    assert_eq!(task.start.part, 1);
    assert_eq!(
        task.end,
        Some(SampleRef {
            part: 2,
            sample: 2500
        })
    );
    assert_eq!(task.end_s, Some(160.0));
    let totals = by_task(&file.tasks, &s.lines(), 160.0);
    assert_eq!(totals.len(), 1);
    assert_eq!(totals[0].seconds, 160.0);
    assert_eq!(totals, summary.tasks);
    assert_eq!(totals[0].state, summary.seconds);
    assert_eq!(s.markers(2)[0].label, "task: write");
    assert_eq!(s.markers(2)[0].sample, 0);
}

/// The lines of a session whose two parts are each the whole of `stepped()`, at speed 100.
fn twice(gap_s: f64, tag: &str) -> (support::session::Session, TempDir) {
    let dir = TempDir::new(tag);
    let stepped = stepped_dir(&dir);
    let s = run(
        link_at(vec![stepped.clone(), stepped], gap_s, 100.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
    );
    (s, dir)
}

#[test]
fn a_gap_at_the_counter_limit_keeps_the_baseline_and_one_more_sample_starts_a_new_one() {
    // 65 535 samples: kept.
    let (mut s, _dir) = twice(262.14, "reconnect-limit-kept");
    let summary = s.engine.wait();
    s.events.rest();
    let file = s.session_file();
    assert_eq!(file.parts[1].first_session_sample, 40000 + 65535);
    assert!(!file.parts[1].new_baseline);
    assert_eq!(file.parts[1].gap_before_s, 262.14);
    let lines = s.lines();
    assert_eq!(lines.len(), 582);
    for (n, line) in lines.iter().enumerate() {
        assert_eq!(line["second"], n as u64 + 1);
    }
    let closing: Vec<u64> = lines
        .iter()
        .filter(|l| !l["baseline"].is_null())
        .map(|l| l["second"].as_u64().unwrap())
        .collect();
    assert_eq!(closing, [60]);
    assert_eq!(summary.seconds.gap_without_lines, 0);
    assert_eq!(file.parts[1].baseline_end_s, None);
    assert_eq!(summary.parts, 2);

    // 65 536 samples: a new baseline.
    let (mut s, dir) = twice(262.144, "reconnect-limit-long");
    let summary = s.engine.wait();
    s.events.rest();
    let file = s.session_file();
    assert_eq!(file.parts[1].first_session_sample, 105_750);
    assert!(file.parts[1].new_baseline);
    assert_eq!(file.parts[1].baseline_end_s, Some(483));
    assert_eq!(file.parts[0].baseline_end_s, Some(60));
    assert_eq!(file.baseline_end_s, Some(60));
    let lines = s.lines();
    let seconds: Vec<u64> = lines
        .iter()
        .map(|l| l["second"].as_u64().unwrap())
        .collect();
    let expected: Vec<u64> = (1..=160).chain(424..=583).collect();
    assert_eq!(seconds, expected);
    assert_eq!(summary.seconds.gap_without_lines, 263);
    assert_eq!(
        summary.seconds.own.no_reading + summary.seconds.own.baseline,
        263 + 120
    );
    assert_eq!(summary.actual_s, (105_750 + 40000) as f64 / 250.0);
    // The same rows through a new analyzer: part 2's lines are part 1's, 423 seconds on.
    for (early, late) in lines[..160].iter().zip(&lines[160..]) {
        let mut moved = early.clone();
        moved["second"] = (early["second"].as_u64().unwrap() + 423).into();
        if !moved["links"].is_null() {
            moved["links"]["window_end_s"] =
                (early["links"]["window_end_s"].as_u64().unwrap() + 423).into();
        }
        assert_eq!(*late, moved, "second {}", late["second"]);
    }
    assert_eq!(
        lines[..160],
        direct(
            &read_recording(&dir.join("stepped")).unwrap().data,
            Config::new(SessionKind::Focus)
        )[..]
    );
    let closing: Vec<u64> = lines
        .iter()
        .filter(|l| !l["baseline"].is_null())
        .map(|l| l["second"].as_u64().unwrap())
        .collect();
    assert_eq!(closing, [60, 483]);
    // After the second `connected`, the session is in its baseline again until second 483.
    let at = s
        .events
        .seen
        .iter()
        .position(|e| matches!(e, Event::Link(l) if l.state == LinkState::Connected && l.part == 2))
        .unwrap();
    let mut seen_after = 0;
    for event in &s.events.seen[at..] {
        if let Event::Session(e) = event {
            if e.phase == Phase::Ended {
                continue;
            }
            seen_after += 1;
            if e.second <= 483 {
                assert_eq!(e.phase, Phase::Baseline, "second {}", e.second);
                assert_eq!(e.baseline.closed_at_s, (e.second == 483).then_some(483));
            } else {
                assert_eq!(e.phase, Phase::Running, "second {}", e.second);
                assert_eq!(e.baseline.closed_at_s, Some(483));
            }
        }
    }
    assert!(seen_after >= 160);
    assert_eq!(s.marker_labels(2), ["task: (none)", "baseline end"]);
}

#[test]
fn a_long_gap_by_the_clock_inside_one_link() {
    let dir = TempDir::new("reconnect-clock");
    let rows = signals::stepped();
    // 300 s of bytes that hold no packet, then the stream goes on with the counter running
    // on: the counter reports no loss.
    let mut bytes = packets(&rows[..30000], 0);
    bytes.extend(std::iter::repeat_n(0u8, 1_500_000));
    bytes.extend(packets(&rows[30000..], 30000));
    let silent = dir.join("silent");
    recording(&silent, &bytes);
    assert!(read_recording(&silent).unwrap().lost_runs.is_empty());
    let began = std::time::Instant::now();
    let mut s = run(
        link(vec![silent], 0.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
    );
    let summary = s.engine.wait();
    // The link's clock runs at 50 times real time, and the gap is counted by that clock, as
    // it is on a headset: a machine that stalls for 0.2 s sees 10 s more without lines. So
    // the most the gap may be is what the real time that went by leaves beside the 160 s
    // that have lines.
    let most = (began.elapsed().as_secs_f64() * 50.0) as u64 - 160 + 2;
    s.events.rest();
    let gap = summary.seconds.gap_without_lines;
    // Measured, for the report.
    println!(
        "a 300 s stretch without packets inside one link: {gap} seconds without lines; actual_s {}",
        summary.actual_s
    );
    // The gap begins when the last line before it was seen. A machine that stalls just then
    // sees that line late and the gap shorter by 50 times the stall (295 s was counted on
    // GitHub's Intel Mac once, and 265 s in the same session's Python test: a stall of
    // 0.7 s), so one second of stall is allowed that way. Whatever the machine did, the
    // seconds without lines and the 160 s with lines are the whole of the session by the
    // clock.
    assert!(gap >= 250, "{gap}");
    assert!(gap <= most.max(302), "{gap} seconds, {most} at the most");
    assert_eq!(summary.actual_s, (160 + gap) as f64, "{gap}");
    assert_eq!(summary.parts, 1);
    assert_eq!(
        names(&s.folder()),
        ["metrics.jsonl", "part-01", "session.json"]
    );
    let lines = s.lines();
    assert_eq!(lines.len(), 160);
    let seconds: Vec<u64> = lines
        .iter()
        .map(|l| l["second"].as_u64().unwrap())
        .collect();
    let expected: Vec<u64> = (1..=120).chain(121 + gap..=160 + gap).collect();
    assert_eq!(seconds, expected);
    assert_eq!(summary.actual_s, (160 + gap) as f64);
    // One baseline line only: the 40 s after the gap cannot reach 45 values.
    assert_eq!(lines.iter().filter(|l| !l["baseline"].is_null()).count(), 1);
    assert_eq!(summary.baseline.closed_at_s, None);
    assert!(summary.baseline.readings_s <= 40);
    assert!(summary.baseline.readings_s >= 30);
    let before_end: Vec<Phase> = s
        .events
        .sessions()
        .iter()
        .map(|e| e.phase)
        .filter(|p| *p != Phase::Ended)
        .collect();
    assert_eq!(before_end.last(), Some(&Phase::Baseline));
    // The lines after the gap are those of a new analyzer on the same rows.
    let fresh = direct(
        &read_recording(&s.folder().join("part-01")).unwrap().data[30000..],
        Config::new(SessionKind::Focus),
    );
    assert_eq!(fresh.len(), 40);
    for (late, own) in lines[120..].iter().zip(&fresh) {
        let mut moved = own.clone();
        moved["second"] = (own["second"].as_u64().unwrap() + 120 + gap).into();
        if !moved["links"].is_null() {
            moved["links"]["window_end_s"] =
                (own["links"]["window_end_s"].as_u64().unwrap() + 120 + gap).into();
        }
        assert_eq!(*late, moved);
    }
    // The recording carries on with its own sample numbers.
    let part = read_recording(&s.folder().join("part-01")).unwrap();
    assert_eq!(part.meta.samples, 40000);
    let file = s.session_file();
    assert_eq!(file.parts[0].baseline_end_s, Some(60));
    // The session file says where the part's samples lie on the session timeline from the
    // gap on: the first sample after it is the first sample of the first second after it.
    let after = (120 + gap) * 250;
    assert_eq!(
        file.parts[0].jumps,
        [Jump {
            sample: 30000,
            session_sample: after,
            baseline_end_s: None
        }]
    );
    assert_eq!(file.parts[0].session_sample(29999), 29999);
    assert_eq!(file.parts[0].session_sample(30000), after);
    assert_eq!(
        file.parts[0].session_sample(40000) as f64 / 250.0,
        summary.actual_s
    );
    // Every line after the gap holds the second its samples map to.
    for (n, line) in lines[120..].iter().enumerate() {
        let last_sample = 30000 + (n as u64 + 1) * 250;
        assert_eq!(
            file.parts[0].session_sample(last_sample) / 250,
            line["second"].as_u64().unwrap()
        );
    }
    let found = scan(&dir.join("sessions")).unwrap();
    assert!(found.skipped.is_empty(), "{:?}", found.skipped);
    assert_eq!(found.sessions[0].actual_s, summary.actual_s);
}

/// One start-up packet, as a link begins with: the decoder then takes the next ordinary
/// packet as sample 0 at once, where it would hold a stream joined part-way back for a
/// second.
fn start_up_packet() -> Vec<u8> {
    let mut bytes = vec![0x62, 0x53, 0xFF, 0xFF];
    for channel in 0..4u8 {
        bytes.extend_from_slice(&[0, 0, 0, 0x50 + channel]);
    }
    bytes
}

#[test]
fn a_part_that_ends_on_a_held_chunk_counts_its_rows() {
    let dir = TempDir::new("reconnect-held");
    let rows = signals::stepped();
    let first = dir.join("first");
    recording(&first, &packets(&rows[..5000], 0));
    // 20 packets with the second of them left out.
    let twenty = packets(&rows[5000..5020], 0);
    let mut bytes = start_up_packet();
    bytes.extend_from_slice(&twenty[..20]);
    bytes.extend_from_slice(&twenty[40..]);
    let short = dir.join("short");
    recording(&short, &bytes);
    let back = read_recording(&short).unwrap();
    assert_eq!(
        (back.data.len(), back.lost_runs.clone()),
        (19, vec![(1, 1)])
    );

    let mut s = run(
        link(vec![first, short], 300.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
    );
    let summary = s.engine.wait();
    s.events.rest();
    let file = s.session_file();
    assert_eq!(file.parts.len(), 2);
    assert_eq!(file.parts[0].unused_rows_at_end, 0);
    assert_eq!(file.parts[1].unused_rows_at_end, 19);
    assert!(file.parts[1].new_baseline);
    assert_eq!(file.parts[1].first_session_sample, 80000);
    assert_eq!(
        (file.parts[1].samples, file.parts[1].lost),
        (Some(20), Some(1))
    );
    // No line comes from those rows: the 20 lines are the first part's.
    let lines = s.lines();
    assert_eq!(lines.len(), 20);
    assert_eq!(lines.last().unwrap()["second"], 20);
    assert_eq!(s.events.count("metrics"), 20);
    assert_eq!(summary.actual_s, 80020.0 / 250.0);
    assert_eq!(summary.seconds.gap_without_lines, 300);
    assert_eq!(summary.save_error, None);
}

#[test]
fn commands_while_the_link_is_lost() {
    let dir = TempDir::new("reconnect-commands");
    let mut s = run(
        two_parts(&dir, 600.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
    );
    s.events.wait_for(
        "lost link",
        |e| matches!(e, Event::Link(l) if l.state == LinkState::Lost),
    );
    // The source is a replay: the sentence does not speak of a headset.
    assert_eq!(s.engine.add_marker("x".into()).unwrap_err(), NOT_PLAYING);
    assert_eq!(
        s.engine.switch_task(Some("y".into())).unwrap_err(),
        NOT_PLAYING
    );
    assert_eq!(
        NOT_PLAYING,
        "The replay is between two parts. Try again when it goes on."
    );
    assert!(s.engine.is_running());
    let summary = s.engine.end().unwrap();
    s.events.rest();
    assert_eq!(summary.ended_by, EndedBy::User);
    assert_eq!(summary.actual_s, 120.0);
    assert_eq!(summary.parts, 1);
    assert_eq!(s.lines().len(), 120);
    assert_eq!(
        names(&s.folder()),
        ["metrics.jsonl", "part-01", "session.json"]
    );
    let file = s.session_file();
    assert!(file.finished);
    assert_eq!(file.tasks.len(), 1);
    assert_eq!(file.tasks[0].end_s, Some(120.0));
    assert_eq!(
        file.tasks[0].end,
        Some(SampleRef {
            part: 1,
            sample: 30000
        })
    );
    // The recording was already closed: there is no `session end` marker.
    assert!(!s.marker_labels(1).contains(&"session end".to_string()));
    let phases: Vec<Phase> = s.events.sessions().iter().map(|e| e.phase).collect();
    assert!(phases.contains(&Phase::Reconnecting));
    assert_eq!(phases.last(), Some(&Phase::Ended));
    assert_eq!(s.engine.end().unwrap(), summary);
}

fn worn_dir(dir: &Path) -> PathBuf {
    let worn = dir.join("worn");
    recording(&worn, &fixture("worn_cues_40s.bin"));
    worn
}

#[test]
fn three_parts() {
    let dir = TempDir::new("reconnect-three");
    let worn = worn_dir(&dir);
    let mut s = run(
        link(vec![worn.clone(), worn.clone(), worn], 10.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
    );
    let summary = s.engine.wait();
    s.events.rest();
    let folder = s.folder();
    assert_eq!(
        names(&folder),
        [
            "metrics.jsonl",
            "part-01",
            "part-02",
            "part-03",
            "session.json"
        ]
    );
    let file = s.session_file();
    let firsts: Vec<u64> = file.parts.iter().map(|p| p.first_session_sample).collect();
    assert_eq!(firsts, [0, 12496, 24992]);
    for (n, part) in file.parts.iter().enumerate() {
        let back = read_recording(&folder.join(&part.dir)).unwrap();
        assert_eq!(back.data.len(), 9996, "{}", part.dir);
        assert_eq!(part.samples, Some(9996));
        assert_eq!(part.new_baseline, n == 0);
    }
    let lines: Vec<Value> = s.lines();
    assert_eq!(lines.len(), 139);
    for (n, line) in lines.iter().enumerate() {
        assert_eq!(line["second"], n as u64 + 1);
        assert!(line["focus"].is_null());
    }
    assert_eq!(summary.actual_s, 34988.0 / 250.0);
    assert_eq!(summary.parts, 3);
    assert_eq!(
        s.events.link_states(),
        pairs(&[
            ("connected", 1),
            ("lost", 1),
            ("reconnecting", 1),
            ("connected", 2),
            ("lost", 2),
            ("reconnecting", 2),
            ("connected", 3),
            ("lost", 3),
            ("ended", 3)
        ])
    );
}

#[test]
fn a_part_whose_recording_cannot_start_is_said_and_the_session_goes_on() {
    let dir = TempDir::new("reconnect-unrecorded");
    let mut s = run(
        two_parts(&dir, 200.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
    );
    s.events.wait_for(
        "lost link",
        |e| matches!(e, Event::Link(l) if l.state == LinkState::Lost),
    );
    // Something else takes the next part's name while the link is away.
    let taken = s.folder().join("part-02");
    std::fs::write(&taken, "not a folder").unwrap();
    let summary = s.engine.wait();
    s.events.rest();
    let why = summary.save_error.clone().expect("a save error");
    assert!(why.contains("part-02") && why.ends_with('.'), "{why}");
    assert!(!why.contains(dir.to_str().unwrap()), "{why}");
    assert!(summary.saved);
    assert_eq!(summary.parts, 2);
    assert_eq!(summary.ended_by, EndedBy::SourceEnded);
    // The analysis went on: every second of both links and of the gap has its line.
    let lines = s.lines();
    assert_eq!(lines.len(), 330);
    assert_eq!(s.events.count("metrics"), 330);
    assert_eq!(summary.actual_s, 330.0);
    let file = s.session_file();
    assert!(file.finished);
    assert_eq!(
        (file.parts[1].samples, file.parts[1].lost),
        (Some(2500), Some(0))
    );
    // The first part's recording is whole; nothing was written over what took the name.
    assert_eq!(
        read_recording(&s.folder().join("part-01"))
            .unwrap()
            .data
            .len(),
        30000
    );
    assert_eq!(std::fs::read_to_string(&taken).unwrap(), "not a folder");
    let last = s.events.sessions().last().unwrap().save_error.clone();
    assert_eq!(last.as_deref(), Some(why.as_str()));
    // The session file says the part has no recording, and the Log lists the session with
    // what it has.
    assert!(file.parts[0].recorded && !file.parts[1].recorded);
    assert_eq!(file.save_error.as_deref(), Some(why.as_str()));
    let found = scan(&dir.join("sessions")).unwrap();
    assert!(found.skipped.is_empty(), "{:?}", found.skipped);
    assert_eq!(found.sessions.len(), 1);
    let entry = &found.sessions[0];
    assert_eq!((entry.parts, entry.actual_s), (2, 330.0));
    assert_eq!(entry.seconds, summary.seconds);
    assert_eq!(entry.save_error.as_deref(), Some(why.as_str()));
    let whole = open_eno_app::log::read(&dir.join("sessions"), &entry.id).unwrap();
    assert_eq!(whole.metrics.len(), 330);
    assert!(whole.markers.iter().all(|m| m.part == 1));
}

#[test]
fn a_link_that_never_gets_a_recording_still_leaves_a_session_the_log_lists() {
    let dir = TempDir::new("reconnect-no-folder");
    let mut s = run(
        two_parts(&dir, 200.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
    );
    s.events.wait_for(
        "lost link",
        |e| matches!(e, Event::Link(l) if l.state == LinkState::Lost),
    );
    // The session folder cannot take a new part: the recording of the next link fails as
    // it does when the link drops before the recording begins, and no folder is made.
    let folder = s.folder();
    let mut closed = std::fs::metadata(&folder).unwrap().permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut closed, 0o555);
    std::fs::set_permissions(&folder, closed.clone()).unwrap();
    s.events.wait_for(
        "second link",
        |e| matches!(e, Event::Link(l) if l.state == LinkState::Connected && l.part == 2),
    );
    std::os::unix::fs::PermissionsExt::set_mode(&mut closed, 0o755);
    std::fs::set_permissions(&folder, closed).unwrap();
    let summary = s.engine.wait();
    s.events.rest();
    assert!(summary.save_error.is_some());
    assert!(!folder.join("part-02").exists());
    let found = scan(&dir.join("sessions")).unwrap();
    assert!(found.skipped.is_empty(), "{:?}", found.skipped);
    assert_eq!(found.sessions.len(), 1);
    assert_eq!(found.sessions[0].parts, 2);
    assert!(!s.session_file().parts[1].recorded);
}

#[test]
fn the_planned_length_ends_a_session_that_is_waiting_for_its_link() {
    let dir = TempDir::new("reconnect-planned");
    let mut planned = args(SessionKind::Focus);
    planned.planned_s = Some(150);
    // The link is lost at second 120 and the next one is 600 s away: the planned 150 s
    // pass while there is no link.
    let began = std::time::Instant::now();
    let mut s = run(two_parts(&dir, 600.0), planned, &dir.join("sessions"));
    let summary = s.engine.wait();
    let took = began.elapsed().as_secs_f64();
    s.events.rest();
    assert_eq!(summary.ended_by, EndedBy::PlannedLength);
    assert_eq!(summary.parts, 1);
    assert_eq!(summary.actual_s, 120.0);
    // At speed 50: 150 s are 3 s, the next link would have come after 14.4 s.
    assert!((3.0..8.0).contains(&took), "{took}");
    assert!(s.session_file().finished);
}

#[test]
fn a_session_stops_at_the_most_parts_and_the_log_lists_it() {
    let dir = TempDir::new("reconnect-most-parts");
    let limits = Limits {
        parts: 1,
        ..Limits::default()
    };
    let mut s = run_within(
        two_parts(&dir, 30.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
        limits,
    );
    let summary = s.engine.wait();
    s.events.rest();
    assert_eq!(summary.ended_by, EndedBy::Limit);
    assert_eq!(summary.parts, 1);
    assert_eq!(
        summary.note.as_deref(),
        Some("The session was ended: it had the most parts a session can hold (1).")
    );
    let file = s.session_file();
    assert!(file.finished);
    assert_eq!(file.note, summary.note);
    let found = scan(&dir.join("sessions")).unwrap();
    assert!(found.skipped.is_empty(), "{:?}", found.skipped);
    assert_eq!(found.sessions[0].note, summary.note);
}

#[test]
fn a_silence_inside_a_link_that_passes_the_longest_timeline_ends_the_session() {
    let dir = TempDir::new("reconnect-clock-limit");
    let rows = signals::stepped();
    let mut bytes = packets(&rows[..30000], 0);
    bytes.extend(std::iter::repeat_n(0u8, 1_500_000));
    bytes.extend(packets(&rows[30000..], 30000));
    let silent = dir.join("silent");
    recording(&silent, &bytes);
    // 120 s, then 300 s of silence: past a longest timeline of 200 s.
    let limits = Limits {
        session_s: 200.0,
        ..Limits::default()
    };
    let mut s = run_within(
        link(vec![silent], 0.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
        limits,
    );
    let summary = s.engine.wait();
    s.events.rest();
    assert_eq!(summary.ended_by, EndedBy::Limit);
    assert!(summary.note.unwrap().contains("longest"));
    // No jump was written and no line placed past the limit.
    let file = s.session_file();
    assert!(file.parts[0].jumps.is_empty());
    assert_eq!(s.lines().len(), 120);
    assert!(summary.actual_s <= 200.0, "{}", summary.actual_s);
    let found = scan(&dir.join("sessions")).unwrap();
    assert!(found.skipped.is_empty(), "{:?}", found.skipped);
}

#[test]
fn a_part_is_not_recorded_into_a_link() {
    let dir = TempDir::new("reconnect-part-link");
    let mut s = run(
        two_parts(&dir, 200.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
    );
    s.events.wait_for(
        "lost link",
        |e| matches!(e, Event::Link(l) if l.state == LinkState::Lost),
    );
    // The next part's name becomes a link to an empty folder outside the session.
    let outside = dir.join("outside");
    std::fs::create_dir(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, s.folder().join("part-02")).unwrap();
    let summary = s.engine.wait();
    s.events.rest();
    let why = summary.save_error.expect("a save error");
    assert!(why.contains("part-02"), "{why}");
    assert!(!why.contains(dir.to_str().unwrap()), "{why}");
    // Nothing was recorded through the link, and the part is said to have no recording.
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);
    assert!(!s.session_file().parts[1].recorded);
    assert_eq!(s.lines().len(), 330);
}

/// Every file under `dir` with its bytes, and every folder, by path.
fn contents(dir: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let mut found = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(folder) = todo.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                found.push((path.clone(), None));
                todo.push(path);
            } else {
                found.push((path.clone(), Some(std::fs::read(&path).unwrap())));
            }
        }
    }
    found.sort();
    found
}

/// While the link is away (no line is written then), the session's folder is moved away
/// and another session's folder takes its name. Returns the running session and what the
/// other folder held.
#[allow(clippy::type_complexity)]
fn swapped_while_waiting(
    tag: &str,
    gap_s: f64,
) -> (
    support::session::Session,
    TempDir,
    Vec<(PathBuf, Option<Vec<u8>>)>,
) {
    let dir = TempDir::new(tag);
    let mut s = run(
        two_parts(&dir, gap_s),
        args(SessionKind::Focus),
        &dir.join("sessions"),
    );
    s.events.wait_for(
        "lost link",
        |e| matches!(e, Event::Link(l) if l.state == LinkState::Lost),
    );
    // The session file is rewritten when the link is lost, just after that is said: the
    // swap is made once that write is over, so that it falls between two rewrites.
    std::thread::sleep(std::time::Duration::from_millis(1000));
    let other = dir.join("other");
    std::fs::create_dir_all(other.join("part-01")).unwrap();
    std::fs::write(other.join("metrics.jsonl"), "theirs\n").unwrap();
    std::fs::write(
        other.join("session.json"),
        "{\"format\":\"open-eno-session\",\"id\":\"theirs\"}",
    )
    .unwrap();
    std::fs::write(other.join("part-01/raw.bin"), "theirs").unwrap();
    std::fs::rename(s.folder(), dir.join("moved-away")).unwrap();
    std::fs::rename(&other, s.folder()).unwrap();
    let before = contents(&s.folder());
    (s, dir, before)
}

#[test]
fn a_folder_swapped_while_no_line_is_written_gets_no_session_file() {
    // The session is ended by hand while it waits: between the swap and the end no line
    // is written, so only the look before the session file's own write can notice.
    let (mut s, _dir, before) = swapped_while_waiting("reconnect-swap-end", 600.0);
    let summary = s.engine.end().unwrap();
    s.events.rest();
    let why = summary.save_error.expect("a save error");
    assert!(why.contains("no longer where it was made"), "{why}");
    assert_eq!(contents(&s.folder()), before);
}

#[test]
fn a_folder_swapped_before_a_reconnect_gets_no_part() {
    let (mut s, dir, before) = swapped_while_waiting("reconnect-swap-link", 200.0);
    let summary = s.engine.wait();
    s.events.rest();
    let why = summary.save_error.expect("a save error");
    assert!(why.contains("no longer where it was made"), "{why}");
    assert!(!why.contains(dir.to_str().unwrap()), "{why}");
    // No part-02, no session file, no line: the other folder is as it was.
    assert_eq!(contents(&s.folder()), before);
    assert_eq!(summary.parts, 2);
    assert_eq!(s.events.count("metrics"), 330);
    // The session's own folder holds what was saved until then, and nothing later.
    let old = dir.join("moved-away");
    assert!(!old.join("part-02").exists());
    assert_eq!(
        read_recording(&old.join("part-01")).unwrap().data.len(),
        30000
    );
}

#[test]
fn a_part_whose_folder_was_swapped_is_not_closed_into() {
    let dir = TempDir::new("reconnect-swap-part");
    let mut s = run(
        link(vec![stepped_dir(&dir)], 0.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
    );
    s.events.wait_for_second(30);
    // The open part's folder is moved away and an empty folder takes its name.
    let part = s.folder().join("part-01");
    std::fs::rename(&part, dir.join("part-away")).unwrap();
    std::fs::create_dir(&part).unwrap();
    let summary = s.engine.end().unwrap();
    s.events.rest();
    // Nothing was written into what took the part's name, and that is said.
    assert_eq!(std::fs::read_dir(&part).unwrap().count(), 0);
    let why = summary.save_error.expect("a save error");
    assert!(why.contains("part-01") && why.ends_with('.'), "{why}");
    assert!(s.session_file().finished);
    assert!(
        !read_recording(&dir.join("part-away"))
            .unwrap()
            .meta
            .finished
    );
}

/// The open part's folder is swapped, and then the link ends: the library's reader is the
/// one that closes the part's recording then, not the engine.
fn part_swapped_before_the_link_ends(tag: &str, swap: impl FnOnce(&Path, &Path)) {
    let dir = TempDir::new(tag);
    let mut s = run(
        two_parts(&dir, 30.0),
        args(SessionKind::Focus),
        &dir.join("sessions"),
    );
    s.events.wait_for_second(30);
    let part = s.folder().join("part-01");
    std::fs::rename(&part, dir.join("part-away")).unwrap();
    let outside = dir.join("outside");
    std::fs::create_dir(&outside).unwrap();
    swap(&outside, &part);
    let summary = s.engine.wait();
    s.events.rest();
    // Nothing was written into what took the part's name, and that is said.
    assert!(contents(&outside).is_empty(), "{:?}", contents(&outside));
    let why = summary.save_error.expect("a save error");
    assert!(why.contains("part-01") && why.ends_with('.'), "{why}");
    assert!(!why.contains(dir.to_str().unwrap()), "{why}");
    let away = read_recording(&dir.join("part-away")).unwrap();
    assert!(!away.meta.finished);
    assert!(!dir.join("part-away/recording.bdf").exists());
    // The session went on: its second part is recorded and closed.
    assert!(
        read_recording(&s.folder().join("part-02"))
            .unwrap()
            .meta
            .finished
    );
}

#[test]
fn a_link_that_ends_does_not_close_a_part_into_a_folder_that_took_its_name() {
    part_swapped_before_the_link_ends("reconnect-end-swap-dir", |outside, part| {
        // The other folder itself takes the name; `outside` then leads to it.
        std::fs::rename(outside, part).unwrap();
        std::os::unix::fs::symlink(part, outside).unwrap();
    });
}

#[test]
fn a_link_that_ends_does_not_close_a_part_through_a_link() {
    part_swapped_before_the_link_ends("reconnect-end-swap-link", |outside, part| {
        std::os::unix::fs::symlink(outside, part).unwrap();
    });
}
