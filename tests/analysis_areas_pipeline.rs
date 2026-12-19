#![cfg(feature = "analysis")]

//! The area values in the per-second lines: sources planted through the
//! shipped file's own lead fields, with seeded noise, pushed through the
//! whole analyzer.

mod common;

use common::signals::{add, gaussian, planted, steady, worn};
use open_eno::analysis::areas::{AreaBand, AreaWeights, AREA_IDS};
use open_eno::analysis::links::SplitMix64;
use open_eno::analysis::pipeline::{Analyzer, Config, Metrics};
use open_eno::analysis::state::SessionKind;

/// The square of the filters' gain at 10 Hz.
const G2: f64 = 0.999852;

/// The `alpha` value of each area for its own pattern at 10 Hz and 300 nAm,
/// before the filters.
const OWN_ALPHA: [f64; 5] = [256.065, 257.553, 331.240, 307.264, 247.927];

/// The patterns of a source under C3 and of one under C4, as the build
/// script wrote them.
const AREA_PLANTS: &str = include_str!("fixtures/analysis/area_plants.json");

/// `n` rows of four independent channels of noise with a root mean square
/// of 1 µV, drawn row by row from one generator seeded with `seed`.
fn noise(seed: u64, n: usize) -> Vec<[f64; 4]> {
    let mut rng = SplitMix64::new(seed);
    (0..n)
        .map(|_| std::array::from_fn(|_| gaussian(&mut rng)))
        .collect()
}

/// The lines of `rows` pushed in one call through an analyzer of `kind`.
fn run_as(kind: SessionKind, rows: &[[f64; 4]]) -> Vec<Metrics> {
    let lines = Analyzer::new(Config::new(kind)).push(0, rows).unwrap();
    for (i, line) in lines.iter().enumerate() {
        assert_eq!(line.second, i as u64 + 1);
    }
    lines
}

/// The lines of `rows` pushed in one call through a record-only analyzer.
fn run(rows: &[[f64; 4]]) -> Vec<Metrics> {
    run_as(SessionKind::RecordOnly, rows)
}

/// 40 seconds of `pattern` carrying a 10 Hz sine wave of 300 nAm, with
/// `noise(11, 10000)` added, through the analyzer.
fn planted_lines(pattern: &[f64; 4]) -> Vec<Metrics> {
    let lines = run(&add(
        &planted(pattern, &[(10.0, 300.0)], 10000),
        &noise(11, 10000),
    ));
    assert_eq!(lines.len(), 40);
    lines
}

/// A pattern of `area_plants.json`, after checking the file's channel order.
fn plant(name: &str) -> [f64; 4] {
    let file: serde_json::Value = serde_json::from_str(AREA_PLANTS).unwrap();
    assert_eq!(
        file["channels"],
        serde_json::json!(open_eno::packet::CHANNELS)
    );
    let values = file[name].as_array().unwrap();
    assert_eq!(values.len(), 4);
    std::array::from_fn(|c| values[c].as_f64().unwrap())
}

/// The index of the largest of five values.
fn largest(values: &[f64; 5]) -> usize {
    (0..5)
        .max_by(|&a, &b| values[a].total_cmp(&values[b]))
        .unwrap()
}

/// Asserts that `actual` is within the fraction `relative` of `expected`.
fn assert_within(actual: f64, expected: f64, relative: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= relative * expected.abs(),
        "{what}: {actual} is not within {relative} of {expected}"
    );
}

/// Asserts that, in every line from second 12, the largest alpha value is
/// that of `area` and within 3 % of `expected`. Returns those lines' alpha
/// values.
fn assert_named(lines: &[Metrics], area: usize, expected: f64, what: &str) -> Vec<[f64; 5]> {
    let mut all = Vec::new();
    for line in &lines[11..] {
        let n = line.second;
        let areas = line
            .areas
            .as_ref()
            .unwrap_or_else(|| panic!("{what}, second {n}: no area values"));
        let alpha = areas.power(AreaBand::Alpha);
        assert_eq!(
            largest(&alpha),
            area,
            "{what}, second {n}: the largest of {alpha:?} is not {}",
            AREA_IDS[area]
        );
        assert_within(alpha[area], expected, 0.03, &format!("{what}, second {n}"));
        all.push(alpha);
    }
    assert_eq!(all.len(), 29);
    all
}

#[test]
fn each_planted_area_is_the_largest_and_has_its_known_power() {
    let w = AreaWeights::shipped();
    for a in 0..5 {
        let lines = planted_lines(&w.leadfield[a]);
        assert_named(&lines, a, OWN_ALPHA[a] * G2, AREA_IDS[a]);
    }
}

#[test]
fn a_source_under_c3_is_left_upper_and_under_c4_right_upper() {
    let under_c3 = planted_lines(&plant("under_c3"));
    let alpha = assert_named(&under_c3, 0, 225.774 * G2, "under C3");
    // Middle answers to a source that is not in it.
    for (i, values) in alpha.iter().enumerate() {
        let what = format!("under C3, second {}, middle", i + 12);
        assert_within(values[4], 98.505 * G2, 0.05, &what);
    }
    let under_c4 = planted_lines(&plant("under_c4"));
    assert_named(&under_c4, 1, 276.507 * G2, "under C4");
}

#[test]
fn area_values_exist_exactly_when_band_power_does() {
    let lines = run(&steady(40));
    assert_eq!(lines.len(), 40);
    for line in &lines {
        let n = line.second;
        assert_eq!(line.areas.is_some(), n >= 6, "second {n}");
        assert_eq!(
            line.areas.is_some(),
            line.band_power.is_some(),
            "second {n}"
        );
        let Some(areas) = &line.areas else { continue };
        let bands = [AreaBand::Theta, AreaBand::Alpha, AreaBand::Beta];
        for a in 0..5 {
            let shares = bands.map(|band| areas.share(band)[a]);
            for share in shares {
                assert!((0.0..=1.0).contains(&share), "second {n}: {shares:?}");
            }
            let sum: f64 = shares.iter().sum();
            assert!(sum <= 1.0 + 1e-9, "second {n}, area {a}: {sum}");
        }
    }
}

#[test]
fn poor_signal_gives_no_area_values() {
    let mut dead = steady(80);
    for row in &mut dead {
        row[3] = 0.0;
    }
    let lines = run(&dead);
    assert_eq!(lines.len(), 80);
    for line in &lines {
        assert_eq!(line.areas, None, "dead C3, second {}", line.second);
        assert_eq!(line.band_power, None, "dead C3, second {}", line.second);
    }

    let lines = run_as(SessionKind::Focus, &worn());
    assert_eq!(lines.len(), 39);
    for line in &lines {
        assert_eq!(line.areas, None, "worn, second {}", line.second);
        assert_eq!(line.band_power, None, "worn, second {}", line.second);
    }
}

#[test]
fn the_line_holds_five_rows_of_four_rounded_numbers() {
    let w = AreaWeights::shipped();
    let lines = planted_lines(&w.leadfield[0]);
    let line = &lines[11];
    assert_eq!(line.second, 12);
    let held = line.areas.unwrap();
    let json = serde_json::to_value(line).unwrap();
    let rows = json["areas"].as_array().expect("areas is not an array");
    assert_eq!(rows.len(), 5);
    for (a, row) in rows.iter().enumerate() {
        let values = row.as_array().expect("a row is not an array");
        assert_eq!(values.len(), 4, "row {a}");
        for (i, value) in values.iter().enumerate() {
            let v = value.as_f64().expect("not a number");
            let full = held.row(a)[i];
            assert!(v.is_finite());
            // Written to 4 significant figures: within half a unit of the
            // fourth figure of the value held, and no longer than that.
            assert!((v - full).abs() <= 5.0005e-4 * full.abs(), "{v} for {full}");
            let figures = format!("{v:e}");
            let digits = figures.split('e').next().unwrap().replace(['.', '-'], "");
            assert!(digits.len() <= 4, "{v} has more than 4 figures");
        }
    }
    // The alpha value of Left upper: its own pattern, 256.065 × G2, held in
    // full and written as four figures.
    let alpha = held.row(0)[1];
    assert_within(alpha, 256.065 * G2, 0.03, "left upper alpha");
    let written = rows[0][1].as_f64().unwrap();
    assert_eq!(written, format!("{alpha:.3e}").parse::<f64>().unwrap());
    assert_ne!(written, alpha, "the value held is not rounded");
    assert_eq!(held.area("left_upper"), Some(held.row(0)));
    assert_eq!(held.area("elsewhere"), None);

    // `areas` follows `band_power` in the line as it is written, as bare
    // arrays; the line reads back equal, holding the rounded values.
    let text = serde_json::to_string(line).unwrap();
    let after = text.find("\"band_power\"").unwrap();
    let at = text[after..].find("\"areas\":[[").expect("no bare arrays");
    let end = text[after + at..].find("]]").unwrap();
    let block = &text[after + at..after + at + end + 2];
    assert!(block.len() <= 180, "{} bytes: {block}", block.len());
    let back: Metrics = serde_json::from_str(&text).unwrap();
    assert_eq!(&back, line);
    assert_eq!(back.areas.unwrap().0, held.written());
    assert_ne!(back.areas.unwrap().0, held.0);

    // A line without a reading says null, not zeros.
    let early = serde_json::to_value(&lines[0]).unwrap();
    assert!(early["areas"].is_null());
    assert!(early.as_object().unwrap().contains_key("areas"));
}
