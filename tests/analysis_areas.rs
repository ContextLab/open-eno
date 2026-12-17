#![cfg(feature = "analysis")]

mod common;

use common::signals::{add, planted, rows, tone};
use open_eno::analysis::areas::{
    area_activity, area_segment, AreaSegment, AreaWeights, AREA_COUNT, AREA_IDS, BROAD_BINS,
    SHIPPED_JSON,
};
use open_eno::analysis::links::SegmentCoefficients;
use open_eno::analysis::spectrum::SegmentFft;
use open_eno::analysis::BandValues;
use sha2::{Digest, Sha256};

/// SHA-256 of `src/analysis/data/areas-v1.json`, copied from
/// `src/analysis/data/areas-v1.provenance.json`.
const SHIPPED_SHA256: &str = "d31d8f5998d63f8488950a9c05a7f89c94858eaf0c87754d8288758b2a41eb76";

/// What the build script wrote beside the weights file.
const PROVENANCE_JSON: &str = include_str!("../src/analysis/data/areas-v1.provenance.json");

/// The `alpha` value of each area for its own pattern at 10 Hz and 300 nAm.
const OWN_ALPHA: [f64; 5] = [256.065, 257.553, 331.240, 307.264, 247.927];

/// The `alpha` values of the five areas for the Left upper pattern at 10 Hz
/// and 300 nAm.
const LEFT_UPPER_ALPHA: [f64; 5] = [256.065, 105.188, 19.996, 7.557, 161.287];

/// The transform of the first 500 rows of `x`, channel by channel, with no
/// filter.
fn coefficients(x: &[[f64; 4]]) -> SegmentCoefficients {
    let fft = SegmentFft::new();
    std::array::from_fn(|c| {
        let channel: Vec<f64> = x[..500].iter().map(|row| row[c]).collect();
        fft.coefficients(&channel)
    })
}

/// Asserts that each of the five values is within `tolerance` of the
/// expected one.
fn assert_five(actual: &[f64; 5], expected: &[f64; 5], tolerance: f64, what: &str) {
    for (area, (a, e)) in actual.iter().zip(expected).enumerate() {
        assert!(
            (a - e).abs() <= tolerance,
            "{what}, {}: {a} is not within {tolerance} of {e} (all five: {actual:?})",
            AREA_IDS[area]
        );
    }
}

/// The segment of the Left upper pattern at 10 Hz and 300 nAm.
fn left_upper_at_10_hz() -> Vec<[f64; 4]> {
    planted(&AreaWeights::shipped().leadfield[0], &[(10.0, 300.0)], 500)
}

/// `text` with `from` replaced by `to`, which must change it.
fn replaced(text: &str, from: &str, to: &str) -> String {
    let changed = text.replace(from, to);
    assert_ne!(changed, text, "{from:?} is not in the text");
    changed
}

#[test]
fn the_shipped_file_is_the_one_that_was_built() {
    let digest: String = Sha256::digest(SHIPPED_JSON.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(digest, SHIPPED_SHA256);
    let provenance: serde_json::Value = serde_json::from_str(PROVENANCE_JSON).unwrap();
    assert_eq!(provenance["sha256"], SHIPPED_SHA256);
    assert_eq!(provenance["file"], "areas-v1.json");
}

#[test]
fn the_shipped_weights_load() {
    let w = AreaWeights::shipped();
    assert_eq!(w.model, "fsaverage-eloreta-5areas-1");
    assert_eq!(w, &AreaWeights::from_json(SHIPPED_JSON).unwrap());
    let near = |actual: &[f64; 4], expected: [f64; 4]| {
        actual
            .iter()
            .zip(expected)
            .all(|(a, e)| (a - e).abs() < 5e-6)
    };
    assert!(
        near(&w.weights[0], [-0.101656, -0.286709, -0.450818, 0.839183]),
        "{:?}",
        w.weights[0]
    );
    assert!(
        near(&w.leadfield[4], [0.034334, -0.035308, 0.041006, -0.040033]),
        "{:?}",
        w.leadfield[4]
    );
    assert_eq!(AREA_COUNT, 5);
    assert_eq!(
        AREA_IDS,
        [
            "left_upper",
            "right_upper",
            "left_lower",
            "right_lower",
            "middle"
        ]
    );
    // 1.0 to 45.0 Hz inclusive, in bins of half a hertz.
    assert_eq!(BROAD_BINS, 2..91);
}

#[test]
fn a_pattern_at_10_hz_gives_each_area_its_known_power() {
    let w = AreaWeights::shipped();
    let segment = area_segment(w, &coefficients(&left_upper_at_10_hz()));
    assert_five(&segment.band.alpha, &LEFT_UPPER_ALPHA, 0.01, "alpha");
    assert_five(&segment.band.theta, &[0.0; 5], 1e-9, "theta");
    assert_five(&segment.band.beta, &[0.0; 5], 1e-9, "beta");
    assert_five(&segment.broad, &segment.band.alpha, 1e-9, "broad");

    for (area, own) in OWN_ALPHA.iter().enumerate() {
        let x = planted(&w.leadfield[area], &[(10.0, 300.0)], 500);
        let alpha = area_segment(w, &coefficients(&x)).band.alpha;
        let largest = (0..5)
            .max_by(|&a, &b| alpha[a].total_cmp(&alpha[b]))
            .unwrap();
        assert_eq!(largest, area, "pattern of {}: {alpha:?}", AREA_IDS[area]);
        assert!(
            (alpha[area] - own).abs() <= 0.01,
            "pattern of {}: {} is not within 0.01 of {own}",
            AREA_IDS[area],
            alpha[area]
        );
    }
}

#[test]
fn two_patterns_in_two_bands_give_known_shares() {
    let w = AreaWeights::shipped();
    let x = add(
        &left_upper_at_10_hz(),
        &planted(&w.leadfield[2], &[(20.0, 300.0)], 500),
    );
    let activity = area_activity(&[area_segment(w, &coefficients(&x))]).unwrap();
    let alpha = [0.860263, 0.870379, 0.056930, 0.234479, 0.530791];
    assert_five(&activity.share.alpha, &alpha, 1e-5, "share of alpha");
    assert_five(
        &activity.share.beta,
        &alpha.map(|v| 1.0 - v),
        1e-5,
        "share of beta",
    );
    assert_five(&activity.share.theta, &[0.0; 5], 1e-5, "share of theta");
    assert_five(
        &activity.power.beta,
        &[41.594, 15.665, 331.240, 24.671, 142.574],
        0.01,
        "beta power",
    );
    assert_five(
        &activity.power.alpha,
        &LEFT_UPPER_ALPHA,
        0.01,
        "alpha power",
    );
}

#[test]
fn what_is_common_to_all_four_sensors_changes_nothing() {
    let w = AreaWeights::shipped();
    let plain = area_segment(w, &coefficients(&left_upper_at_10_hz()));
    let common = tone(&[(10.0, 500.0), (20.0, 200.0)], 0.0, 500);
    let x = add(
        &left_upper_at_10_hz(),
        &rows(&common, &common, &common, &common),
    );
    let with_common = area_segment(w, &coefficients(&x));
    assert_five(&with_common.band.theta, &plain.band.theta, 1e-6, "theta");
    assert_five(&with_common.band.alpha, &plain.band.alpha, 1e-6, "alpha");
    assert_five(&with_common.band.beta, &plain.band.beta, 1e-6, "beta");
    assert_five(&with_common.broad, &plain.broad, 1e-6, "broad");
}

#[test]
fn the_mean_is_over_segments() {
    let w = AreaWeights::shipped();
    let first = area_segment(w, &coefficients(&left_upper_at_10_hz()));
    let second = area_segment(w, &coefficients(&vec![[0.0; 4]; 500]));
    assert!((first.band.alpha[0] - 256.065).abs() <= 0.01);
    assert_eq!(second.band.alpha[0], 0.0);
    let activity = area_activity(&[first, second]).unwrap();
    assert!(
        (activity.power.alpha[0] - 128.0325).abs() <= 0.01,
        "{}",
        activity.power.alpha[0]
    );
    // Both the band and the whole range are halved, so the share is not.
    assert!((activity.share.alpha[0] - 1.0).abs() <= 1e-9);
}

#[test]
fn silence_gives_zeros_not_nan() {
    let w = AreaWeights::shipped();
    let silent = area_segment(w, &coefficients(&vec![[0.0; 4]; 500]));
    let activity = area_activity(&[silent]).unwrap();
    let zeros = BandValues {
        theta: [0.0; 5],
        alpha: [0.0; 5],
        beta: [0.0; 5],
    };
    assert_eq!(activity.power, zeros);
    assert_eq!(activity.share, zeros);
    let none: &[AreaSegment] = &[];
    assert_eq!(area_activity(none), None);
}

#[test]
fn a_wrong_file_is_refused() {
    let refused = |text: &str| -> String {
        match AreaWeights::from_json(text) {
            Ok(weights) => panic!("accepted: {weights:?}"),
            Err(error) => error.to_string(),
        }
    };
    refused(&replaced(SHIPPED_JSON, "\"version\": 1", "\"version\": 2"));
    // The file is written with one channel to a line.
    let channels = refused(&replaced(
        SHIPPED_JSON,
        "\"A2\",\n    \"A1\",\n    \"C4\",\n    \"C3\"",
        "\"C3\",\n    \"C4\",\n    \"A1\",\n    \"A2\"",
    ));
    assert!(channels.contains("channels"), "{channels}");
    let swapped = replaced(SHIPPED_JSON, "\"left_upper\"", "\"other\"");
    let swapped = replaced(&swapped, "\"right_upper\"", "\"left_upper\"");
    refused(&replaced(&swapped, "\"other\"", "\"right_upper\""));
    // The row no longer sums to zero.
    refused(&replaced(SHIPPED_JSON, "-0.101656", "-0.201656"));
    refused("{}");

    // A row that still sums to zero but is twice as long.
    let mut doubled: serde_json::Value = serde_json::from_str(SHIPPED_JSON).unwrap();
    for value in doubled["areas"][1]["weights"].as_array_mut().unwrap() {
        *value = (value.as_f64().unwrap() * 2.0).into();
    }
    let length = refused(&doubled.to_string());
    assert!(length.contains("right_upper"), "{length}");
    // A number too large to be one.
    refused(&replaced(SHIPPED_JSON, "0.034334", "1e999"));
    refused(&replaced(
        SHIPPED_JSON,
        "open-eno-area-weights",
        "open-eno-weights",
    ));
    refused("not json");
}
