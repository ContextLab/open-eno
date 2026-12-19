#![cfg(feature = "analysis")]

mod common;

use common::damaged_capture;
use common::signals::{add_burst, lagged_noise, steady, stepped, white_noise, worn};
use common::temp::TempDir;
use open_eno::analysis::pipeline::{AnalysisError, Analyzer, Config, Metrics};
use open_eno::analysis::quality::Contact;
use open_eno::analysis::state::{SessionKind, State};
use open_eno::chunk::Chunker;
use open_eno::record::RecordingWriter;
use open_eno::replay::Recording;

/// The lines of `rows` pushed in one call, starting at sample 0.
fn run(config: Config, rows: &[[f64; 4]]) -> Vec<Metrics> {
    Analyzer::new(config).push(0, rows).unwrap()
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

/// Asserts that the seconds run 1, 2, 3, ... up to `count`.
fn assert_seconds(lines: &[Metrics], count: usize) {
    assert_eq!(lines.len(), count);
    for (i, line) in lines.iter().enumerate() {
        assert_eq!(line.second, i as u64 + 1);
    }
}

/// Every number in `value`, with the path to it.
fn numbers(value: &serde_json::Value, path: String, found: &mut Vec<(String, f64)>) {
    match value {
        serde_json::Value::Number(n) => found.push((path, n.as_f64().unwrap())),
        serde_json::Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                numbers(item, format!("{path}[{i}]"), found);
            }
        }
        serde_json::Value::Object(fields) => {
            for (name, item) in fields {
                numbers(item, format!("{path}.{name}"), found);
            }
        }
        _ => {}
    }
}

/// Asserts that no `f64` of the lines is NaN or infinite: the fields
/// themselves, and the numbers of the lines read back through
/// `serde_json::to_value`. A NaN becomes `null` in JSON, so the fields that
/// are not optional are also checked to be numbers there.
fn assert_all_finite(lines: &[Metrics]) {
    for line in lines {
        let n = line.second;
        assert!(line.usable_fraction.is_finite(), "second {n}");
        for value in [
            line.focus,
            line.calm,
            line.muscle,
            line.focus_z,
            line.calm_z,
        ]
        .into_iter()
        .flatten()
        {
            assert!(value.is_finite(), "second {n}: {value}");
        }
        if let Some(power) = &line.band_power {
            for bands in power.average_reference.iter().chain(&power.central) {
                assert!(
                    bands.theta.is_finite() && bands.alpha.is_finite() && bands.beta.is_finite(),
                    "second {n}: {bands:?}"
                );
            }
        }
        if let Some(app) = &line.app {
            let shares = [app.theta, app.alpha, app.beta, app.gamma];
            for value in shares.into_iter().chain(app.calm).chain(app.focus) {
                assert!(value.is_finite(), "second {n}: {app:?}");
            }
        }
        if let Some(baseline) = &line.baseline {
            for stats in [baseline.focus, baseline.calm] {
                assert!(stats.median.is_finite() && stats.sd.is_finite());
            }
            assert!(baseline.muscle_median.is_finite(), "second {n}");
        }
        let json = serde_json::to_value(line).unwrap();
        assert!(json["usable_fraction"].is_number(), "second {n}");
        if let Some(links) = &line.links {
            for band in ["theta", "alpha", "beta"] {
                assert!(json["links"]["threshold"][band].is_number(), "second {n}");
                for pair in 0..6 {
                    assert!(
                        json["links"]["value"][band][pair].is_number(),
                        "second {n}, {band}, pair {pair}: {links:?}"
                    );
                }
            }
        }
        let mut found = Vec::new();
        numbers(&json, String::new(), &mut found);
        assert!(!found.is_empty());
        for (path, value) in found {
            assert!(value.is_finite(), "second {n}, {path}: {value}");
        }
    }
}

#[test]
fn a_new_config_has_the_documented_values() {
    let config = Config::new(SessionKind::Focus);
    assert_eq!(config.kind, SessionKind::Focus);
    assert_eq!(config.mains.hz(), 60.0);
    assert_eq!(config.baseline_seconds, 60);
    assert_eq!(config.thresholds, Default::default());
    assert_eq!(config.numbers, Default::default());
    assert_eq!(config.link_seed, 0);
    // The configuration can be written next to the lines.
    let json = serde_json::to_value(&config).unwrap();
    assert_eq!(json["kind"], "focus");
    assert_eq!(json["mains"], 60.0);
    assert_eq!(json["baseline_seconds"], 60);
    assert_eq!(json["link_seed"], 0);
}

// The expected values are given to six places, as the others are; some of
// them are the logarithm of 2 or of 10.
#[allow(clippy::approx_constant)]
#[test]
fn a_steady_signal_gives_its_known_indices() {
    let lines = run(Config::new(SessionKind::RecordOnly), &steady(40));
    assert_seconds(&lines, 40);
    for line in &lines {
        let n = line.second;
        let expected = if n <= 9 { (n - 1) as f64 / 9.0 } else { 1.0 };
        assert_eq!(line.usable_fraction, expected, "second {n}");
        assert_eq!(line.focus.is_some(), n >= 6, "second {n}");
        assert_eq!(line.calm.is_some(), n >= 6, "second {n}");
        assert_eq!(line.band_power.is_some(), n >= 6, "second {n}");
        assert_eq!(line.state, None, "second {n}");
        // Rule 7 gives the first links at second 40, the last line here.
        assert_eq!(line.links.is_some(), n == 40, "second {n}");
        if n >= 12 {
            assert_near(line.focus.unwrap(), -2.250480, 1e-4, "focus");
            assert_near(line.calm.unwrap(), 0.361337, 1e-4, "calm");
            // Nothing lies between 30 and 45 Hz: the level is the floor.
            assert_near(line.muscle.unwrap(), -2.302585, 1e-6, "muscle");
            let power = line.band_power.as_ref().unwrap();
            assert_near(power.central[1].alpha, 199.970, 0.01, "C3 alpha");
            assert_near(power.central[0].beta, 199.811, 0.01, "C4 beta");
            assert_eq!(line.contact, Some([Contact::Good; 4]), "second {n}");
        }
    }
    let links = at(&lines, 40).links.as_ref().unwrap();
    assert_eq!((links.window_end_s, links.segments), (40, 39));
    // Second 1 has no segment yet; from second 2 there is one.
    assert_eq!(at(&lines, 1).contact, None);
    assert!(at(&lines, 2).contact.is_some());
    assert_all_finite(&lines);
}

#[test]
fn how_the_samples_are_split_changes_nothing() {
    let x = steady(40);
    let whole = run(Config::new(SessionKind::RecordOnly), &x);
    let mut analyzer = Analyzer::new(Config::new(SessionKind::RecordOnly));
    let mut pieces = Vec::new();
    for (i, piece) in x.chunks(7).enumerate() {
        pieces.extend(analyzer.push(i as u64 * 7, piece).unwrap());
    }
    assert_eq!(pieces, whole);
}

fn states(lines: &[Metrics]) -> Vec<Option<State>> {
    lines.iter().map(|line| line.state).collect()
}

// The expected values are given to six places, as the others are; some of
// them are the logarithm of 2 or of 10.
#[allow(clippy::approx_constant)]
#[test]
fn states_follow_the_rule() {
    let x = stepped();
    let lines = run(Config::new(SessionKind::Focus), &x);
    assert_seconds(&lines, 160);
    for line in &lines {
        let n = line.second;
        assert_eq!(line.in_baseline, n <= 60, "second {n}");
        // The baseline is in the line of the second at which it closed only.
        assert_eq!(line.baseline.is_some(), n == 60, "second {n}");
        let expected = match n {
            1..=60 => None,
            61..=69 => Some(State::Neither),
            70..=113 => Some(State::Focused),
            _ => Some(State::Neither),
        };
        assert_eq!(line.state, expected, "second {n}");
        assert_eq!(line.focus_z.is_some(), n > 60, "second {n}");
        assert_eq!(line.calm_z.is_some(), n > 60, "second {n}");
        if let Some(baseline) = &line.baseline {
            assert_near(baseline.focus.median, -3.390600, 1e-4, "focus median");
            assert_near(baseline.focus.sd, 0.136245, 1e-4, "focus sd");
            assert_near(baseline.calm.median, 1.231182, 1e-4, "calm median");
            assert_near(baseline.calm.sd, 0.019278, 1e-4, "calm sd");
            assert_near(baseline.muscle_median, -2.302585, 1e-4, "muscle median");
        }
    }
    assert_eq!(at(&lines, 60).baseline.as_ref().unwrap().focus.n, 55);

    // The calm index falls when beta rises, so only the focus latch is on.
    let meditation = run(Config::new(SessionKind::Meditation), &x);
    assert_eq!(states(&meditation), states(&lines));

    let record_only = run(Config::new(SessionKind::RecordOnly), &x);
    assert_seconds(&record_only, 160);
    assert!(record_only.iter().all(|line| line.state.is_none()));
    assert!(at(&record_only, 70).focus_z.unwrap() > 10.0);
    assert_all_finite(&lines);
}

/// The lines of `steady(40)` with samples 5000 to 5009 lost.
fn short_gap_lines() -> Vec<Metrics> {
    let x = steady(40);
    let mut analyzer = Analyzer::new(Config::new(SessionKind::RecordOnly));
    let mut lines = analyzer.push(0, &x[..5000]).unwrap();
    lines.extend(analyzer.push(5010, &x[5010..]).unwrap());
    lines
}

#[test]
fn a_short_gap_costs_the_two_segments_it_touches() {
    let lines = short_gap_lines();
    assert_seconds(&lines, 40);
    for line in &lines {
        let n = line.second;
        let expected = match n {
            1..=9 => (n - 1) as f64 / 9.0,
            21 | 30 => 8.0 / 9.0,
            22..=29 => 7.0 / 9.0,
            _ => 1.0,
        };
        assert_eq!(line.usable_fraction, expected, "second {n}");
        // Segments 19 and 20 hold the lost samples and have no contact.
        assert_eq!(
            line.contact.is_none(),
            [1, 21, 22].contains(&n),
            "second {n}"
        );
    }
    assert_near(at(&lines, 22).focus.unwrap(), -2.250480, 1e-3, "focus");
}

#[test]
fn a_long_gap_is_no_reading_and_is_not_filled_in() {
    let x = stepped();
    let mut analyzer = Analyzer::new(Config::new(SessionKind::Focus));
    let mut lines = analyzer.push(0, &x[..30000]).unwrap();
    assert_eq!(lines.len(), 120);
    lines.extend(analyzer.push(37500, &x[37500..]).unwrap());
    assert_seconds(&lines, 160);
    for n in 125..=155 {
        let line = at(&lines, n);
        assert_eq!(line.focus, None, "second {n}");
        assert_eq!(line.calm, None, "second {n}");
        assert_eq!(line.band_power, None, "second {n}");
        assert_eq!(line.focus_z, None, "second {n}");
        assert_eq!(line.state, Some(State::NoReading), "second {n}");
    }
    for n in (121..=124).chain(156..=160) {
        assert_eq!(at(&lines, n).state, Some(State::Neither), "second {n}");
        assert!(at(&lines, n).focus.is_some(), "second {n}");
    }
    assert_eq!(at(&lines, 130).contact, None);
    assert_eq!(at(&lines, 130).usable_fraction, 0.0);
    assert_all_finite(&lines);
}

#[test]
fn a_late_start_keeps_the_baseline_open() {
    let x = stepped();
    let lines = Analyzer::new(Config::new(SessionKind::Focus))
        .push(13750, &x[13750..])
        .unwrap();
    assert_seconds(&lines, 160);
    for line in &lines {
        let n = line.second;
        if n <= 55 {
            assert_eq!(line.usable_fraction, 0.0, "second {n}");
            assert_eq!(line.contact, None, "second {n}");
        }
        assert_eq!(line.focus.is_some(), n >= 61, "second {n}");
        // 45 values are needed, and the first is at second 61.
        assert_eq!(line.in_baseline, n <= 105, "second {n}");
        assert_eq!(line.baseline.is_some(), n == 105, "second {n}");
        if n <= 105 {
            assert_eq!(line.state, None, "second {n}");
        }
    }
    assert_eq!(at(&lines, 106).state, Some(State::Neither));
}

#[test]
fn a_dead_channel_gives_no_reading_and_no_nan() {
    let mut one_dead = steady(80);
    for row in &mut one_dead {
        row[3] = 0.0;
    }
    let all_dead = vec![[0.0; 4]; 80 * 250];
    for (x, off) in [(one_dead, vec![3]), (all_dead, vec![0, 1, 2, 3])] {
        let lines = run(Config::new(SessionKind::Focus), &x);
        assert_seconds(&lines, 80);
        for line in &lines {
            let n = line.second;
            assert_eq!(line.focus, None, "second {n}");
            assert_eq!(line.calm, None, "second {n}");
            assert_eq!(line.band_power, None, "second {n}");
            assert_eq!(line.usable_fraction, 0.0, "second {n}");
            assert_eq!(line.state, None, "second {n}");
            assert!(line.in_baseline, "second {n}");
            assert_eq!(line.baseline, None, "second {n}");
            assert_eq!(line.links, None, "second {n}");
            if n >= 2 {
                let contact = line.contact.unwrap();
                for sensor in 0..4 {
                    assert_eq!(
                        contact[sensor] == Contact::Off,
                        off.contains(&sensor),
                        "second {n}, sensor {sensor}: {contact:?}"
                    );
                }
            }
        }
        assert_all_finite(&lines);
    }
}

/// `lagged_noise(1, 15000)` with every value multiplied by 5.
fn noise() -> Vec<[f64; 4]> {
    lagged_noise(1, 15000)
        .into_iter()
        .map(|row| row.map(|v| v * 5.0))
        .collect()
}

fn link_config() -> Config {
    Config::new(SessionKind::RecordOnly).with_link_seed(7)
}

/// The two lagged pairs, A2–A1 and A1–C3, and nothing else.
const LAGGED_PAIRS: [bool; 6] = [true, false, false, false, true, false];

#[test]
fn links_wait_forty_seconds_then_move_every_five() {
    let lines = run(link_config(), &noise());
    assert_seconds(&lines, 60);
    for line in &lines {
        let n = line.second;
        // Only the line of a second at which links were computed has them.
        assert_eq!(line.links.is_some(), n >= 40 && n % 5 == 0, "second {n}");
        if let Some(links) = &line.links {
            assert_eq!(links.window_end_s, n, "second {n}");
            assert_eq!(links.segments, 39, "second {n}");
        }
    }
    let first = at(&lines, 40).links.as_ref().unwrap();
    assert_near(first.value.alpha[0], 0.702, 0.01, "A2-A1");
    assert_near(first.value.alpha[4], 0.689, 0.01, "A1-C3");
    assert_near(first.value.alpha[2], 0.0, 0.02, "A2-C3");
    assert!(first.drawn.alpha[0] && first.drawn.alpha[4] && !first.drawn.alpha[2]);
    assert_near(first.threshold.alpha, 0.0759, 0.002, "alpha threshold");
    for n in [40, 60] {
        let links = at(&lines, n).links.as_ref().unwrap();
        assert_eq!(links.window_end_s, n);
        for (band, drawn) in [
            ("theta", links.drawn.theta),
            ("alpha", links.drawn.alpha),
            ("beta", links.drawn.beta),
        ] {
            assert_eq!(drawn, LAGGED_PAIRS, "second {n}, {band}: {links:?}");
        }
    }
    // A line between two computations does not repeat the links.
    assert_eq!(at(&lines, 44).links, None);
    assert_ne!(at(&lines, 45).links, at(&lines, 40).links);
    assert_all_finite(&lines);
}

#[test]
fn a_sample_that_is_not_finite_costs_its_segments_and_nothing_after() {
    let clean = run(Config::new(SessionKind::RecordOnly), &steady(40));
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        // One sample of C4, in segments 19 and 20.
        let mut x = steady(40);
        x[5005][2] = bad;
        let lines = run(Config::new(SessionKind::RecordOnly), &x);
        assert_seconds(&lines, 40);
        for line in &lines {
            let n = line.second;
            let expected = match n {
                1..=9 => (n - 1) as f64 / 9.0,
                21 | 30 => 8.0 / 9.0,
                22..=29 => 7.0 / 9.0,
                _ => 1.0,
            };
            assert_eq!(line.usable_fraction, expected, "{bad}, second {n}");
            let contact = [Contact::Good, Contact::Good, Contact::Off, Contact::Good];
            if n == 21 || n == 22 {
                // The sample was received, so its sensor has a class: off.
                assert_eq!(line.contact, Some(contact), "{bad}, second {n}");
            } else if n >= 12 {
                assert_eq!(line.contact, Some([Contact::Good; 4]), "{bad}, second {n}");
            }
            if n >= 12 {
                assert_near(line.focus.unwrap(), -2.250480, 1e-3, "focus");
                assert_near(line.calm.unwrap(), 0.361337, 1e-3, "calm");
            }
        }
        // Before the sample nothing differs; once its two segments have left
        // the window the lines are close to the clean ones again.
        assert_eq!(lines[..20], clean[..20], "{bad}");
        for n in 31..=40 {
            let (line, clean) = (at(&lines, n), at(&clean, n));
            assert_near(line.focus.unwrap(), clean.focus.unwrap(), 1e-3, "focus");
            let (power, clean) = (line.band_power.as_ref(), clean.band_power.as_ref());
            for sensor in 0..4 {
                assert_near(
                    power.unwrap().average_reference[sensor].alpha,
                    clean.unwrap().average_reference[sensor].alpha,
                    0.05,
                    "alpha",
                );
            }
        }
        assert_all_finite(&lines);
    }
}

#[test]
fn a_sample_that_is_not_finite_stays_out_of_the_links() {
    let clean = run(link_config(), &noise());
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        // One sample of A1, which is in both lagged pairs.
        let mut x = noise();
        x[5005][1] = bad;
        let lines = run(link_config(), &x);
        assert_seconds(&lines, 60);
        let links = at(&lines, 40).links.as_ref().unwrap();
        // Segments 19 and 20 are left out; the other 37 are enough.
        assert_eq!(links.segments, 37, "{bad}");
        let clean_links = at(&clean, 40).links.as_ref().unwrap();
        for (band, drawn) in [
            ("theta", links.drawn.theta),
            ("alpha", links.drawn.alpha),
            ("beta", links.drawn.beta),
        ] {
            assert_eq!(drawn, LAGGED_PAIRS, "{bad}, {band}: {links:?}");
        }
        // The pairs of A1 keep their values: they are not set to zero.
        for pair in [0, 4] {
            assert_near(
                links.value.alpha[pair],
                clean_links.value.alpha[pair],
                0.05,
                "alpha",
            );
        }
        // At second 60 the window is segments 20 to 58: one is left out.
        assert_eq!(at(&lines, 60).links.as_ref().unwrap().segments, 38, "{bad}");
        assert_all_finite(&lines);
    }

    // Ten samples 500 apart put 20 of the 39 segments out of use: with 19
    // left there are no links, as with any window of fewer than 30.
    let mut x = noise();
    for i in 0..10 {
        x[2505 + 500 * i][1] = f64::NAN;
    }
    let lines = run(link_config(), &x);
    assert_seconds(&lines, 60);
    assert_eq!(at(&lines, 40).links, None);
    assert_eq!(at(&lines, 44).links, None);
    assert_eq!(at(&lines, 55).links, None);
    // At second 60 the window is segments 20 to 58, of which 20 to 28 are
    // out of use: 30 are left, the fewest that give links.
    assert_eq!(at(&lines, 60).links.as_ref().unwrap().segments, 30);
    assert_all_finite(&lines);
}

#[test]
fn a_gap_leaves_its_segments_out_of_the_links() {
    // Samples 2600 to 2899 are lost, which takes out segments 9 to 11.
    let x = noise();
    let mut analyzer = Analyzer::new(link_config());
    let mut lines = analyzer.push(0, &x[..2600]).unwrap();
    lines.extend(analyzer.push(2900, &x[2900..]).unwrap());
    assert_seconds(&lines, 60);
    assert_eq!(at(&lines, 40).links.as_ref().unwrap().segments, 36);
    assert_eq!(at(&lines, 50).links.as_ref().unwrap().segments, 37);
    assert_eq!(at(&lines, 55).links.as_ref().unwrap().segments, 39);
}

#[test]
fn the_worn_recording_has_no_usable_second_under_the_provisional_thresholds() {
    let lines = run(Config::new(SessionKind::Focus), &worn());
    assert_seconds(&lines, 39);
    for line in &lines {
        let n = line.second;
        assert_eq!(line.focus, None, "second {n}");
        assert_eq!(line.band_power, None, "second {n}");
        assert_eq!(line.state, None, "second {n}");
        assert_eq!(line.links, None, "second {n}");
        assert_eq!(line.usable_fraction, 0.0, "second {n}");
        if n >= 2 {
            assert_eq!(line.contact.unwrap()[0], Contact::Off, "second {n}");
        }
    }
    assert_all_finite(&lines);
}

#[test]
fn a_real_damaged_stream_goes_through_by_chunks() {
    let mut chunker = Chunker::new(25);
    let mut chunks = chunker.push(&damaged_capture(), 1_795_000_000.0);
    chunks.extend(chunker.finish());
    let mut analyzer = Analyzer::new(Config::new(SessionKind::Focus));
    let mut lines = Vec::new();
    for chunk in &chunks {
        lines.extend(analyzer.push_chunk(chunk).unwrap());
    }
    let last = chunks.last().unwrap();
    let end = last.first_sample + last.data.len() as u64;
    assert_seconds(&lines, (end / 250) as usize);
    assert!(lines.len() >= 39);
    // Samples 1000 to 1002 were lost between two chunks or inside one;
    // either way segments 3 and 4 hold a lost sample and have no contact.
    assert_eq!(at(&lines, 5).contact, None);
    assert_eq!(at(&lines, 6).contact, None);
    assert!(at(&lines, 4).contact.is_some());
    assert!(at(&lines, 7).contact.is_some());
    assert_all_finite(&lines);
}

#[test]
fn a_chunk_with_samples_lost_inside_it_is_lost_whole() {
    let x = steady(40);
    // 3 samples were lost somewhere in rows that span 5000 to 5028: the
    // chunk says how many, not where.
    let chunk = |first_sample: u64, lost: u64, data: &[[f64; 4]]| open_eno::chunk::Chunk {
        index: 0,
        first_sample,
        time: 0.0,
        lost,
        data: data.to_vec(),
    };
    let mut by_chunk = Analyzer::new(Config::new(SessionKind::RecordOnly));
    let mut lines = by_chunk.push_chunk(&chunk(0, 0, &x[..5000])).unwrap();
    lines.extend(
        by_chunk
            .push_chunk(&chunk(5000, 3, &x[5003..5028]))
            .unwrap(),
    );
    lines.extend(by_chunk.push_chunk(&chunk(5028, 0, &x[5028..])).unwrap());

    let mut by_push = Analyzer::new(Config::new(SessionKind::RecordOnly));
    let mut expected = by_push.push(0, &x[..5000]).unwrap();
    expected.extend(by_push.push(5028, &x[5028..]).unwrap());
    assert_seconds(&lines, 40);
    assert_eq!(lines, expected);

    // Lost before the chunk only: its rows are used.
    let mut by_chunk = Analyzer::new(Config::new(SessionKind::RecordOnly));
    let mut lines = by_chunk.push_chunk(&chunk(0, 0, &x[..5000])).unwrap();
    lines.extend(by_chunk.push_chunk(&chunk(5010, 10, &x[5010..])).unwrap());
    assert_eq!(lines, short_gap_lines());

    // A chunk from before the next expected sample is refused.
    assert_eq!(
        by_chunk.push_chunk(&chunk(9999, 0, &x[9999..])),
        Err(AnalysisError::OutOfOrder {
            expected: 10000,
            got: 9999
        })
    );
}

#[test]
fn samples_must_not_go_backwards() {
    let x = steady(3);
    let mut analyzer = Analyzer::new(Config::new(SessionKind::RecordOnly));
    assert_eq!(analyzer.push(0, &x[..500]).unwrap().len(), 2);
    let error = analyzer.push(499, &x[..10]).unwrap_err();
    assert_eq!(
        error,
        AnalysisError::OutOfOrder {
            expected: 500,
            got: 499
        }
    );
    assert_eq!(
        error.to_string(),
        "samples out of order: expected index 500 or later, got 499"
    );
    let _: &dyn std::error::Error = &error;
    let lines = analyzer.push(500, &x[500..750]).unwrap();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].second, 3);
    // The refused call changed nothing: the lines are those of one push.
    assert_eq!(lines[0], run(Config::new(SessionKind::RecordOnly), &x)[2]);
}

#[test]
fn skipped_indices_are_lost_also_when_no_rows_follow() {
    let x = steady(4);
    let mut analyzer = Analyzer::new(Config::new(SessionKind::RecordOnly));
    assert_eq!(analyzer.push(0, &x[..600]).unwrap().len(), 2);
    // Indices 600 to 749 are lost: second 3 is complete and its segment,
    // segment 1, holds lost samples.
    let lines = analyzer.push(750, &[]).unwrap();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].second, 3);
    assert_eq!(lines[0].contact, None);
    assert_eq!(lines[0].usable_fraction, 1.0 / 9.0);
    assert_eq!(
        analyzer.push(749, &x[749..]),
        Err(AnalysisError::OutOfOrder {
            expected: 750,
            got: 749
        })
    );
    // Nothing is pushed and nothing is skipped: no line and no change.
    assert_eq!(analyzer.push(750, &[]).unwrap(), Vec::new());
    assert_eq!(analyzer.push(750, &x[750..]).unwrap().len(), 1);
}

#[test]
fn a_recording_with_losses_at_its_start_and_end_is_pushed_run_by_run() {
    let dir = TempDir::new("analysis-recording-ends");
    let meta = RecordingWriter::create(&dir, None, 1_795_000_000.25)
        .unwrap()
        .close()
        .unwrap();
    let x = steady(8);
    // Samples 0 to 99 and the last 300 were lost.
    let recording = Recording {
        meta,
        markers: Vec::new(),
        data: x[100..1700].to_vec(),
        lost_runs: vec![(0, 100), (1700, 300)],
    };
    let mut by_recording = Analyzer::new(Config::new(SessionKind::RecordOnly));
    let lines = by_recording.push_recording(&recording).unwrap();
    let expected = Analyzer::new(Config::new(SessionKind::RecordOnly))
        .push(100, &x[100..1700])
        .unwrap();
    // The rows end in second 7, so there are 6 lines: the samples lost
    // after the last row complete no second.
    assert_seconds(&lines, 6);
    assert_eq!(lines, expected);
    // A second recording cannot follow on the same analyzer.
    assert_eq!(
        by_recording.push_recording(&recording),
        Err(AnalysisError::OutOfOrder {
            expected: 1700,
            got: 100
        })
    );
}

#[test]
fn a_recording_is_pushed_run_by_run() {
    let dir = TempDir::new("analysis-recording");
    let meta = RecordingWriter::create(&dir, None, 1_795_000_000.25)
        .unwrap()
        .close()
        .unwrap();
    let x = steady(40);
    let mut data = x[..5000].to_vec();
    data.extend_from_slice(&x[5010..]);
    let recording = Recording {
        meta,
        markers: Vec::new(),
        data,
        lost_runs: vec![(5000, 10)],
    };
    let lines = Analyzer::new(Config::new(SessionKind::RecordOnly))
        .push_recording(&recording)
        .unwrap();
    assert_eq!(lines, short_gap_lines());
}

/// `steady(40)` with samples 5000 to 5009 lost and an electrode offset on
/// each channel, tens of millivolts, that is different after the gap.
#[test]
fn an_electrode_offset_that_moves_across_a_gap_does_not_ring() {
    let before = [30_000.0, -20_000.0, 10_000.0, 45_000.0];
    let after = [31_000.0, -20_500.0, 25_000.0, 40_000.0];
    let x: Vec<[f64; 4]> = steady(40)
        .into_iter()
        .enumerate()
        .map(|(i, row)| {
            let offset = if i < 5000 { before } else { after };
            std::array::from_fn(|c| row[c] + offset[c])
        })
        .collect();
    let mut analyzer = Analyzer::new(Config::new(SessionKind::RecordOnly));
    let mut lines = analyzer.push(0, &x[..5000]).unwrap();
    lines.extend(analyzer.push(5010, &x[5010..]).unwrap());
    let clean = short_gap_lines();
    assert_seconds(&lines, 40);
    for (line, clean) in lines.iter().zip(&clean) {
        let n = line.second;
        assert_eq!(line.usable_fraction, clean.usable_fraction, "second {n}");
        assert_eq!(line.contact, clean.contact, "second {n}");
        assert_eq!(line.focus.is_some(), clean.focus.is_some(), "second {n}");
        if let (Some(focus), Some(calm)) = (line.focus, line.calm) {
            assert_near(focus, clean.focus.unwrap(), 1e-7, "focus");
            assert_near(calm, clean.calm.unwrap(), 1e-7, "calm");
        }
    }
    // The segments after the gap are used again at once.
    assert_eq!(at(&lines, 23).contact, Some([Contact::Good; 4]));
    assert_eq!(at(&lines, 31).usable_fraction, 1.0);
}

#[test]
fn a_chunk_with_a_loss_inside_it_is_lost_over_its_whole_span() {
    let x = steady(40);
    // The chunk spans samples 4990 to 5017, across the end of second 20;
    // 3 of them were lost at a place the chunk does not record.
    let chunk = open_eno::chunk::Chunk {
        index: 1,
        first_sample: 4990,
        time: 0.0,
        lost: 3,
        data: x[4993..5018].to_vec(),
    };
    let mut analyzer = Analyzer::new(Config::new(SessionKind::RecordOnly));
    let mut lines = analyzer.push(0, &x[..4990]).unwrap();
    lines.extend(analyzer.push_chunk(&chunk).unwrap());
    lines.extend(analyzer.push(5018, &x[5018..]).unwrap());
    assert_seconds(&lines, 40);
    // Segments 18 (4500 to 4999), 19 and 20 overlap the span.
    for line in &lines {
        let n = line.second;
        assert_eq!(
            line.contact.is_none(),
            [1, 20, 21, 22].contains(&n),
            "second {n}"
        );
        let expected = match n {
            1..=9 => (n - 1) as f64 / 9.0,
            20 | 30 => 8.0 / 9.0,
            21 | 29 => 7.0 / 9.0,
            22..=28 => 6.0 / 9.0,
            _ => 1.0,
        };
        assert_eq!(line.usable_fraction, expected, "second {n}");
    }
    let mut by_push = Analyzer::new(Config::new(SessionKind::RecordOnly));
    let mut expected = by_push.push(0, &x[..4990]).unwrap();
    expected.extend(by_push.push(5018, &x[5018..]).unwrap());
    assert_eq!(lines, expected);
}

#[test]
fn a_gap_does_not_turn_an_index_off() {
    // Samples of seconds 81 to 90 are lost while the focus index is on.
    // A second without a reading leaves the latch as it was (the state
    // rule) for up to 30 seconds in a row; here there are 11, so the first
    // second with a reading again is Focused at once.
    let x = stepped();
    let mut analyzer = Analyzer::new(Config::new(SessionKind::Focus));
    let mut lines = analyzer.push(0, &x[..20000]).unwrap();
    lines.extend(analyzer.push(22500, &x[22500..]).unwrap());
    assert_seconds(&lines, 160);
    for line in &lines {
        let n = line.second;
        // Segments 79 to 89 hold lost samples: fewer than 5 of the last 9
        // are usable from second 85 to second 95.
        let expected = match n {
            1..=60 => None,
            61..=69 => Some(State::Neither),
            85..=95 => Some(State::NoReading),
            70..=113 => Some(State::Focused),
            _ => Some(State::Neither),
        };
        assert_eq!(line.state, expected, "second {n}");
        assert_eq!(
            line.focus.is_none(),
            (85..=95).contains(&n) || n <= 5,
            "second {n}"
        );
    }
}

#[test]
fn an_analyzer_can_start_part_way_through_a_stream() {
    const START: u64 = 123_456;
    let x = stepped();
    let from_zero = run(Config::new(SessionKind::Focus), &x);
    let mut analyzer = Analyzer::starting_at(Config::new(SessionKind::Focus), START);
    let mut lines = Vec::new();
    for (i, piece) in x.chunks(1000).enumerate() {
        lines.extend(analyzer.push(START + i as u64 * 1000, piece).unwrap());
    }
    // Second 1 begins at the first sample: no line for the time before it,
    // and the baseline closes at second 60 as it does from index 0.
    assert_seconds(&lines, 160);
    assert_eq!(lines, from_zero);
    assert!(at(&lines, 60).in_baseline && at(&lines, 60).baseline.is_some());
    assert!(!at(&lines, 61).in_baseline);

    // Samples from before the start are refused.
    let mut analyzer = Analyzer::starting_at(Config::new(SessionKind::Focus), START);
    assert_eq!(
        analyzer.push(START - 1, &x[..10]),
        Err(AnalysisError::OutOfOrder {
            expected: START,
            got: START - 1
        })
    );

    // A gap is placed by the indices given, as from index 0.
    let short = steady(40);
    let mut analyzer = Analyzer::starting_at(Config::new(SessionKind::RecordOnly), START);
    let mut lines = analyzer.push(START, &short[..5000]).unwrap();
    lines.extend(analyzer.push(START + 5010, &short[5010..]).unwrap());
    assert_eq!(lines, short_gap_lines());
}

#[test]
fn a_loss_inside_the_first_chunk_of_a_late_start_is_inside_it() {
    const START: u64 = 123_456;
    let x = steady(40);
    let chunk = |first_sample: u64, lost: u64, data: &[[f64; 4]]| open_eno::chunk::Chunk {
        index: 0,
        first_sample: START + first_sample,
        time: 0.0,
        lost,
        data: data.to_vec(),
    };
    // The first chunk spans 28 samples of which 3 were lost.
    let mut analyzer = Analyzer::starting_at(Config::new(SessionKind::RecordOnly), START);
    let mut lines = analyzer.push_chunk(&chunk(0, 3, &x[3..28])).unwrap();
    lines.extend(analyzer.push_chunk(&chunk(28, 0, &x[28..])).unwrap());
    let expected = Analyzer::new(Config::new(SessionKind::RecordOnly))
        .push(28, &x[28..])
        .unwrap();
    assert_seconds(&lines, 40);
    assert_eq!(lines, expected);
    // Segment 0 holds the lost span, segment 1 does not.
    assert_eq!(at(&lines, 2).contact, None);
    assert!(at(&lines, 3).contact.is_some());
}

#[test]
fn a_lost_run_longer_than_the_device_can_report_is_refused() {
    let x = steady(4);
    let limit = open_eno::analysis::pipeline::MAX_LOST_SAMPLES;
    assert_eq!(limit, 65_535);
    let mut analyzer = Analyzer::new(Config::new(SessionKind::RecordOnly));
    assert_eq!(
        analyzer.push(250 * 2_000_000, &[]),
        Err(AnalysisError::GapTooLong {
            lost: 500_000_000,
            limit
        })
    );
    let error = analyzer.push(limit + 1, &x).unwrap_err();
    assert_eq!(
        error.to_string(),
        "65536 samples lost in one run: at most 65535 can be skipped"
    );
    let chunk = open_eno::chunk::Chunk {
        index: 0,
        first_sample: 0,
        time: 0.0,
        lost: limit + 1,
        data: x[..25].to_vec(),
    };
    assert_eq!(
        analyzer.push_chunk(&chunk),
        Err(AnalysisError::GapTooLong {
            lost: limit + 1,
            limit
        })
    );
    // The refused calls changed nothing.
    assert_eq!(
        analyzer.push(0, &x).unwrap(),
        run(Config::new(SessionKind::RecordOnly), &x)
    );

    // The longest run that is taken: 65,535 samples, which completes at
    // most 263 seconds.
    let mut analyzer = Analyzer::new(Config::new(SessionKind::RecordOnly));
    assert_eq!(analyzer.push(0, &x[..249]).unwrap().len(), 0);
    let lines = analyzer.push(249 + limit, &[]).unwrap();
    assert_seconds(&lines, 263);
    assert!(lines.iter().all(|line| line.usable_fraction == 0.0));
    assert!(lines.iter().all(|line| line.contact.is_none()));
}

#[test]
fn a_line_reads_back_from_json() {
    // Lines with links, and lines with a baseline, z values and a state.
    let mut lines = run(link_config(), &noise());
    lines.extend(run(Config::new(SessionKind::Focus), &stepped()));
    assert!(lines.iter().any(|line| line.links.is_some()));
    assert!(lines.iter().any(|line| line.state == Some(State::Focused)));
    assert!(lines.iter().any(|line| line.contact.is_none()));
    for line in &lines {
        let text = serde_json::to_string(line).unwrap();
        let back: Metrics = serde_json::from_str(&text).unwrap();
        assert_eq!(&back, line, "second {}", line.second);
    }
}

#[test]
fn a_muscle_level_exactly_at_the_limit_passes_the_gate() {
    // `stepped()` has nothing from 30 to 45 Hz, so every second's muscle
    // level is the floor and so is the baseline's median. With a factor of
    // 1 the limit is that same number: every second is exactly at it, and
    // at the limit a second is kept, in the baseline and after it.
    let x = stepped();
    let mut config = Config::new(SessionKind::Focus);
    config.numbers.muscle_factor = 1.0;
    let at_the_limit = run(config, &x);
    let usual = run(Config::new(SessionKind::Focus), &x);
    assert_eq!(at_the_limit, usual);
    let baseline = at(&at_the_limit, 60).baseline.as_ref().unwrap();
    assert_eq!(at(&at_the_limit, 61).muscle, Some(baseline.muscle_median));
    assert_eq!(baseline.focus.n, 55);
    assert!(at(&at_the_limit, 61).focus_z.is_some());
}

/// 100 seconds of `white_noise(1, ..)` with a 38 Hz burst in seconds 71
/// to 75, pushed with the samples of seconds 81 to 90 lost.
fn burst_and_gap_lines(config: Config) -> Vec<Metrics> {
    let mut x = white_noise(1, 25000);
    add_burst(&mut x, 17500, 18750);
    let mut analyzer = Analyzer::new(config);
    let mut lines = analyzer.push(0, &x[..20000]).unwrap();
    lines.extend(analyzer.push(22500, &x[22500..]).unwrap());
    assert_seconds(&lines, 100);
    lines
}

/// Whether the line has indices and no z after the baseline: the muscle
/// gate left it out.
fn gated(line: &Metrics) -> bool {
    !line.in_baseline && line.focus.is_some() && line.focus_z.is_none()
}

#[test]
fn the_gate_is_at_the_factor_times_the_baseline_level() {
    // The burst is 5 s long, so a 10 s window holds at most half of it: the
    // power from 30 to 45 Hz rises to 3.2, 8.1, 13.1, 18.2 and 23.3 times
    // the baseline's median in seconds 71 to 75, stays near 26 times until
    // second 79 and falls again (24.1, 21.5, 18.0, 13.0, 6.4 in seconds 80
    // to 84; after that the lost samples leave no reading). A second is
    // gated above the factor. The seconds are those of a separate numpy
    // implementation of the rule.
    let seconds = |factor: f64| -> Vec<u64> {
        let mut config = Config::new(SessionKind::Focus);
        config.numbers.muscle_factor = factor;
        let lines = burst_and_gap_lines(config);
        lines
            .iter()
            .filter(|l| gated(l))
            .map(|l| l.second)
            .collect()
    };
    assert_eq!(seconds(2.0), (71..=84).collect::<Vec<u64>>());
    assert_eq!(seconds(10.0), (73..=83).collect::<Vec<u64>>());
    assert_eq!(seconds(20.0), (75..=81).collect::<Vec<u64>>());
    assert_eq!(seconds(30.0), Vec::<u64>::new());
}

#[test]
fn the_baseline_gate_is_at_the_factor_times_the_median_level() {
    // The burst of seconds 21 to 30 inside the baseline, as in
    // `a_burst_inside_the_baseline_is_left_out_of_it`: at second 60, 36 of
    // the 55 values pass a factor of 2, so the baseline waits until second
    // 69. The level reaches 45.8 times the median: at a factor of 20 the
    // baseline closes at second 61, at 30 it closes at second 60 with 48
    // values, and at 100 with all 55. The numbers are those of a separate
    // numpy implementation of the rule.
    let mut x = white_noise(1, 20000);
    add_burst(&mut x, 5000, 7500);
    let closes = |factor: f64| -> (u64, usize) {
        let mut config = Config::new(SessionKind::Focus);
        config.numbers.muscle_factor = factor;
        let lines = run(config, &x);
        let line = lines.iter().find(|l| l.baseline.is_some()).unwrap();
        (line.second, line.baseline.as_ref().unwrap().focus.n)
    };
    assert_eq!(closes(2.0), (69, 45));
    assert_eq!(closes(20.0), (61, 45));
    assert_eq!(closes(30.0), (60, 48));
    assert_eq!(closes(100.0), (60, 55));
}

#[test]
fn the_new_kinds_of_line_read_back_from_json() {
    let lines = burst_and_gap_lines(Config::new(SessionKind::Focus));
    let closing = at(&lines, 60);
    assert!(closing.baseline.is_some() && closing.links.is_some());
    assert!(closing.muscle.is_some());
    let with_links = at(&lines, 65);
    assert!(with_links.links.is_some() && with_links.baseline.is_none());
    let gated_line = at(&lines, 78);
    assert!(gated(gated_line) && gated_line.muscle.is_some());
    assert_eq!(gated_line.state, Some(State::NoReading));
    let no_reading = at(&lines, 90);
    assert_eq!(no_reading.focus, None);
    assert_eq!(no_reading.muscle, None);
    assert_eq!(no_reading.state, Some(State::NoReading));
    for line in &lines {
        let text = serde_json::to_string(line).unwrap();
        let back: Metrics = serde_json::from_str(&text).unwrap();
        assert_eq!(&back, line, "second {}", line.second);
    }
    assert_all_finite(&lines);
}

#[test]
fn the_mains_frequency_is_a_number_of_hz_in_json() {
    use open_eno::analysis::filter::Mains;
    for (mains, text) in [(Mains::Hz60, "60.0"), (Mains::Hz50, "50.0")] {
        assert_eq!(serde_json::to_string(&mains).unwrap(), text);
        assert_eq!(serde_json::from_str::<Mains>(text).unwrap(), mains);
    }
    assert_eq!(serde_json::from_str::<Mains>("60").unwrap(), Mains::Hz60);
    let error = serde_json::from_str::<Mains>("55.0").unwrap_err();
    assert!(error.to_string().contains("50 or 60"), "{error}");
    let config = Config::new(SessionKind::Focus).with_mains(Mains::Hz50);
    assert_eq!(serde_json::to_value(&config).unwrap()["mains"], 50.0);
}

/// The chunks the library's `Chunker` makes of `bytes`, 25 samples each,
/// and the sample index of every row it received, from a `Decoder` given
/// the same bytes.
fn real_chunks(bytes: &[u8]) -> (Vec<open_eno::chunk::Chunk>, Vec<u64>) {
    use open_eno::packet::{Decoder, Event};
    let mut chunker = Chunker::new(25);
    let mut chunks = chunker.push(bytes, 1_795_000_000.0);
    chunks.extend(chunker.finish());
    let mut decoder = Decoder::new();
    let mut events = decoder.push(bytes);
    events.extend(decoder.finish());
    let indices: Vec<u64> = events
        .into_iter()
        .filter_map(|event| match event {
            Event::Sample(sample) => Some(sample.index),
            Event::Lost { .. } => None,
        })
        .collect();
    assert_eq!(
        chunks.iter().map(|c| c.data.len()).sum::<usize>(),
        indices.len()
    );
    (chunks, indices)
}

/// Whether samples were lost among the rows of each chunk, from the true
/// index of every row.
fn lost_inside(chunks: &[open_eno::chunk::Chunk], indices: &[u64]) -> Vec<bool> {
    let mut at = 0;
    chunks
        .iter()
        .map(|chunk| {
            let rows = &indices[at..at + chunk.data.len()];
            at += chunk.data.len();
            assert_eq!(rows[0], chunk.first_sample);
            rows[rows.len() - 1] - rows[0] != rows.len() as u64 - 1
        })
        .collect()
}

/// The lines of the chunks from `from` on, given to an analyzer that starts
/// at the first of them with `push_chunk`; and the lines of the same rows
/// given by their true indices with `push`, leaving out the chunks that
/// lost samples among their rows. No call may fail.
fn by_chunk_and_by_index(
    chunks: &[open_eno::chunk::Chunk],
    inside: &[bool],
    from: usize,
) -> (Vec<Metrics>, Vec<Metrics>) {
    let start = chunks[from].first_sample;
    let config = || Config::new(SessionKind::Focus);
    let mut by_chunk = Analyzer::starting_at(config(), start);
    let mut by_index = Analyzer::starting_at(config(), start);
    let (mut lines, mut expected) = (Vec::new(), Vec::new());
    for (i, chunk) in chunks.iter().enumerate().skip(from) {
        let taken = by_chunk.push_chunk(chunk);
        assert!(
            taken.is_ok(),
            "chunk {i} at {}: {taken:?}",
            chunk.first_sample
        );
        lines.extend(taken.unwrap());
        if !inside[i] {
            expected.extend(by_index.push(chunk.first_sample, &chunk.data).unwrap());
        }
    }
    (lines, expected)
}

#[test]
fn a_real_stream_whose_first_chunk_reports_a_loss_stays_in_step() {
    // Packets 1000 to 1002 are missing. The 1000 rows before them fill 40
    // chunks, so the loss falls before row 0 of chunk 40.
    let (chunks, indices) = real_chunks(&damaged_capture());
    let inside = lost_inside(&chunks, &indices);
    assert_eq!((chunks[40].first_sample, chunks[40].lost), (1003, 3));
    assert!(!inside[40]);
    let (lines, expected) = by_chunk_and_by_index(&chunks, &inside, 40);
    assert!(lines.len() >= 34);
    assert_eq!(lines, expected);
    // The rows of the first chunk are used: segment 0 has contact classes.
    assert!(at(&lines, 2).contact.is_some());

    // A stream that starts at the chunk in which packet 5000 was damaged:
    // its rows are not used, and what follows is in step.
    let first = inside.iter().position(|&lost| lost).unwrap();
    assert!(chunks[first].lost > 0 && first > 40);
    let (lines, expected) = by_chunk_and_by_index(&chunks, &inside, first);
    assert!(lines.len() >= 15);
    assert_eq!(lines, expected);
    assert_eq!(at(&lines, 2).contact, None);
    assert!(at(&lines, 3).contact.is_some());
}

#[test]
fn a_real_stream_with_a_loss_on_a_later_chunk_stays_in_step() {
    let (chunks, indices) = real_chunks(&damaged_capture());
    let inside = lost_inside(&chunks, &indices);
    // From a chunk before both losses, and from one between them.
    for from in [20, 100] {
        assert_eq!(chunks[from].lost, 0);
        let (lines, expected) = by_chunk_and_by_index(&chunks, &inside, from);
        assert!(lines.len() >= 29);
        assert_eq!(lines, expected, "from chunk {from}");
    }
}

/// The first ten seconds of `worn_cues_40s.bin` with five runs of packets
/// removed. Packet `n` is 20 bytes at byte `7 + 20 n`.
fn ten_seconds_with_gaps() -> Vec<u8> {
    let bytes = common::fixture("worn_cues_40s.bin");
    let at = |packet: usize| 7 + 20 * packet;
    // (first packet removed, how many). The rows before packets 250 and
    // 745 fill whole chunks of 25; the other runs fall inside chunks.
    // Nothing is removed between packets 1050 and 2100.
    let gaps = [(250, 5), (400, 40), (745, 7), (900, 150), (2100, 2)];
    let mut out = Vec::new();
    let mut from = 0;
    for (packet, count) in gaps {
        out.extend_from_slice(&bytes[from..at(packet)]);
        from = at(packet + count);
    }
    out.extend_from_slice(&bytes[from..at(2500)]);
    out
}

#[test]
fn ten_real_seconds_with_gaps_give_the_same_lines_by_chunk_and_by_index() {
    let (chunks, indices) = real_chunks(&ten_seconds_with_gaps());
    let inside = lost_inside(&chunks, &indices);
    assert_eq!(indices.len(), 2500 - 204);
    // Two losses fall before row 0 of a chunk and three among the rows.
    let reported: Vec<(u64, u64, bool)> = chunks
        .iter()
        .zip(&inside)
        .filter(|(chunk, _)| chunk.lost > 0)
        .map(|(chunk, &inside)| (chunk.first_sample, chunk.lost, inside))
        .collect();
    assert_eq!(
        reported.iter().map(|r| (r.1, r.2)).collect::<Vec<_>>(),
        vec![(5, false), (40, true), (7, false), (150, true), (2, true)]
    );
    assert_eq!(reported[0].0, 255);

    // From the start of the stream, with the analyzer that starts at 0.
    let mut analyzer = Analyzer::new(Config::new(SessionKind::Focus));
    let mut from_zero = Vec::new();
    for chunk in &chunks {
        from_zero.extend(analyzer.push_chunk(chunk).unwrap());
    }
    let (lines, expected) = by_chunk_and_by_index(&chunks, &inside, 0);
    assert_eq!(lines.len(), 10);
    assert_eq!(lines, expected);
    assert_eq!(from_zero, expected);
    // Some segments are whole and some are not.
    assert!(lines.iter().any(|line| line.contact.is_some()));
    assert!(lines.iter().any(|line| line.contact.is_none()));

    // From every chunk in turn: the stream never puts the analyzer out of
    // step, and the lines are those of the same rows given by index.
    for from in 0..chunks.len() {
        let (lines, expected) = by_chunk_and_by_index(&chunks, &inside, from);
        assert_eq!(lines, expected, "from chunk {from}");
    }
}

#[test]
fn rows_held_back_are_settled_by_what_comes_next() {
    const START: u64 = 123_456;
    let x = steady(40);
    let first = open_eno::chunk::Chunk {
        index: 7,
        first_sample: START,
        time: 0.0,
        lost: 3,
        data: x[..25].to_vec(),
    };
    let clean = run(Config::new(SessionKind::RecordOnly), &x);

    // The next rows follow at once: nothing was lost among the held rows.
    let mut analyzer = Analyzer::starting_at(Config::new(SessionKind::RecordOnly), START);
    assert_eq!(analyzer.push_chunk(&first).unwrap(), Vec::new());
    // Rows from before the end of the held chunk are refused.
    assert_eq!(
        analyzer.push(START + 24, &x[24..]),
        Err(AnalysisError::OutOfOrder {
            expected: START + 25,
            got: START + 24
        })
    );
    assert_eq!(analyzer.push(START + 25, &x[25..]).unwrap(), clean);

    // The next rows follow 3 later: the 3 were lost among the held rows.
    let mut analyzer = Analyzer::starting_at(Config::new(SessionKind::RecordOnly), START);
    assert_eq!(analyzer.push_chunk(&first).unwrap(), Vec::new());
    let lines = analyzer.push(START + 28, &x[28..]).unwrap();
    let expected = Analyzer::new(Config::new(SessionKind::RecordOnly))
        .push(28, &x[28..])
        .unwrap();
    assert_eq!(lines, expected);
}

#[test]
fn real_chunks_that_report_losses_one_after_another_stay_in_step() {
    // Chunk 10 lost 5 samples before its first row and 3 among its rows;
    // chunk 11 lost 4 among its rows; chunk 39 lost two runs among its rows.
    let bytes = common::fixture("worn_cues_40s.bin");
    let at = |packet: usize| 7 + 20 * packet;
    let mut stream = Vec::new();
    let mut from = 0;
    for (packet, count) in [(250, 5), (260, 3), (290, 4), (1000, 6), (1010, 2)] {
        stream.extend_from_slice(&bytes[from..at(packet)]);
        from = at(packet + count);
    }
    stream.extend_from_slice(&bytes[from..at(2500)]);
    let (chunks, indices) = real_chunks(&stream);
    let inside = lost_inside(&chunks, &indices);
    let reported: Vec<(usize, u64, bool)> = (0..chunks.len())
        .filter(|&i| chunks[i].lost > 0)
        .map(|i| (i, chunks[i].lost, inside[i]))
        .collect();
    assert_eq!(reported, vec![(10, 8, true), (11, 4, true), (39, 8, true)]);
    for from in 0..chunks.len() {
        let (lines, expected) = by_chunk_and_by_index(&chunks, &inside, from);
        assert_eq!(lines, expected, "from chunk {from}");
    }
    let (lines, _) = by_chunk_and_by_index(&chunks, &inside, 0);
    assert_seconds(&lines, 10);
}

#[test]
fn the_rows_held_back_are_counted() {
    const START: u64 = 123_456;
    let x = steady(2);
    let first = open_eno::chunk::Chunk {
        index: 0,
        first_sample: START,
        time: 0.0,
        lost: 1,
        data: x[..19].to_vec(),
    };
    // Nothing is held by an analyzer that was given every chunk from index 0.
    let mut whole = Analyzer::new(Config::new(SessionKind::RecordOnly));
    assert_eq!(whole.held_rows(), 0);
    whole.push(0, &x).unwrap();
    assert_eq!(whole.held_rows(), 0);

    // The first chunk of a late start that reports a loss is held: 19 rows.
    let mut analyzer = Analyzer::starting_at(Config::new(SessionKind::RecordOnly), START);
    assert_eq!(analyzer.held_rows(), 0);
    assert_eq!(analyzer.push_chunk(&first).unwrap(), Vec::new());
    assert_eq!(analyzer.held_rows(), 19);
    // The next rows settle it.
    analyzer.push(START + 19, &x[19..]).unwrap();
    assert_eq!(analyzer.held_rows(), 0);
}
