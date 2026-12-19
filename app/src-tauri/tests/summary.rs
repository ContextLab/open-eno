//! Counting the seconds of a session: per state for both measures, the app-style scores, the
//! longest runs, and the same per task stretch.

mod support;

use open_eno::analysis::appstyle::{score, CALM_LEVEL, FOCUS_LEVEL};
use open_eno::analysis::pipeline::Config;
use open_eno::analysis::state::SessionKind;
use open_eno_app::session_files::{Measure, SampleRef, Scores, Seconds, StateSeconds, TaskStretch};
use open_eno_app::summary::{
    by_stretch, by_task, category, count, count_with_gaps, longest, scores, slim, Category,
};
use serde_json::Value;
use support::{direct, signals};

fn lines() -> Vec<Value> {
    direct(&signals::stepped(), Config::new(SessionKind::Focus))
}

/// The app-style counts made by a plain loop over the lines' `app_state` and `app`.
fn app_by_hand(lines: &[Value]) -> StateSeconds {
    let mut s = StateSeconds::default();
    for line in lines {
        match line["app_state"].as_str() {
            Some("focused") => s.focused += 1,
            Some("calm") => s.calm += 1,
            Some("neither") => s.neither += 1,
            Some("no_reading") => s.no_reading += 1,
            Some(other) => panic!("app_state {other}"),
            None => s.unassigned += 1,
        }
        if line["app"].is_null() {
            s.no_index += 1;
        }
    }
    s
}

#[test]
fn seconds_in_each_state() {
    let lines = lines();
    assert_eq!(lines.len(), 160);
    let seconds = count(&lines);
    assert_eq!(
        seconds.own,
        StateSeconds {
            baseline: 60,
            focused: 44,
            calm: 0,
            neither: 56,
            no_reading: 0,
            unassigned: 0,
            no_index: 5
        }
    );
    let app = seconds.app;
    assert_eq!(app.baseline, 0);
    assert_eq!(app.no_index, 9);
    assert_eq!(app.unassigned, 0);
    assert!(app.no_reading >= 9);
    assert_eq!(app.no_reading + app.focused + app.calm + app.neither, 160);
    assert_eq!(app, app_by_hand(&lines));
    assert_eq!(seconds.gap_without_lines, 0);
    // Measured, for the report: the app-style split of this signal.
    println!(
        "stepped(), Focus, app-style seconds: focused {} calm {} neither {} no_reading {}",
        app.focused, app.calm, app.neither, app.no_reading
    );
    let clean_from_10 = lines[9..].iter().all(|line| line["app_clean"] == true);
    println!("stepped(): app_clean true in every line from second 10: {clean_from_10}");
    // Pinned after measuring (2026-12-19), with the plain loop above as the other route:
    // every segment of this signal is usable, and its ratios give "focused" except in the
    // 8 seconds listed below, which are "calm".
    assert!(clean_from_10);
    assert_eq!(
        app,
        StateSeconds {
            focused: 143,
            calm: 8,
            no_reading: 9,
            no_index: 9,
            ..StateSeconds::default()
        }
    );
    let spans = {
        // Runs of the app-style label, as (first second, last second, label).
        let mut runs: Vec<(u64, u64, String)> = Vec::new();
        for line in &lines {
            let label = line["app_state"].as_str().unwrap().to_string();
            let n = line["second"].as_u64().unwrap();
            match runs.last_mut() {
                Some(run) if run.2 == label => run.1 = n,
                _ => runs.push((n, n, label)),
            }
        }
        runs
    };
    println!("stepped(), Focus, app-style label by second: {spans:?}");
    let expected_spans = [
        (1, 9, "no_reading"),
        (10, 11, "calm"),
        (12, 28, "focused"),
        (29, 31, "calm"),
        (32, 48, "focused"),
        (49, 51, "calm"),
        (52, 160, "focused"),
    ];
    assert_eq!(spans.len(), expected_spans.len());
    for (found, expected) in spans.iter().zip(expected_spans) {
        assert_eq!((found.0, found.1, found.2.as_str()), expected);
    }

    let long = longest(&lines);
    assert_eq!((long.own.focused, long.own.calm), (44, 0));
    // The app-style runs, against a plain loop.
    let (mut best, mut run) = (0u64, 0u64);
    for line in &lines {
        run = if line["app_state"] == "focused" {
            run + 1
        } else {
            0
        };
        best = best.max(run);
    }
    assert_eq!(long.app.focused, best);

    assert_eq!(category(&lines[0], Measure::Own), Category::Baseline);
    assert_eq!(category(&lines[60], Measure::Own), Category::Neither);
    assert_eq!(category(&lines[69], Measure::Own), Category::Focused);
    assert_eq!(category(&lines[0], Measure::App), Category::NoReading);
}

#[test]
fn scores_follow_the_method() {
    let lines = lines();
    let with_app: Vec<&Value> = lines.iter().filter(|l| !l["app"].is_null()).collect();
    assert_eq!(with_app.len(), 151);
    let calm: Vec<Option<f64>> = lines.iter().map(|l| l["app"]["calm"].as_f64()).collect();
    let focus: Vec<Option<f64>> = lines.iter().map(|l| l["app"]["focus"].as_f64()).collect();
    let not_clean = with_app.iter().filter(|l| l["app_clean"] == false).count() as u64;
    let expected = Scores {
        calm: score(&calm, CALM_LEVEL),
        focus: score(&focus, FOCUS_LEVEL),
        counted_s: 151,
        not_clean_s: not_clean,
    };
    assert_eq!(scores(&lines), expected);
    println!("stepped(), Focus, scores: {expected:?}");
    // Pinned after measuring (2026-12-19); the plain loops above are the other route.
    assert_eq!((expected.calm, expected.focus), (Some(72), Some(95)));
    assert_eq!(expected.not_clean_s, 0);

    let worn = direct(&signals::worn(), Config::new(SessionKind::Focus));
    assert_eq!(
        scores(&worn),
        Scores {
            calm: Some(73),
            focus: Some(57),
            counted_s: 30,
            not_clean_s: 30
        }
    );
    assert_eq!(scores(&[]), Scores::default());
}

#[test]
fn record_only_is_unassigned_after_the_baseline() {
    let lines = direct(&signals::stepped(), Config::new(SessionKind::RecordOnly));
    let seconds = count(&lines);
    assert_eq!(
        seconds.own,
        StateSeconds {
            baseline: 60,
            unassigned: 100,
            no_index: 5,
            ..StateSeconds::default()
        }
    );
    assert_eq!(
        seconds.app,
        StateSeconds {
            unassigned: 160,
            no_index: 9,
            ..StateSeconds::default()
        }
    );
    assert_eq!(category(&lines[100], Measure::Own), Category::Unassigned);
    assert_eq!(category(&lines[100], Measure::App), Category::Unassigned);
}

/// A stretch from `start_s` to `end_s` on the session timeline of a one-part session.
fn stretch(label: &str, start_s: f64, end_s: Option<f64>) -> TaskStretch {
    let at = |s: f64| SampleRef {
        part: 1,
        sample: (s * 250.0).round() as u64,
    };
    TaskStretch {
        label: Some(label.to_string()),
        start: at(start_s),
        start_s,
        end: end_s.map(at),
        end_s,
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
fn two_tasks_share_the_session() {
    let lines = lines();
    let tasks = [
        stretch("write", 0.0, Some(90.0)),
        stretch("read", 90.0, None),
    ];
    let totals = by_task(&tasks, &lines, 160.0);
    assert_eq!(totals.len(), 2);
    let (write, read) = (&totals[0], &totals[1]);
    assert_eq!(write.label.as_deref(), Some("write"));
    assert_eq!((write.stretches, write.seconds), (1, 90.0));
    assert_eq!(
        write.state.own,
        StateSeconds {
            baseline: 60,
            neither: 9,
            focused: 21,
            no_index: 5,
            ..StateSeconds::default()
        }
    );
    assert_eq!(write.state.app.no_index, 9);
    assert_eq!(read.label.as_deref(), Some("read"));
    assert_eq!((read.stretches, read.seconds), (1, 70.0));
    assert_eq!(
        read.state.own,
        StateSeconds {
            focused: 23,
            neither: 47,
            ..StateSeconds::default()
        }
    );
    assert_eq!(read.state.app.no_index, 0);
    assert_eq!(add(write.state.app, read.state.app), count(&lines).app);
    // Each task's scores are those of its own lines.
    assert_eq!(write.scores, scores(&lines[..90]));
    assert_eq!(read.scores, scores(&lines[90..]));

    let stretches = by_stretch(&tasks, &lines, 160.0);
    assert_eq!(stretches.len(), 2);
    assert_eq!((stretches[0].start_s, stretches[0].end_s), (0.0, 90.0));
    assert_eq!((stretches[1].start_s, stretches[1].end_s), (90.0, 160.0));
    assert_eq!(stretches[1].state, read.state);
}

#[test]
fn a_label_used_twice_is_added_up() {
    let lines = lines();
    let tasks = [
        stretch("write", 0.0, Some(40.0)),
        stretch("read", 40.0, Some(100.0)),
        stretch("write", 100.0, Some(160.0)),
    ];
    let totals = by_task(&tasks, &lines, 160.0);
    assert_eq!(totals.len(), 2);
    let (write, read) = (&totals[0], &totals[1]);
    assert_eq!(write.label.as_deref(), Some("write"));
    assert_eq!((write.stretches, write.seconds), (2, 100.0));
    assert_eq!(
        write.state.own,
        StateSeconds {
            baseline: 40,
            focused: 13,
            neither: 47,
            no_index: 5,
            ..StateSeconds::default()
        }
    );
    assert_eq!((read.stretches, read.seconds), (1, 60.0));
    assert_eq!(
        read.state.own,
        StateSeconds {
            baseline: 20,
            neither: 9,
            focused: 31,
            ..StateSeconds::default()
        }
    );
    assert_eq!(by_stretch(&tasks, &lines, 160.0).len(), 3);
}

#[test]
fn a_boundary_inside_a_second() {
    let lines = lines();
    let tasks = [
        stretch("write", 0.0, Some(90.4)),
        stretch("read", 90.4, None),
    ];
    let totals = by_task(&tasks, &lines, 160.0);
    assert_eq!(totals[0].state.own.focused, 22);
    assert_eq!(totals[1].state.own.focused, 22);
    assert_eq!(totals[0].seconds + totals[1].seconds, 160.0);
    // With no stretch at all there is nothing to count under.
    assert!(by_task(&[], &lines, 160.0).is_empty());
    let all: Seconds = count(&lines);
    assert_eq!(add(totals[0].state.own, totals[1].state.own), all.own);
}

#[test]
fn the_lines_a_running_session_keeps_give_the_same_summary() {
    for kind in [
        SessionKind::Focus,
        SessionKind::Meditation,
        SessionKind::RecordOnly,
    ] {
        let mut whole = direct(&signals::stepped(), Config::new(kind));
        whole.extend(
            direct(&signals::worn(), Config::new(kind))
                .into_iter()
                .map(|mut l| {
                    l["second"] = (l["second"].as_u64().unwrap() + 400).into();
                    l
                }),
        );
        let kept: Vec<Value> = whole.iter().map(slim).collect();
        assert_eq!(count(&kept), count(&whole));
        assert_eq!(
            count_with_gaps(&kept, 600.0),
            count_with_gaps(&whole, 600.0)
        );
        assert_eq!(scores(&kept), scores(&whole));
        assert_eq!(longest(&kept), longest(&whole));
        let tasks = [
            stretch("write", 0.0, Some(90.5)),
            stretch("read", 90.5, None),
        ];
        assert_eq!(
            by_task(&tasks, &kept, 600.0),
            by_task(&tasks, &whole, 600.0)
        );
        assert_eq!(
            by_stretch(&tasks, &kept, 600.0),
            by_stretch(&tasks, &whole, 600.0)
        );
        // What is kept is a small part of the line.
        let size = |lines: &[Value]| lines.iter().map(|l| l.to_string().len()).sum::<usize>();
        assert!(
            size(&kept) * 5 < size(&whole),
            "{} of {}",
            size(&kept),
            size(&whole)
        );
    }
}
