#![cfg(feature = "analysis")]

mod common;

use common::signals::{app_tones, desk, rows, tone, white_noise, worn};
use open_eno::analysis::appstyle::{
    band_bins, band_pass, forward_backward, score, zone, AppStyle, AppValues, Section, Zone,
    CALM_LEVEL, FFT_SAMPLES, FFT_STEP_SAMPLES, FOCUS_LEVEL, GAMMA_UPPER_HZ, PASS_BAND_HZ, SECTIONS,
    TRIM_SAMPLES, WINDOW_SAMPLES,
};
use open_eno::analysis::pipeline::{Analyzer, Config, Metrics};
use open_eno::analysis::quality::Contact;
use open_eno::analysis::spectrum::Complex;
use open_eno::analysis::state::{SessionKind, State};
use std::f64::consts::TAU;

fn assert_near(actual: f64, expected: f64, tolerance: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{what}: {actual} is not within {tolerance} of {expected}"
    );
}

fn assert_relative(actual: f64, expected: f64, tolerance: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= tolerance * expected.abs(),
        "{what}: {actual} is not within {tolerance} (relative) of {expected}"
    );
}

/// The magnitude at `hz` of the twelve sections one after the other: the
/// product of `gain (1 − e^(−2iw)) / (1 + a1 e^(−iw) + a2 e^(−2iw))` at
/// `w = 2π hz / 250`.
fn response(sections: &[Section; 12], hz: f64) -> f64 {
    let w = TAU * hz / 250.0;
    let e1 = Complex::new(0.0, -w).exp();
    let e2 = Complex::new(0.0, -2.0 * w).exp();
    sections
        .iter()
        .map(|s| (s.gain * (1.0 - e2) / (1.0 + s.a1 * e1 + s.a2 * e2)).norm())
        .product()
}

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

/// Every value of `rows` through `f`.
fn mapped(rows: &[[f64; 4]], f: impl Fn(f64) -> f64) -> Vec<[f64; 4]> {
    rows.iter().map(|row| row.map(&f)).collect()
}

/// The six numbers `tones_give_their_shares` expects of `app_tones`.
const TONES: [f64; 6] = [
    0.177824216,
    0.333333204,
    0.377824210,
    0.111018370,
    0.882244164,
    2.124706182,
];

/// Asserts theta, alpha, beta, gamma, calm and focus, each within `tolerance`.
fn assert_values(values: &AppValues, expected: &[f64; 6], tolerance: f64, what: &str) {
    let actual = [
        values.theta,
        values.alpha,
        values.beta,
        values.gamma,
        values.calm.unwrap(),
        values.focus.unwrap(),
    ];
    let names = ["theta", "alpha", "beta", "gamma", "calm", "focus"];
    for i in 0..6 {
        assert_near(
            actual[i],
            expected[i],
            tolerance,
            &format!("{what}, {}", names[i]),
        );
    }
}

fn calm_values(lines: &[Metrics]) -> Vec<Option<f64>> {
    lines
        .iter()
        .map(|line| line.app.as_ref().and_then(|a| a.calm))
        .collect()
}

fn focus_values(lines: &[Metrics]) -> Vec<Option<f64>> {
    lines
        .iter()
        .map(|line| line.app.as_ref().and_then(|a| a.focus))
        .collect()
}

// The response at the two edges is given to nine places, as the other
// frequencies are; it is 1/sqrt(2) there.
#[allow(clippy::approx_constant)]
#[test]
fn the_filter_is_the_butterworth_design() {
    assert_eq!(WINDOW_SAMPLES, 2500);
    assert_eq!(TRIM_SAMPLES, 125);
    assert_eq!(FFT_SAMPLES, 750);
    assert_eq!(FFT_STEP_SAMPLES, 250);
    assert_eq!(SECTIONS, 12);
    assert_eq!(PASS_BAND_HZ, (0.5, 45.0));
    assert_eq!(GAMMA_UPPER_HZ, 45.0);
    assert_eq!(CALM_LEVEL, 1.3);
    assert_eq!(FOCUS_LEVEL, 0.4);

    // scipy.signal.butter(12, [0.5, 45], "bandpass", fs=250, output="sos"),
    // the denominators of its sections sorted by the angle of their poles.
    let expected = [
        (-1.9747492317801, 0.9749114742403),
        (-1.9765653376425, 0.9767268380748),
        (-1.9800036971737, 0.9801639776847),
        (-1.9847408574464, 0.9848998517326),
        (-1.9904050038313, 0.9905630563188),
        (-1.9966292674469, 0.9967870277393),
        (-0.4678313524815, 0.0587172328821),
        (-0.4812316826220, 0.0945339333938),
        (-0.5102456343749, 0.1705532901248),
        (-0.5598082536777, 0.2968704995400),
        (-0.6389214218509, 0.4925357086704),
        (-0.7636524003257, 0.7924218680115),
    ];
    let sections = band_pass();
    for (i, (section, (a1, a2))) in sections.iter().zip(expected).enumerate() {
        assert_near(section.a1, a1, 1e-12, &format!("section {i}, a1"));
        assert_near(section.a2, a2, 1e-12, &format!("section {i}, a2"));
        assert_near(
            section.gain,
            0.426301740699,
            1e-10,
            &format!("section {i}, gain"),
        );
    }
    let product: f64 = sections.iter().map(|s| s.gain).product();
    assert_relative(product, 3.602510637152e-5, 1e-9, "product of the gains");

    assert_near(response(&sections, 0.25), 0.000223176397, 1e-8, "0.25 Hz");
    assert_near(response(&sections, 0.5), 0.707106781, 1e-8, "0.5 Hz");
    assert_near(response(&sections, 45.0), 0.707106781, 1e-8, "45 Hz");
    assert_near(response(&sections, 10.0), 1.0, 1e-8, "10 Hz");
    assert_near(response(&sections, 30.0), 0.999995864, 1e-8, "30 Hz");
    assert_near(response(&sections, 60.0), 0.008503011, 1e-8, "60 Hz");
}

#[test]
fn forward_backward_of_an_impulse() {
    let mut x = vec![0.0; 2500];
    x[1250] = 1.0;
    let y = forward_backward(&band_pass(), &x);
    assert_eq!(y.len(), 2500);
    assert_near(y[1250], 0.356241507, 1e-6, "index 1250");
    assert_near(y[125], -0.000172477, 1e-6, "index 125");
    assert_near(y[2374], 0.000227483, 1e-6, "index 2374");
}

#[test]
fn band_edges_follow_the_added_up_axis() {
    assert_eq!(band_bins(4.0, 8.0), 12..25);
    assert_eq!(band_bins(8.0, 13.0), 25..39);
    assert_eq!(band_bins(13.0, 30.0), 39..91);
    assert_eq!(band_bins(30.0, GAMMA_UPPER_HZ), 91..135);
    assert_eq!(band_bins(30.0, 55.0), 91..165);
}

#[test]
fn tones_give_their_shares() {
    let app = AppStyle::new();
    let x = app_tones(10);
    // Without the filter the shares would be 8/45, 1/3, 17/45 and 1/9.
    assert_values(&app.second(&x).unwrap(), &TONES, 1e-6, "as given");
    let scaled = mapped(&x, |v| v * 1024.0);
    assert_values(&app.second(&scaled).unwrap(), &TONES, 1e-6, "times 1024");
    let offset = mapped(&x, |v| v + 5000.0);
    assert_values(&app.second(&offset).unwrap(), &TONES, 1e-6, "plus 5000");

    let c3_a2: Vec<f64> = x.iter().map(|row| row[3] - row[0]).collect();
    let shares = app.shares(&c3_a2).unwrap();
    assert_near(shares.theta, 0.333472, 1e-5, "C3 − A2, theta");
    assert!(shares.alpha < 1e-6, "C3 − A2, alpha: {}", shares.alpha);
    assert_near(shares.beta, 0.333472, 1e-5, "C3 − A2, beta");
    assert_near(shares.gamma, 0.333055, 1e-5, "C3 − A2, gamma");
}

#[test]
fn a_tone_on_an_edge_goes_to_the_lower_band() {
    // With exact half-open edges the two numbers of each pair would be the
    // other way round.
    let app = AppStyle::new();
    let zeros = vec![0.0; 2500];
    let on_edge = |hz: f64| {
        let t = tone(&[(hz, 10.0)], 0.0, 2500);
        app.second(&rows(&zeros, &t, &t, &t)).unwrap()
    };
    let eight = on_edge(8.0);
    assert_near(eight.theta, 0.866532, 1e-5, "8 Hz, theta");
    assert_near(eight.alpha, 0.133468, 1e-5, "8 Hz, alpha");
    let thirty = on_edge(30.0);
    assert_near(thirty.beta, 0.866533, 1e-5, "30 Hz, beta");
    assert_near(thirty.gamma, 0.133467, 1e-5, "30 Hz, gamma");
}

#[test]
fn noise_gives_its_computed_values() {
    let app = AppStyle::new();
    let x = white_noise(3, 2500);
    let values = app.second(&x).unwrap();
    let expected = [
        0.100417654,
        0.119003836,
        0.453748229,
        0.326830280,
        0.262268431,
        4.518610126,
    ];
    assert_values(&values, &expected, 1e-6, "noise");
    for factor in [0.01, 100.0] {
        let scaled = app.second(&mapped(&x, |v| v * factor)).unwrap();
        let what = format!("times {factor}");
        assert_near(scaled.calm.unwrap(), expected[4], 1e-6, &what);
        assert_near(scaled.focus.unwrap(), expected[5], 1e-6, &what);
    }
}

#[test]
fn no_value_without_a_whole_finite_window() {
    let app = AppStyle::new();
    assert_eq!(app.second(&white_noise(3, 2499)), None);
    assert_eq!(app.second(&white_noise(3, 2501)), None);
    let x = white_noise(3, 2500);
    assert!(app.second(&x).is_some());

    let mut nan = x.clone();
    nan[1000][2] = f64::NAN;
    assert_eq!(app.second(&nan), None);
    let mut infinite = x.clone();
    infinite[2000][3] = f64::INFINITY;
    assert_eq!(app.second(&infinite), None);

    let mut same_ears = x.clone();
    for row in &mut same_ears {
        row[1] = row[0];
    }
    assert_eq!(app.second(&same_ears), None);
    assert_eq!(app.second(&vec![[0.0; 4]; 2500]), None);
}

// Expected values from a separate numpy and scipy implementation of the
// method (scipy.signal.sosfilt from zero state, forwards and backwards).
#[test]
fn an_offset_on_one_channel_leaves_a_start_up_transient() {
    // 5000 µV added to C4 only. An offset on all four cancels in every
    // derivation (`tones_give_their_shares`); this one stays in C4 − A2.
    // The filter starts from zero state at both ends, so the step it sees
    // there rings for longer than the half second that is trimmed, and the
    // values move: focus by 0.015. A second implementation with another
    // filter structure differed from these numbers by up to 3.2e-7.
    let app = AppStyle::new();
    let mut x = app_tones(10);
    for row in &mut x {
        row[2] += 5000.0;
    }
    let expected = [
        0.178641385,
        0.333365826,
        0.376907373,
        0.111085415,
        0.884476797,
        2.109854739,
    ];
    let values = app.second(&x).unwrap();
    assert_values(&values, &expected, 1e-5, "C4 plus 5000");
    assert!((values.focus.unwrap() - TONES[5]).abs() > 0.01);

    // The derivation alone: 10 Hz at amplitude 10 and 20 Hz at 20 would
    // give alpha 0.2 and beta 0.8; the transient adds a little to theta.
    let c4_a2: Vec<f64> = x.iter().map(|row| row[2] - row[0]).collect();
    let shares = app.shares(&c4_a2).unwrap();
    assert_near(shares.theta, 0.002451511, 1e-5, "C4 − A2, theta");
    assert_near(shares.alpha, 0.200097722, 1e-5, "C4 − A2, alpha");
    assert_near(shares.beta, 0.797249631, 1e-5, "C4 − A2, beta");
    assert_near(shares.gamma, 0.000201137, 1e-5, "C4 − A2, gamma");
}

// Expected values from the same separate implementation.
#[test]
fn a_flat_channel_beside_a_live_a2_still_gives_values() {
    // C3 is 0.0 throughout and A2 is noise. The method has no rejection and
    // looks at C3 − A2 only, which is then A2 turned over: it has a spread
    // and shares like any other signal, so there are values. They say
    // nothing about C3. Only the line knows that the sensor is off.
    let app = AppStyle::new();
    let flat_c3 = |n: usize| -> Vec<[f64; 4]> {
        let mut x = white_noise(3, n);
        for row in &mut x {
            row[3] = 0.0;
        }
        x
    };
    let x = flat_c3(2500);
    let expected = [
        0.097491036,
        0.112418641,
        0.453761416,
        0.336328908,
        0.247748347,
        4.654391172,
    ];
    assert_values(&app.second(&x).unwrap(), &expected, 1e-6, "C3 flat");

    let c3_a2: Vec<f64> = x.iter().map(|row| row[3] - row[0]).collect();
    let a2: Vec<f64> = x.iter().map(|row| row[0]).collect();
    let (turned, plain) = (app.shares(&c3_a2).unwrap(), app.shares(&a2).unwrap());
    assert_near(turned.theta, plain.theta, 1e-12, "theta");
    assert_near(turned.alpha, plain.alpha, 1e-12, "alpha");
    assert_near(turned.beta, plain.beta, 1e-12, "beta");
    assert_near(turned.gamma, plain.gamma, 1e-12, "gamma");
    assert_near(plain.theta, 0.091786662, 1e-6, "A2, theta");
    assert_near(plain.gamma, 0.344617053, 1e-6, "A2, gamma");

    // In the line the values are there, marked not clean, and give no
    // label: the contact class of C3 is off in every segment.
    let lines = run(SessionKind::Focus, &flat_c3(10000));
    assert_eq!(lines.len(), 40);
    for line in &lines {
        let n = line.second;
        assert_eq!(line.app.is_some(), n >= 10, "second {n}");
        assert!(!line.app_clean, "second {n}");
        assert_eq!(line.app_state, Some(State::NoReading), "second {n}");
        if n >= 2 {
            assert_eq!(line.contact.unwrap()[3], Contact::Off, "second {n}");
        }
    }
    let first = at(&lines, 10).app.as_ref().unwrap();
    assert_values(first, &expected, 1e-6, "second 10");
    let last = at(&lines, 40).app.as_ref().unwrap();
    assert_near(last.calm.unwrap(), 0.346380762, 1e-6, "second 40, calm");
    assert_near(last.focus.unwrap(), 4.424560551, 1e-6, "second 40, focus");
}

#[test]
fn the_score_counts_seconds_at_or_above_the_level() {
    assert_eq!(
        score(
            &[Some(1.3), Some(1.29), None, Some(f64::NAN), Some(2.0)],
            1.3
        ),
        Some(67)
    );
    // 12.5 goes up.
    let mut eight = vec![Some(1.0); 7];
    eight.push(Some(1.3));
    assert_eq!(score(&eight, 1.3), Some(13));
    assert_eq!(score(&[Some(0.4), Some(0.39)], 0.4), Some(50));
    assert_eq!(score(&[], 1.3), None);
    assert_eq!(score(&[None, Some(f64::NAN)], 1.3), None);

    assert_eq!(zone(100), Zone::Above);
    assert_eq!(zone(70), Zone::Above);
    assert_eq!(zone(69), Zone::In);
    assert_eq!(zone(40), Zone::In);
    assert_eq!(zone(39), Zone::Below);
    assert_eq!(zone(0), Zone::Below);
    assert_eq!(serde_json::to_value(Zone::Above).unwrap(), "above");
    assert_eq!(serde_json::to_value(Zone::In).unwrap(), "in");
    assert_eq!(serde_json::to_value(Zone::Below).unwrap(), "below");
}

#[test]
fn the_line_carries_the_app_style_values() {
    let x = app_tones(40);
    let lines = run(SessionKind::Focus, &x);
    assert_eq!(lines.len(), 40);
    for line in &lines {
        let n = line.second;
        if n <= 9 {
            assert_eq!(line.app, None, "second {n}");
            assert!(!line.app_clean, "second {n}");
            assert_eq!(line.app_state, Some(State::NoReading), "second {n}");
        } else {
            let what = format!("second {n}");
            assert_values(line.app.as_ref().unwrap(), &TONES, 1e-6, &what);
            assert!(line.app_clean, "second {n}");
            // Focus is at its level, calm is not.
            assert_eq!(line.app_state, Some(State::Focused), "second {n}");
        }
    }

    let record_only = run(SessionKind::RecordOnly, &x);
    assert_eq!(record_only.len(), 40);
    for (line, focus_line) in record_only.iter().zip(&lines) {
        let n = line.second;
        assert_eq!(line.app, focus_line.app, "second {n}");
        assert_eq!(line.app_state, None, "second {n}");
    }

    let mut analyzer = Analyzer::new(Config::new(SessionKind::Focus));
    let mut pieces = Vec::new();
    for (i, piece) in x.chunks(7).enumerate() {
        pieces.extend(analyzer.push(i as u64 * 7, piece).unwrap());
    }
    assert_eq!(pieces, lines);
}

#[test]
fn noise_scores_focus_100_and_calm_0() {
    // Bands of white noise are in proportion to their widths, so focus sits
    // near 4 and calm near 0.3 at any level.
    let x = white_noise(5, 15000);
    for kind in [SessionKind::Focus, SessionKind::Meditation] {
        let lines = run(kind, &x);
        assert_eq!(lines.len(), 60);
        assert_eq!(lines.iter().filter(|line| line.app.is_some()).count(), 51);
        for line in &lines {
            let n = line.second;
            assert_eq!(line.app.is_some(), n >= 10, "second {n}");
            if n >= 10 {
                assert!(line.app_clean, "second {n}");
                assert_eq!(line.app_state, Some(State::Focused), "second {n}");
            }
        }
        let first = at(&lines, 10).app.as_ref().unwrap();
        assert_near(first.calm.unwrap(), 0.292488505, 1e-6, "second 10, calm");
        assert_near(first.focus.unwrap(), 4.291788253, 1e-6, "second 10, focus");
        let last = at(&lines, 60).app.as_ref().unwrap();
        assert_near(last.calm.unwrap(), 0.261718583, 1e-6, "second 60, calm");
        assert_near(last.focus.unwrap(), 3.981630858, 1e-6, "second 60, focus");

        let calm = calm_values(&lines);
        let focus = focus_values(&lines);
        assert_eq!((calm.len(), focus.len()), (60, 60));
        assert_eq!(score(&calm, CALM_LEVEL), Some(0));
        assert_eq!(score(&focus, FOCUS_LEVEL), Some(100));
    }
}

#[test]
fn a_gap_costs_ten_seconds_of_app_values() {
    let x = white_noise(5, 15000);
    let mut analyzer = Analyzer::new(Config::new(SessionKind::Focus));
    let mut lines = analyzer.push(0, &x[..5000]).unwrap();
    lines.extend(analyzer.push(5010, &x[5010..]).unwrap());
    assert_eq!(lines.len(), 60);
    for line in &lines {
        let n = line.second;
        let none = (1..=9).contains(&n) || (21..=30).contains(&n);
        assert_eq!(line.app.is_none(), none, "second {n}");
        assert_eq!(line.app_clean, line.app.is_some(), "second {n}");
    }
}

#[test]
fn the_worn_recording_is_scored_and_marked_not_clean() {
    let lines = run(SessionKind::Focus, &worn());
    assert_eq!(lines.len(), 39);
    for line in &lines {
        let n = line.second;
        assert_eq!(line.app.is_some(), n >= 10, "second {n}");
        assert!(!line.app_clean, "second {n}");
        assert_eq!(line.app_state, Some(State::NoReading), "second {n}");
    }
    for (n, calm, focus) in [
        (10, 3.725096, 0.387643),
        (25, 2.304573, 0.528792),
        (39, 1.604383, 0.362053),
    ] {
        let app = at(&lines, n).app.as_ref().unwrap();
        assert_relative(app.calm.unwrap(), calm, 1e-3, &format!("second {n}, calm"));
        assert_relative(
            app.focus.unwrap(),
            focus,
            1e-3,
            &format!("second {n}, focus"),
        );
    }
    let theta = at(&lines, 10).app.as_ref().unwrap().theta;
    assert_relative(theta, 0.352870, 1e-3, "second 10, theta");

    let calm = calm_values(&lines);
    let focus = focus_values(&lines);
    let at_or_above = |values: &[Option<f64>], level: f64| {
        values.iter().flatten().filter(|v| **v >= level).count()
    };
    assert_eq!(calm.iter().flatten().count(), 30);
    assert_eq!(at_or_above(&calm, CALM_LEVEL), 22);
    assert_eq!(score(&calm, CALM_LEVEL), Some(73));
    assert_eq!(focus.iter().flatten().count(), 30);
    assert_eq!(at_or_above(&focus, FOCUS_LEVEL), 17);
    assert_eq!(score(&focus, FOCUS_LEVEL), Some(57));
}

#[test]
fn the_desk_recording_is_scored_and_marked_not_clean() {
    // A headset lying on a desk: nothing is worn, and the method still gives
    // a calm score of 99.
    let lines = run(SessionKind::Focus, &desk());
    assert_eq!(lines.len(), 374);
    for line in &lines {
        let n = line.second;
        assert_eq!(line.app.is_some(), n >= 10, "second {n}");
        assert!(!line.app_clean, "second {n}");
        assert_eq!(line.app_state, Some(State::NoReading), "second {n}");
    }
    for (n, calm, focus) in [
        (10, 0.561717, 0.904308),
        (100, 1.672244, 0.311423),
        (374, 4.093657, 0.563728),
    ] {
        let app = at(&lines, n).app.as_ref().unwrap();
        assert_relative(app.calm.unwrap(), calm, 1e-3, &format!("second {n}, calm"));
        assert_relative(
            app.focus.unwrap(),
            focus,
            1e-3,
            &format!("second {n}, focus"),
        );
    }

    let calm = calm_values(&lines);
    let focus = focus_values(&lines);
    let at_or_above = |values: &[Option<f64>], level: f64| {
        values.iter().flatten().filter(|v| **v >= level).count()
    };
    assert_eq!(calm.iter().flatten().count(), 365);
    assert_eq!(at_or_above(&calm, CALM_LEVEL), 363);
    assert_eq!(score(&calm, CALM_LEVEL), Some(99));
    assert_eq!(focus.iter().flatten().count(), 365);
    assert_eq!(at_or_above(&focus, FOCUS_LEVEL), 157);
    assert_eq!(score(&focus, FOCUS_LEVEL), Some(43));
}
