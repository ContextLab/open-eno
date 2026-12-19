#![cfg(feature = "analysis")]

//! The state rule on signals whose statistics are known: an hour of noise,
//! which should be labelled almost nowhere, and noise in which the power of
//! one band is tripled for two minutes, which should be labelled soon.
//! The hour-long runs take tens of seconds each in a debug build.

mod common;

use common::signals::{add_burst, planted_sine, white_noise};
use open_eno::analysis::appstyle::{score, CALM_LEVEL, FOCUS_LEVEL};
use open_eno::analysis::pipeline::{Analyzer, Config, Metrics};
use open_eno::analysis::state::{SessionKind, State};

/// The lines of `rows` pushed in one call, starting at sample 0.
fn run(kind: SessionKind, rows: &[[f64; 4]]) -> Vec<Metrics> {
    Analyzer::new(Config::new(kind)).push(0, rows).unwrap()
}

/// The line of second `n` (from 1).
fn at(lines: &[Metrics], n: u64) -> &Metrics {
    let line = &lines[n as usize - 1];
    assert_eq!(line.second, n);
    line
}

fn assert_near(actual: f64, expected: f64, tolerance: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{what}: {actual} is not within {tolerance} of {expected}"
    );
}

/// The seconds from `from` on whose state is `state`.
fn count(lines: &[Metrics], from: u64, state: State) -> usize {
    lines
        .iter()
        .filter(|line| line.second >= from && line.state == Some(state))
        .count()
}

/// Asserts that the state of every second from `first` to `last` is `state`.
fn assert_states(lines: &[Metrics], first: u64, last: u64, state: State) {
    for n in first..=last {
        assert_eq!(at(lines, n).state, Some(state), "second {n}");
    }
}

/// The lines of `x` in a focus session with the indices from `to` up to
/// `from` lost.
fn with_gap(x: &[[f64; 4]], to: usize, from: usize) -> Vec<Metrics> {
    let mut analyzer = Analyzer::new(Config::new(SessionKind::Focus));
    let mut lines = analyzer.push(0, &x[..to]).unwrap();
    lines.extend(analyzer.push(from as u64, &x[from..]).unwrap());
    assert_eq!(lines.len(), 480);
    lines
}

#[test]
fn an_hour_of_noise_is_labelled_in_under_5_percent_of_its_seconds() {
    // 5 % of the 3540 seconds after the baseline.
    const MOST: usize = 177;
    for (seed, kind) in [
        (1, SessionKind::Focus),
        (1, SessionKind::Meditation),
        (2, SessionKind::Focus),
    ] {
        let what = format!("seed {seed}, {kind:?}");
        let lines = run(kind, &white_noise(seed, 900000));
        assert_eq!(lines.len(), 3600, "{what}");
        for line in &lines {
            let n = line.second;
            assert_eq!(line.baseline.is_some(), n == 60, "{what}, second {n}");
            if n >= 61 {
                // Nothing is gated.
                assert!(line.focus_z.is_some(), "{what}, second {n}");
            }
        }
        let focused = count(&lines, 61, State::Focused);
        let calm = count(&lines, 61, State::Calm);
        assert!(focused <= MOST, "{what}: {focused} seconds are Focused");
        assert!(calm <= MOST, "{what}: {calm} seconds are Calm");
        // The bound is the requirement. What these two fixed signals gave
        // when the rule was written is none at all; it is pinned so that a
        // drift is seen.
        assert_eq!((focused, calm), (0, 0), "{what}");

        if (seed, kind) != (1, SessionKind::Focus) {
            continue;
        }
        let baseline = at(&lines, 60).baseline.as_ref().unwrap();
        assert_near(baseline.focus.median, -0.214660, 1e-4, "focus median");
        assert_near(baseline.focus.sd, 0.082826, 1e-4, "focus sd");
        assert_eq!(baseline.focus.n, 55);
        assert_near(baseline.calm.median, -0.823916, 1e-4, "calm median");
        assert_near(baseline.calm.sd, 0.084539, 1e-4, "calm sd");
        assert_near(baseline.muscle_median, 1.306401, 1e-4, "muscle median");
        assert_near(at(&lines, 100).focus_z.unwrap(), 0.5191, 1e-3, "focus z");
        assert_near(at(&lines, 100).calm_z.unwrap(), 1.1639, 1e-3, "calm z");

        // The app-style scores of the same hour: noise scores calm 0 and
        // focus 100 by that method.
        let app_calm: Vec<Option<f64>> = lines
            .iter()
            .map(|line| line.app.as_ref().and_then(|a| a.calm))
            .collect();
        let app_focus: Vec<Option<f64>> = lines
            .iter()
            .map(|line| line.app.as_ref().and_then(|a| a.focus))
            .collect();
        assert_eq!(score(&app_calm, CALM_LEVEL), Some(0));
        assert_eq!(score(&app_focus, FOCUS_LEVEL), Some(100));
    }
}

#[test]
fn a_tripling_of_13_to_20_hz_is_focused_within_20_s() {
    let lines = run(SessionKind::Focus, &planted_sine(1, 16.0, 2.89));
    assert_eq!(lines.len(), 480);
    for n in 1..=300 {
        assert_ne!(at(&lines, n).state, Some(State::Focused), "second {n}");
    }
    assert_states(&lines, 320, 420, State::Focused);
    assert_states(&lines, 440, 480, State::Neither);
    let z = at(&lines, 330).focus_z.unwrap();
    assert!(z > 8.0, "{z}");
}

#[test]
fn a_tripling_of_8_to_13_hz_is_calm_within_20_s() {
    let lines = run(SessionKind::Meditation, &planted_sine(1, 10.0, 2.455));
    assert_eq!(lines.len(), 480);
    for n in 1..=300 {
        assert_ne!(at(&lines, n).state, Some(State::Calm), "second {n}");
    }
    assert_states(&lines, 320, 420, State::Calm);
    assert_states(&lines, 440, 480, State::Neither);
}

#[test]
fn a_burst_above_30_hz_is_gated_and_the_state_is_held() {
    // A 38 Hz sine wave in seconds 341 to 360, while the focus index is on.
    // It lies outside 13 to 20 Hz, so it would not raise the focus index
    // without the gate either: what is pinned here is the gate and the hold.
    let mut x = planted_sine(1, 16.0, 2.89);
    add_burst(&mut x, 85000, 90000);
    let lines = run(SessionKind::Focus, &x);
    assert_eq!(lines.len(), 480);
    // The burst is in the 10 s window from second 341 to second 369.
    for n in 341..=369 {
        let line = at(&lines, n);
        assert!(line.focus.is_some(), "second {n}");
        assert_eq!(line.focus_z, None, "second {n}");
        assert_eq!(line.state, Some(State::NoReading), "second {n}");
    }
    // 29 seconds without a z, under the limit of 30: the latch was kept.
    assert_eq!(at(&lines, 340).state, Some(State::Focused));
    assert_eq!(at(&lines, 370).state, Some(State::Focused));
}

#[test]
fn a_burst_inside_the_baseline_is_left_out_of_it() {
    // A 38 Hz sine wave in seconds 21 to 30. At second 60, 36 of the 55
    // values pass the gate, so the baseline stays open until 45 do.
    let mut x = white_noise(1, 120000);
    add_burst(&mut x, 5000, 7500);
    let lines = run(SessionKind::Focus, &x);
    assert_eq!(lines.len(), 480);
    for line in &lines {
        let n = line.second;
        assert_eq!(line.in_baseline, n <= 69, "second {n}");
        assert_eq!(line.baseline.is_some(), n == 69, "second {n}");
        let expected = if n <= 69 { None } else { Some(State::Neither) };
        assert_eq!(line.state, expected, "second {n}");
    }
    assert_eq!(at(&lines, 69).baseline.as_ref().unwrap().focus.n, 45);
}

#[test]
fn a_latch_does_not_outlive_a_long_gap() {
    let x = planted_sine(1, 16.0, 2.89);
    // 40 s lost: 41 seconds without a reading, over the limit of 30, so the
    // index has to turn on again.
    let lines = with_gap(&x, 85000, 95000);
    assert_states(&lines, 345, 385, State::NoReading);
    assert_states(&lines, 386, 394, State::Neither);
    assert_states(&lines, 395, 432, State::Focused);

    // 10 s lost: 11 seconds without a reading, and the index is still on.
    let lines = with_gap(&x, 85000, 87500);
    assert_states(&lines, 345, 355, State::NoReading);
    assert_states(&lines, 356, 432, State::Focused);
}

#[test]
fn a_line_is_small() {
    let lines = run(SessionKind::Focus, &white_noise(1, 75000));
    assert_eq!(lines.len(), 300);
    let mut total = 0;
    for line in &lines {
        let n = line.second;
        let bytes = serde_json::to_string(line).unwrap().len();
        total += bytes;
        // A line between two computations of the links.
        if !(n >= 40 && n % 5 == 0) {
            assert!(bytes <= 1300, "second {n}: {bytes} bytes");
        }
    }
    // Under 1400 bytes a line on average: 5 MB an hour.
    let mean = total as f64 / 300.0;
    assert!(mean < 1400.0, "{mean} bytes a line on average");
}
