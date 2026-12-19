#![cfg(feature = "analysis")]

//! The analyzer against values computed independently with numpy and scipy.
//!
//! `scripts/analysis/reference.py` wrote the two JSON files in
//! `tests/fixtures/analysis/` from the same two captures, following the
//! description in `docs/analysis.md` and sharing no code with this crate.
//! Each capture is analysed twice: with the provisional limits ("gated") and
//! with no limit at all ("ungated"), so that the arithmetic of the indices,
//! the baseline and the links is compared on real data that the provisional
//! limits reject.
//!
//! The tolerances: 1e-6 relative for the values of the causal chain, 1e-6
//! absolute for the links, and 1e-3 relative for the app-style values, whose
//! order-24 filter has poles next to the unit circle: two correct
//! implementations of it, with the sections in a different order, differ by
//! up to 8.3e-5 relative on these two recordings (the gamma share).
//!
//! Run with `-- --nocapture` to see the largest difference of each quantity.

mod common;

use common::fixture;
use open_eno::analysis::appstyle::{score, CALM_LEVEL, FOCUS_LEVEL};
use open_eno::analysis::pipeline::{Analyzer, Config, Metrics};
use open_eno::analysis::quality::{Contact, Thresholds};
use open_eno::analysis::state::SessionKind;
use open_eno::analysis::Bands;
use open_eno::packet::{Decoder, Event};
use serde_json::Value;
use std::collections::BTreeMap;

/// Relative tolerance of the values of the causal chain.
const CHAIN: f64 = 1e-6;
/// Relative tolerance of the app-style values.
const APP: f64 = 1e-3;
/// Absolute tolerance of the links' values and thresholds.
const LINKS: f64 = 1e-6;

/// The largest difference seen for each quantity.
#[derive(Default)]
struct Largest(BTreeMap<&'static str, f64>);

impl Largest {
    fn note(&mut self, what: &'static str, difference: f64) {
        let slot = self.0.entry(what).or_insert(0.0);
        *slot = slot.max(difference);
    }

    /// Asserts that `got` is within `tolerance` of `want`, relative to the
    /// larger of the two.
    fn relative(&mut self, what: &'static str, at: u64, got: f64, want: f64, tolerance: f64) {
        assert!(got.is_finite() && want.is_finite(), "{what} at second {at}");
        let scale = got.abs().max(want.abs());
        let difference = if scale == 0.0 {
            0.0
        } else {
            (got - want).abs() / scale
        };
        self.note(what, difference);
        assert!(
            difference <= tolerance,
            "{what} at second {at}: the crate gives {got}, the reference {want} \
             (relative difference {difference:e})"
        );
    }

    /// Asserts that `got` is within `tolerance` of `want`.
    fn absolute(&mut self, what: &'static str, at: u64, got: f64, want: f64, tolerance: f64) {
        assert!(got.is_finite() && want.is_finite(), "{what} at second {at}");
        let difference = (got - want).abs();
        self.note(what, difference);
        assert!(
            difference <= tolerance,
            "{what} at second {at}: the crate gives {got}, the reference {want} \
             (difference {difference:e})"
        );
    }

    /// Asserts that `got` is there exactly where `want` is not null, and
    /// within the relative `tolerance` of it.
    fn optional(
        &mut self,
        what: &'static str,
        at: u64,
        got: Option<f64>,
        want: &Value,
        tolerance: f64,
    ) {
        match (got, want.as_f64()) {
            (Some(got), Some(want)) => self.relative(what, at, got, want, tolerance),
            (None, None) => assert!(want.is_null(), "{what} at second {at}: {want}"),
            (got, _) => {
                panic!("{what} at second {at}: the crate gives {got:?}, the reference {want}")
            }
        }
    }

    fn report(&self, name: &str) {
        for (what, difference) in &self.0 {
            eprintln!("{name}: largest difference of {what}: {difference:.3e}");
        }
    }
}

/// The reference values of one capture.
fn reference(name: &str) -> Value {
    serde_json::from_slice(&fixture(&format!("analysis/{name}.json"))).unwrap()
}

/// The lines of a capture: its bytes through the decoder, and each run of
/// samples between two losses pushed at the index of its first sample.
fn analyse(name: &str, config: Config) -> (u64, Vec<Metrics>) {
    let mut decoder = Decoder::new();
    let mut events = decoder.push(&fixture(&format!("{name}.bin")));
    events.extend(decoder.finish());

    let mut analyzer = Analyzer::new(config);
    let mut lines = Vec::new();
    // The run being collected: the index of its first sample and its rows.
    let mut run: (u64, Vec<[f64; 4]>) = (0, Vec::new());
    let mut end = 0;
    for event in events {
        match event {
            Event::Sample(sample) => {
                if run.1.is_empty() {
                    run.0 = sample.index;
                }
                run.1.push(sample.microvolts);
                end = sample.index + 1;
            }
            Event::Lost { .. } => {
                lines.extend(analyzer.push(run.0, &run.1).unwrap());
                run.1.clear();
            }
        }
    }
    lines.extend(analyzer.push(run.0, &run.1).unwrap());
    (end, lines)
}

/// The provisional limits.
fn gated() -> Config {
    Config::new(SessionKind::RecordOnly)
}

/// No limit at all: every threshold at infinity and no flat level.
fn ungated() -> Config {
    let mut config = Config::new(SessionKind::RecordOnly);
    config.thresholds = Thresholds {
        amplitude_limit_uv: f64::INFINITY,
        weak_level_uv: f64::INFINITY,
        off_level_uv: f64::INFINITY,
        flat_level_uv: 0.0,
        weak_mains_uv: f64::INFINITY,
        off_mains_uv: f64::INFINITY,
        weak_drift_uv: f64::INFINITY,
        off_drift_uv: f64::INFINITY,
    };
    config
}

/// The seconds of one run of the reference, checked against the lines for
/// their count and their numbering.
fn seconds<'a>(run: &'a Value, lines: &[Metrics]) -> &'a Vec<Value> {
    let seconds = run["seconds"].as_array().unwrap();
    assert_eq!(lines.len(), seconds.len(), "the number of lines");
    for (line, want) in lines.iter().zip(seconds) {
        assert_eq!(Some(line.second), want["second"].as_u64());
    }
    seconds
}

fn usable_segments(line: &Metrics) -> u64 {
    (line.usable_fraction * 9.0).round() as u64
}

fn contact_name(contact: Contact) -> &'static str {
    match contact {
        Contact::Good => "good",
        Contact::Weak => "weak",
        Contact::Off => "off",
    }
}

/// The run with the provisional limits: usable segments, contact classes and
/// the app-style values and scores.
fn compare_gated(name: &str, largest: &mut Largest) {
    let want = reference(name);
    let (samples, lines) = analyse(name, gated());
    assert_eq!(Some(samples), want["samples"].as_u64());

    for (line, want) in lines.iter().zip(seconds(&want["gated"], &lines)) {
        let n = line.second;
        assert_eq!(
            Some(usable_segments(line)),
            want["usable_segments"].as_u64(),
            "usable segments at second {n}"
        );
        let contact: Option<Vec<&str>> = line.contact.map(|c| c.map(contact_name).to_vec());
        let wanted: Option<Vec<&str>> = want["contact"]
            .as_array()
            .map(|c| c.iter().map(|v| v.as_str().unwrap()).collect());
        assert_eq!(contact, wanted, "contact at second {n}");

        assert_eq!(
            Some(line.app_clean),
            want["app_clean"].as_bool(),
            "app_clean at second {n}"
        );
        match (&line.app, &want["app"]) {
            (None, Value::Null) => {}
            (Some(app), want @ Value::Object(_)) => {
                largest.relative(
                    "app theta",
                    n,
                    app.theta,
                    want["theta"].as_f64().unwrap(),
                    APP,
                );
                largest.relative(
                    "app alpha",
                    n,
                    app.alpha,
                    want["alpha"].as_f64().unwrap(),
                    APP,
                );
                largest.relative("app beta", n, app.beta, want["beta"].as_f64().unwrap(), APP);
                largest.relative(
                    "app gamma",
                    n,
                    app.gamma,
                    want["gamma"].as_f64().unwrap(),
                    APP,
                );
                largest.optional("app calm", n, app.calm, &want["calm"], APP);
                largest.optional("app focus", n, app.focus, &want["focus"], APP);
            }
            (app, want) => {
                panic!("app at second {n}: the crate gives {app:?}, the reference {want}")
            }
        }
    }

    let ratios = |value: fn(&Metrics) -> Option<f64>| -> Vec<Option<f64>> {
        lines.iter().map(value).collect()
    };
    let calm = score(&ratios(|l| l.app.as_ref().and_then(|a| a.calm)), CALM_LEVEL);
    let focus = score(
        &ratios(|l| l.app.as_ref().and_then(|a| a.focus)),
        FOCUS_LEVEL,
    );
    assert_eq!(calm.map(u64::from), want["app_score"]["calm"].as_u64());
    assert_eq!(focus.map(u64::from), want["app_score"]["focus"].as_u64());
}

/// Asserts that the three band powers of each signal are within tolerance.
fn compare_bands(largest: &mut Largest, what: &'static str, n: u64, got: &[Bands], want: &Value) {
    let want = want.as_array().unwrap();
    assert_eq!(got.len(), want.len(), "{what} at second {n}");
    for (bands, want) in got.iter().zip(want) {
        let want: Vec<f64> = want
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        assert_eq!(want.len(), 3, "{what} at second {n}");
        largest.relative(what, n, bands.theta, want[0], CHAIN);
        largest.relative(what, n, bands.alpha, want[1], CHAIN);
        largest.relative(what, n, bands.beta, want[2], CHAIN);
    }
}

/// The six numbers of one band of the links.
fn six(value: &Value) -> Vec<f64> {
    let values: Vec<f64> = value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    assert_eq!(values.len(), 6);
    values
}

/// The run with no limits: the indices, the muscle level, the band powers
/// where the reference has them, the baseline, the z values and the links.
fn compare_ungated(name: &str, largest: &mut Largest) {
    let want = reference(name);
    let (_, lines) = analyse(name, ungated());
    let run = &want["ungated"];

    // The baseline is in the line of the second it closed and in no other.
    let closed: Vec<u64> = lines
        .iter()
        .filter(|l| l.baseline.is_some())
        .map(|l| l.second)
        .collect();
    match &run["baseline"] {
        Value::Null => assert_eq!(closed, Vec::<u64>::new(), "the baseline"),
        want => {
            let n = want["second"].as_u64().unwrap();
            assert_eq!(closed, vec![n], "the second the baseline closed");
            let baseline = lines[n as usize - 1].baseline.as_ref().unwrap();
            for (what, stats, want) in [
                ("baseline focus", &baseline.focus, &want["focus"]),
                ("baseline calm", &baseline.calm, &want["calm"]),
            ] {
                largest.relative(
                    what,
                    n,
                    stats.median,
                    want["median"].as_f64().unwrap(),
                    CHAIN,
                );
                largest.relative(what, n, stats.sd, want["sd"].as_f64().unwrap(), CHAIN);
                assert_eq!(Some(stats.n as u64), want["n"].as_u64(), "{what}: n");
            }
            largest.relative(
                "baseline muscle median",
                n,
                baseline.muscle_median,
                want["muscle_median"].as_f64().unwrap(),
                CHAIN,
            );
            for line in &lines {
                assert_eq!(
                    line.in_baseline,
                    line.second <= n,
                    "in_baseline at {}",
                    line.second
                );
            }
        }
    }

    for (line, want) in lines.iter().zip(seconds(run, &lines)) {
        let n = line.second;
        assert_eq!(
            Some(usable_segments(line)),
            want["usable_segments"].as_u64(),
            "usable segments at second {n}"
        );
        largest.optional("focus", n, line.focus, &want["focus"], CHAIN);
        largest.optional("calm", n, line.calm, &want["calm"], CHAIN);
        largest.optional("muscle", n, line.muscle, &want["muscle"], CHAIN);
        largest.optional("focus_z", n, line.focus_z, &want["focus_z"], CHAIN);
        largest.optional("calm_z", n, line.calm_z, &want["calm_z"], CHAIN);
        // The band powers are there exactly where the indices are.
        assert_eq!(
            line.band_power.is_some(),
            line.focus.is_some(),
            "second {n}"
        );
        if let Some(wanted) = want.get("central") {
            match (&line.band_power, wanted) {
                (None, Value::Null) => assert!(want["average_reference"].is_null()),
                (Some(power), wanted @ Value::Array(_)) => {
                    compare_bands(largest, "central band power", n, &power.central, wanted);
                    compare_bands(
                        largest,
                        "average-reference band power",
                        n,
                        &power.average_reference,
                        &want["average_reference"],
                    );
                }
                (power, wanted) => panic!(
                    "band power at second {n}: the crate gives {power:?}, the reference {wanted}"
                ),
            }
        }
    }

    // The links are in the lines of the seconds they were computed at.
    let wanted = run["links"].as_array().unwrap();
    let computed: Vec<&Metrics> = lines.iter().filter(|l| l.links.is_some()).collect();
    assert_eq!(
        computed.iter().map(|l| Some(l.second)).collect::<Vec<_>>(),
        wanted
            .iter()
            .map(|w| w["window_end_s"].as_u64())
            .collect::<Vec<_>>(),
        "the seconds that have links"
    );
    for (line, want) in computed.iter().zip(wanted) {
        let n = line.second;
        let links = line.links.as_ref().unwrap();
        assert_eq!(links.window_end_s, n);
        assert_eq!(
            Some(links.segments as u64),
            want["segments"].as_u64(),
            "segments at {n}"
        );
        for (band, value, threshold) in [
            ("theta", &links.value.theta, links.threshold.theta),
            ("alpha", &links.value.alpha, links.threshold.alpha),
            ("beta", &links.value.beta, links.threshold.beta),
        ] {
            for (got, want) in value.iter().zip(six(&want["value"][band])) {
                largest.absolute("link value", n, *got, want, LINKS);
            }
            let want = want["threshold"][band].as_f64().unwrap();
            largest.absolute("link threshold", n, threshold, want, LINKS);
        }
    }
}

#[test]
fn the_worn_recording_matches_the_python_reference() {
    let mut largest = Largest::default();
    compare_gated("worn_cues_40s", &mut largest);
    compare_ungated("worn_cues_40s", &mut largest);
    largest.report("worn_cues_40s");

    // What the reference itself says of this recording: 39 seconds, too
    // short for links or a baseline, and no usable segment under the
    // provisional limits; band powers for every second that has indices.
    let want = reference("worn_cues_40s");
    let gated = want["gated"]["seconds"].as_array().unwrap();
    assert_eq!(gated.len(), 39);
    assert!(gated.iter().all(|s| s["usable_segments"] == 0));
    assert!(want["ungated"]["links"].as_array().unwrap().is_empty());
    assert!(want["ungated"]["baseline"].is_null());
    let ungated = want["ungated"]["seconds"].as_array().unwrap();
    assert!(ungated
        .iter()
        .all(|s| s["central"].is_null() == s["focus"].is_null()));
    assert_eq!(
        ungated.iter().filter(|s| s["central"].is_array()).count(),
        34
    );
}

#[test]
fn the_desk_recording_matches_the_python_reference() {
    let mut largest = Largest::default();
    compare_gated("desk_6min", &mut largest);
    compare_ungated("desk_6min", &mut largest);
    largest.report("desk_6min");

    // What the reference itself says of this recording: links every 5 s
    // from second 40, a baseline that closes late because of the muscle
    // gate, and seconds after it that the gate leaves without a z.
    let want = reference("desk_6min");
    let run = &want["ungated"];
    let ends: Vec<u64> = run["links"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["window_end_s"].as_u64().unwrap())
        .collect();
    assert_eq!(ends, (40..=370).step_by(5).collect::<Vec<u64>>());
    assert_eq!(run["baseline"]["second"], 86);
    let gated_out = run["seconds"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| {
            s["second"].as_u64() > Some(86) && s["focus"].is_f64() && s["focus_z"].is_null()
        })
        .count();
    assert_eq!(gated_out, 48);
}
