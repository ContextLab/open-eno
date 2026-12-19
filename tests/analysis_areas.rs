#![cfg(feature = "analysis")]

mod common;

use common::signals::{add, planted, rows, tone};
use open_eno::analysis::areas::{
    area_activity, area_segment, area_values, AreaBand, AreaSegment, AreaValues, AreaWeights,
    AREA_COUNT, AREA_IDS, BROAD_BINS, LARGEST_ROUNDED, MODEL, ROW_VALUES, SHIPPED_JSON,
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

#[test]
fn a_file_of_another_model_is_refused() {
    assert_eq!(MODEL, "fsaverage-eloreta-5areas-1");
    assert_eq!(AreaWeights::shipped().model, MODEL);
    // Everything else in the file is as shipped: only the name differs.
    let other = replaced(
        SHIPPED_JSON,
        "\"model\": \"fsaverage-eloreta-5areas-1\"",
        "\"model\": \"fsaverage-eloreta-5areas-2\"",
    );
    let error = AreaWeights::from_json(&other).unwrap_err().to_string();
    assert!(error.contains("model"), "{error}");
    assert!(error.contains("fsaverage-eloreta-5areas-2"), "{error}");
    let empty = replaced(
        SHIPPED_JSON,
        "\"model\": \"fsaverage-eloreta-5areas-1\"",
        "\"model\": \"\"",
    );
    assert!(AreaWeights::from_json(&empty).is_err());
}

#[test]
fn the_file_names_the_channels_in_the_order_of_a_sample_row() {
    let file: serde_json::Value = serde_json::from_str(SHIPPED_JSON).unwrap();
    assert_eq!(
        file["channels"],
        serde_json::json!(open_eno::packet::CHANNELS)
    );
    assert_eq!(open_eno::packet::CHANNELS, ["A2", "A1", "C4", "C3"]);
    use open_eno::analysis::{A1, A2, C3, C4};
    assert_eq!(
        [A2, A1, C4, C3].map(|c| open_eno::packet::CHANNELS[c]),
        ["A2", "A1", "C4", "C3"]
    );
}

#[test]
fn the_rows_of_a_line_are_in_the_order_of_the_weights_file() {
    let file: serde_json::Value = serde_json::from_str(SHIPPED_JSON).unwrap();
    let ids: Vec<&str> = file["areas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|area| area["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, AREA_IDS);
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
    assert_eq!(ROW_VALUES, ["theta", "alpha", "beta", "total"]);
    for (i, band) in [AreaBand::Theta, AreaBand::Alpha, AreaBand::Beta]
        .into_iter()
        .enumerate()
    {
        assert_eq!(band.name(), ROW_VALUES[i]);
        assert_eq!(AreaBand::named(ROW_VALUES[i]), Some(band));
    }
    assert_eq!(AreaBand::named("total"), None);
}

#[test]
fn the_values_of_a_line_are_the_means_with_the_total_in_place_of_the_shares() {
    // Left upper at 10 Hz plus Left lower at 20 Hz, and a silent segment.
    let w = AreaWeights::shipped();
    let x = add(
        &planted(&w.leadfield[0], &[(10.0, 300.0)], 500),
        &planted(&w.leadfield[2], &[(20.0, 300.0)], 500),
    );
    let segment = area_segment(w, &coefficients(&x));
    let one = area_values(&[segment]).unwrap();
    let activity = area_activity(&[segment]).unwrap();
    assert_eq!(one.power(AreaBand::Theta), activity.power.theta);
    assert_eq!(one.power(AreaBand::Alpha), activity.power.alpha);
    assert_eq!(one.power(AreaBand::Beta), activity.power.beta);
    assert_eq!(one.total(), segment.broad);
    assert_eq!(one.share(AreaBand::Alpha), activity.share.alpha);
    assert_eq!(one.share(AreaBand::Beta), activity.share.beta);
    assert_five(
        &one.share(AreaBand::Alpha),
        &[0.860263, 0.870379, 0.056930, 0.234479, 0.530791],
        1e-5,
        "share of alpha",
    );
    assert_five(
        &one.power(AreaBand::Beta),
        &[41.594, 15.665, 331.240, 24.671, 142.574],
        0.01,
        "beta",
    );
    for a in 0..5 {
        assert_eq!(one.row(a)[1], activity.power.alpha[a]);
        assert_eq!(one.area(AREA_IDS[a]), Some(one.row(a)));
    }

    let silent = area_segment(w, &coefficients(&vec![[0.0; 4]; 500]));
    let two = area_values(&[segment, silent]).unwrap();
    for a in 0..5 {
        for i in 0..4 {
            assert_eq!(two.row(a)[i], one.row(a)[i] / 2.0);
        }
    }
    let nothing = area_values(&[silent]).unwrap();
    assert_eq!(nothing.0, [[0.0; 4]; 5]);
    assert_eq!(nothing.share(AreaBand::Alpha), [0.0; 5]);
    let none: &[AreaSegment] = &[];
    assert!(area_values(none).is_none());
}

#[test]
fn area_values_are_rounded_to_four_figures_and_written_as_held() {
    let values = AreaValues([
        [256.027_123, 0.012_345_678, 1234.567, 99_994.0],
        [0.0, 1.0, 1.234_4e-7, 0.5],
        [5.43219, 8.76543, 6.54321, 10.0],
        [7.0; 4],
        [123_456.789; 4],
    ]);
    let rounded = values.rounded().unwrap();
    let expected = AreaValues([
        [256.0, 0.01235, 1235.0, 99990.0],
        [0.0, 1.0, 1.234e-7, 0.5],
        [5.432, 8.765, 6.543, 10.0],
        [7.0; 4],
        [123500.0; 4],
    ]);
    assert_eq!(rounded.0, expected.0);
    // Rounding again changes nothing, and equality is of the values held.
    assert_eq!(rounded.rounded(), Some(rounded));
    assert_ne!(rounded, values);
    let mut other = values;
    other.0[2][0] = 5.432_190_000_1;
    assert_ne!(other, values);
    assert_eq!(other.rounded(), values.rounded());

    // Written as held, with nothing rounded on the way, and read back.
    let text = serde_json::to_string(&rounded).unwrap();
    let written = [
        "[[256.0,0.01235,1235.0,99990.0],[0.0,1.0,1.234e-7,0.5],",
        "[5.432,8.765,6.543,10.0],[7.0,7.0,7.0,7.0],",
        "[123500.0,123500.0,123500.0,123500.0]]",
    ];
    assert_eq!(text, written.concat());
    let back: AreaValues = serde_json::from_str(&text).unwrap();
    assert_eq!(back.0, rounded.0);
    let full = serde_json::to_string(&values).unwrap();
    assert!(full.starts_with("[[256.027123,0.012345678,"), "{full}");
    let back: AreaValues = serde_json::from_str(&full).unwrap();
    assert_eq!(back.0, values.0);
}

/// `values` with its first number replaced by `v`.
fn with_first(v: f64) -> AreaValues {
    let mut values = AreaValues([[1.0; 4]; 5]);
    values.0[0][0] = v;
    values
}

#[test]
fn rounding_at_the_ends_of_the_range() {
    let first = |v: f64| with_first(v).rounded().map(|values| values.0[0][0]);

    // The largest values round up past the largest f64: they stay finite.
    assert_eq!(first(f64::MAX), Some(LARGEST_ROUNDED));
    assert_eq!(first(1.7975e308), Some(LARGEST_ROUNDED));
    assert_eq!(first(-f64::MAX), Some(-LARGEST_ROUNDED));
    assert_eq!(LARGEST_ROUNDED, 1.797e308);
    assert!(LARGEST_ROUNDED.is_finite() && "1.798e308".parse::<f64>().unwrap().is_infinite());
    assert_eq!(first(1.7964e308), Some(1.796e308));
    assert_eq!(first(LARGEST_ROUNDED), Some(LARGEST_ROUNDED));

    // Zero stays zero and keeps its sign.
    let zero = first(0.0).unwrap();
    assert!(zero == 0.0 && zero.is_sign_positive());
    let negative = first(-0.0).unwrap();
    assert!(negative == 0.0 && negative.is_sign_negative());
    assert_eq!(first(-256.027_123), Some(-256.0));

    // Below the smallest normal f64 there are fewer than 4 figures to keep.
    assert_eq!(first(5e-324), Some(5e-324));
    assert_eq!(first(f64::MIN_POSITIVE), Some(2.225e-308));
    assert_eq!(first(1.234_56e-310), Some(1.235e-310));

    // Each of these reads back as it was written.
    for v in [f64::MAX, -f64::MAX, 0.0, -0.0, 5e-324, 1.234_56e-310] {
        let rounded = with_first(v).rounded().unwrap();
        let text = serde_json::to_string(&rounded).unwrap();
        let back: AreaValues = serde_json::from_str(&text).unwrap();
        assert_eq!(back.0, rounded.0, "{v}: {text}");
        assert_eq!(
            back.0[0][0].is_sign_negative(),
            rounded.0[0][0].is_sign_negative()
        );
    }
}

#[test]
fn values_that_are_not_finite_are_no_values() {
    for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let values = with_first(v);
        assert_eq!(values.rounded(), None, "{v}");
        // Written as they are, the row holds a null and does not read back.
        let text = serde_json::to_string(&values).unwrap();
        assert!(text.starts_with("[[null,"), "{text}");
        assert!(serde_json::from_str::<AreaValues>(&text).is_err());
        // What a line holds is the rounded values or nothing: null, which
        // reads back as nothing.
        let text = serde_json::to_string(&values.rounded()).unwrap();
        assert_eq!(text, "null");
        let back: Option<AreaValues> = serde_json::from_str(&text).unwrap();
        assert_eq!(back, None);
    }
    // In any of the twenty places.
    let mut last = AreaValues([[1.0; 4]; 5]);
    last.0[4][3] = f64::NAN;
    assert_eq!(last.rounded(), None);
}

#[test]
fn shares_of_rounded_values_never_add_up_to_more_than_one() {
    // Nothing to correct while the bands stay within the total: 100.04 +
    // 100.04 = 300.12 within a total of 300.14.
    let values = AreaValues([[100.04, 100.04, 100.04, 300.14]; 5]);
    let rounded = values.rounded().unwrap();
    assert_eq!(rounded.0[0], [100.0, 100.0, 100.0, 300.1]);
    let before: f64 = BANDS.iter().map(|&b| values.share(b)[0]).sum();
    assert!(before < 1.0);
    // Each band rounds up and the total rounds down.
    let values = AreaValues([[100.06, 100.06, 100.06, 300.24]; 5]);
    let rounded = values.rounded().unwrap();
    assert_eq!(rounded.0[0], [100.1, 100.1, 100.1, 300.2]);
    let [theta, alpha, beta, total] = rounded.0[0];
    assert!(theta + alpha + beta > total);
    for a in 0..5 {
        let shares = BANDS.map(|band| rounded.share(band)[a]);
        for share in shares {
            assert!((0.0..=1.0).contains(&share), "{shares:?}");
            assert!((share - 1.0 / 3.0).abs() < 1e-12, "{shares:?}");
        }
        let sum: f64 = shares.iter().sum();
        assert!(sum <= 1.0 + 1e-12, "{sum}");
    }
    // Where the bands are within the total, the share is band / total.
    let plain = AreaValues([[1.0, 2.0, 3.0, 8.0]; 5]);
    assert_eq!(plain.share(AreaBand::Theta), [0.125; 5]);
    assert_eq!(plain.share(AreaBand::Alpha), [0.25; 5]);
    assert_eq!(plain.share(AreaBand::Beta), [0.375; 5]);
}

/// The three bands.
const BANDS: [AreaBand; 3] = [AreaBand::Theta, AreaBand::Alpha, AreaBand::Beta];
