#![cfg(feature = "analysis")]

mod common;

use common::signals::{gaussian, lagged_noise, rows, tone};
use open_eno::analysis::links::{
    dwpli, links, null_threshold, surrogate_shifts, SegmentCoefficients, SplitMix64,
    MIN_LINK_SEGMENTS, PAIRS,
};
use open_eno::analysis::spectrum::SegmentFft;
use open_eno::analysis::{BandValues, SEGMENT_SAMPLES, STEP_SAMPLES};
use std::f64::consts::FRAC_PI_2;

/// The transforms of the 500-sample segments of `x` that start every 250
/// samples, each channel as it is given: no filter and no re-referencing.
fn segments(x: &[[f64; 4]]) -> Vec<SegmentCoefficients> {
    let fft = SegmentFft::new();
    x.windows(SEGMENT_SAMPLES)
        .step_by(STEP_SAMPLES)
        .map(|segment| {
            std::array::from_fn(|c| {
                let channel: Vec<f64> = segment.iter().map(|row| row[c]).collect();
                fft.coefficients(&channel)
            })
        })
        .collect()
}

/// Asserts that each of the six values is within `tolerance` of the expected
/// one.
fn assert_six(actual: &[f64; 6], expected: &[f64; 6], tolerance: f64, what: &str) {
    for (pair, (a, e)) in actual.iter().zip(expected).enumerate() {
        assert!(
            (a - e).abs() <= tolerance,
            "{what}, pair {:?}: {a} is not within {tolerance} of {e} (all six: {actual:?})",
            PAIRS[pair]
        );
    }
}

/// Asserts that `actual` is within `tolerance` of `expected`.
fn assert_near(actual: f64, expected: f64, tolerance: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{what}: {actual} is not within {tolerance} of {expected}"
    );
}

#[test]
fn splitmix_matches_its_published_values() {
    let mut rng = SplitMix64::new(0);
    assert_eq!(rng.next_u64(), 0xE220A8397B1DCDAF);
    assert_eq!(rng.next_u64(), 0x6E789E6AA1B965F4);
    assert_eq!(rng.next_u64(), 0x06C45D188009454F);
}

#[test]
fn shifts_are_at_least_two_apart() {
    let mut rng = SplitMix64::new(7);
    assert_eq!(surrogate_shifts(&mut rng, 39), [10, 6, 4, 33]);
    assert_eq!(surrogate_shifts(&mut rng, 39), [3, 19, 33, 9]);

    let mut rng = SplitMix64::new(7);
    for draw in 0..1000 {
        let shifts = surrogate_shifts(&mut rng, 39);
        for (i, j) in PAIRS {
            assert!(shifts[i] < 39 && shifts[j] < 39, "draw {draw}: {shifts:?}");
            let d = shifts[i].abs_diff(shifts[j]);
            assert!(d.min(39 - d) >= 2, "draw {draw}: {shifts:?}");
        }
    }
}

#[test]
fn the_generator_draws_the_documented_noise() {
    let mut rng = SplitMix64::new(1);
    let expected = [-0.034267321791851, -2.500067493369868, 0.087722468314886];
    for e in expected {
        let value = gaussian(&mut rng);
        assert!((value - e).abs() < 1e-12, "{value} is not {e}");
    }
}

#[test]
fn a_steady_quarter_cycle_lag_is_one_and_zero_lag_is_zero() {
    let n = 10000;
    let ten = tone(&[(10.0, 1.0)], 0.0, n);
    let ten_late = tone(&[(10.0, 1.0)], -FRAC_PI_2, n);
    let six = tone(&[(6.0, 1.0)], 0.0, n);
    let segments = segments(&rows(&ten, &ten_late, &ten, &six));
    assert_eq!(segments.len(), 39);

    let value = dwpli(&segments).unwrap();
    // Pair (0, 1): the tone is in three of the band's ten bins, each exactly
    // 1; the other seven hold nothing and are 0.
    assert_near(value.alpha[0], 0.3, 1e-9, "alpha of A2-A1");
    assert_near(value.alpha[1], 0.0, 1e-9, "alpha of A2-C4");
    assert_near(value.alpha[2], 0.0, 1e-9, "alpha of A2-C3");
}

#[test]
fn a_lagged_shared_source_stands_above_the_null_and_a_zero_lag_one_does_not() {
    let segments = segments(&lagged_noise(1, 10000));
    assert_eq!(segments.len(), 39);

    let value = dwpli(&segments).unwrap();
    assert_six(
        &value.alpha,
        &[0.6995, -0.0252, -0.0060, -0.0225, 0.6899, 0.0034],
        0.002,
        "alpha",
    );
    assert_six(
        &value.theta,
        &[0.4195, 0.0391, -0.0276, 0.0164, 0.5253, 0.0207],
        0.002,
        "theta",
    );
    assert_six(
        &value.beta,
        &[0.3562, -0.0030, 0.0228, -0.0093, 0.2559, 0.0089],
        0.002,
        "beta",
    );

    let threshold = null_threshold(&segments, 7).unwrap();
    assert_near(threshold.theta, 0.0873, 0.002, "theta threshold, seed 7");
    assert_near(threshold.alpha, 0.0752, 0.002, "alpha threshold, seed 7");
    assert_near(threshold.beta, 0.0314, 0.002, "beta threshold, seed 7");

    // The null of `links` is seeded with 7 + 40 = 47.
    let result = links(40, &segments, 7).unwrap();
    assert_eq!(result.window_end_s, 40);
    assert_eq!(result.segments, 39);
    assert_eq!(result.value, value);
    assert_eq!(result.threshold, null_threshold(&segments, 47).unwrap());
    assert_near(result.threshold.theta, 0.0816, 0.002, "theta threshold");
    assert_near(result.threshold.alpha, 0.0762, 0.002, "alpha threshold");
    assert_near(result.threshold.beta, 0.0326, 0.002, "beta threshold");
    let lagged_pairs_only = [true, false, false, false, true, false];
    assert_eq!(result.drawn.theta, lagged_pairs_only);
    assert_eq!(result.drawn.alpha, lagged_pairs_only);
    assert_eq!(result.drawn.beta, lagged_pairs_only);
}

#[test]
fn fewer_than_thirty_segments_is_no_value() {
    let segments = segments(&lagged_noise(1, 10000));
    assert_eq!(MIN_LINK_SEGMENTS, 30);

    let short = &segments[..29];
    assert_eq!(dwpli(short), None);
    assert_eq!(null_threshold(short, 7), None);
    assert_eq!(links(40, short, 7), None);

    let enough = &segments[..30];
    assert!(dwpli(enough).is_some());
    assert!(null_threshold(enough, 7).is_some());
    let result = links(40, enough, 7).unwrap();
    assert_eq!(result.segments, 30);
}

#[test]
fn silence_gives_zeros_not_nan() {
    let segments = segments(&vec![[0.0; 4]; 10000]);
    assert_eq!(segments.len(), 39);

    let zeros = BandValues {
        theta: [0.0; 6],
        alpha: [0.0; 6],
        beta: [0.0; 6],
    };
    let nothing = BandValues {
        theta: [false; 6],
        alpha: [false; 6],
        beta: [false; 6],
    };
    let no_threshold = BandValues {
        theta: 0.0,
        alpha: 0.0,
        beta: 0.0,
    };
    assert_eq!(dwpli(&segments), Some(zeros));
    assert_eq!(null_threshold(&segments, 7), Some(no_threshold));
    let result = links(40, &segments, 7).unwrap();
    assert_eq!(result.value, zeros);
    assert_eq!(result.threshold, no_threshold);
    assert_eq!(result.drawn, nothing);
}

/// The values of all three bands, one after another.
fn all_values(value: &BandValues<[f64; 6]>) -> Vec<f64> {
    [value.theta, value.alpha, value.beta].concat()
}

/// `x` with channel `c` multiplied by `factor[c]`.
fn scaled(x: &[[f64; 4]], factor: [f64; 4]) -> Vec<[f64; 4]> {
    x.iter()
        .map(|row| std::array::from_fn(|c| row[c] * factor[c]))
        .collect()
}

#[test]
fn a_channel_with_nothing_in_a_bin_has_no_link_there() {
    // The signals of `a_steady_quarter_cycle_lag_is_one_and_zero_lag_is_zero`.
    // Channel 3 holds 6 Hz only: in the alpha bins of the 10 Hz tone it has
    // nothing but the rounding of the transform, and in the theta bins of
    // its own tone the other three channels have nothing but that.
    let n = 10000;
    let ten = tone(&[(10.0, 1.0)], 0.0, n);
    let ten_late = tone(&[(10.0, 1.0)], -FRAC_PI_2, n);
    let six = tone(&[(6.0, 1.0)], 0.0, n);
    let segments = segments(&rows(&ten, &ten_late, &ten, &six));

    let value = dwpli(&segments).unwrap();
    for (pair, (i, j)) in PAIRS.into_iter().enumerate() {
        if i == 3 || j == 3 {
            assert_eq!(value.alpha[pair], 0.0, "alpha of pair {:?}", (i, j));
            assert_eq!(value.theta[pair], 0.0, "theta of pair {:?}", (i, j));
        }
    }
    // The surrogates are computed by the same rule: the only pair with a
    // value keeps it under every shift of whole segments, and the rest are 0.
    let threshold = null_threshold(&segments, 7).unwrap();
    assert_eq!(threshold.theta, 0.0);
    assert_near(threshold.alpha, 0.3, 1e-9, "alpha threshold");
}

#[test]
fn a_weak_channel_keeps_its_value() {
    let x = lagged_noise(1, 10000);
    let equal = dwpli(&segments(&x)).unwrap();
    // Channel 1, which holds the source 6 samples late, at a thousandth of
    // the amplitude of the others.
    let weak = dwpli(&segments(&scaled(&x, [1.0, 1e-3, 1.0, 1.0]))).unwrap();
    for (pair, (w, e)) in all_values(&weak).iter().zip(all_values(&equal)).enumerate() {
        assert!((w - e).abs() < 1e-9, "value {pair}: {w} is not {e}");
    }
    assert_near(weak.alpha[0], 0.6995, 0.002, "alpha of A2-A1");
}

#[test]
fn the_values_do_not_depend_on_the_scale_of_the_signals() {
    let x = lagged_noise(1, 10000);
    let as_given = segments(&x);
    let value = dwpli(&as_given).unwrap();
    let threshold = null_threshold(&as_given, 7).unwrap();
    for factor in [1e-3, 1e3] {
        let other = segments(&scaled(&x, [factor; 4]));
        let other_value = dwpli(&other).unwrap();
        for (pair, (o, v)) in all_values(&other_value)
            .iter()
            .zip(all_values(&value))
            .enumerate()
        {
            assert!(
                (o - v).abs() < 1e-9,
                "times {factor}, value {pair}: {o} is not {v}"
            );
        }
        let other_threshold = null_threshold(&other, 7).unwrap();
        assert_near(
            other_threshold.theta,
            threshold.theta,
            1e-9,
            "theta threshold",
        );
        assert_near(
            other_threshold.alpha,
            threshold.alpha,
            1e-9,
            "alpha threshold",
        );
        assert_near(other_threshold.beta, threshold.beta, 1e-9, "beta threshold");
    }
}

/// The signals of `a_steady_quarter_cycle_lag_is_one_and_zero_lag_is_zero`
/// with every channel multiplied by `scale`.
fn tones(scale: f64) -> Vec<[f64; 4]> {
    let n = 10000;
    let ten = tone(&[(10.0, scale)], 0.0, n);
    let ten_late = tone(&[(10.0, scale)], -FRAC_PI_2, n);
    let six = tone(&[(6.0, scale)], 0.0, n);
    rows(&ten, &ten_late, &ten, &six)
}

#[test]
fn bins_that_hold_only_rounding_are_zero_at_every_scale() {
    let at_one = links(40, &segments(&tones(1.0)), 7).unwrap();
    // Three of alpha's ten bins hold the tone. Channel 1 is a quarter cycle
    // from channels 0 and 2, which are the same: alpha of pairs (0, 1) and
    // (1, 2), at positions 6 and 9, is 0.3. Nothing else holds a signal in
    // two channels at once with a lag between them.
    let mut expected = [0.0; 18];
    expected[6] = 0.3;
    expected[9] = 0.3;
    for (position, (v, e)) in all_values(&at_one.value).iter().zip(expected).enumerate() {
        assert!((v - e).abs() < 1e-9, "value {position}: {v} is not {e}");
    }
    for scale in [1e-5, 1.0, 1e3, 1e5, 1e8] {
        let scaled = links(40, &segments(&tones(scale)), 7).unwrap();
        for (position, (s, v)) in all_values(&scaled.value)
            .iter()
            .zip(all_values(&at_one.value))
            .enumerate()
        {
            assert!(
                (s - v).abs() < 1e-9,
                "times {scale}, value {position}: {s} is not {v}"
            );
        }
        assert_eq!(scaled.drawn, at_one.drawn, "times {scale}");
    }
}

#[test]
fn a_steady_tone_pair_is_in_its_own_null_and_is_not_drawn() {
    // A limit of the time-shift null, on record: two tones of one frequency
    // keep their phase difference under any shift of whole segments, so
    // every shifted copy gives the value again, the threshold equals the
    // value, and the pair is not drawn.
    let n = 10000;
    let ten = tone(&[(10.0, 1.0)], 0.0, n);
    let ten_late = tone(&[(10.0, 1.0)], -FRAC_PI_2, n);
    let silent = vec![0.0; n];
    let result = links(40, &segments(&rows(&ten, &ten_late, &silent, &silent)), 7).unwrap();
    assert_near(result.value.alpha[0], 0.3, 1e-9, "alpha of A2-A1");
    assert_near(
        result.threshold.alpha,
        result.value.alpha[0],
        1e-9,
        "alpha threshold",
    );
    assert!(!result.drawn.alpha[0]);
    assert_eq!(result.drawn.alpha, [false; 6]);
}

#[test]
fn a_channel_that_is_not_finite_has_no_links_and_nothing_is_nan() {
    let clean = lagged_noise(1, 10000);
    let clean_value = dwpli(&segments(&clean)).unwrap();
    let no_nan = |result: &open_eno::analysis::links::Links| {
        let thresholds = [
            result.threshold.theta,
            result.threshold.alpha,
            result.threshold.beta,
        ];
        assert!(all_values(&result.value).iter().all(|v| v.is_finite()));
        assert!(thresholds.iter().all(|v| v.is_finite()));
    };

    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        // One sample of channel 2, which is in two of the 39 segments.
        let mut x = clean.clone();
        x[5100][2] = bad;
        let result = links(40, &segments(&x), 7).unwrap();
        no_nan(&result);
        for band in [result.value.theta, result.value.alpha, result.value.beta] {
            for (pair, (i, j)) in PAIRS.into_iter().enumerate() {
                if i == 2 || j == 2 {
                    assert_eq!(band[pair], 0.0, "{bad}: pair {:?}", (i, j));
                }
            }
        }
        // The pairs without channel 2 are as they were.
        for pair in [0, 2, 4] {
            assert_eq!(result.value.alpha[pair], clean_value.alpha[pair], "{bad}");
        }
        assert!(result.drawn.alpha[0] && result.drawn.alpha[4], "{bad}");
    }

    let result = links(40, &segments(&vec![[f64::NAN; 4]; 10000]), 7).unwrap();
    no_nan(&result);
    assert_eq!(all_values(&result.value), vec![0.0; 18]);
    let zero = BandValues {
        theta: 0.0,
        alpha: 0.0,
        beta: 0.0,
    };
    assert_eq!(result.threshold, zero);
    let nothing = BandValues {
        theta: [false; 6],
        alpha: [false; 6],
        beta: [false; 6],
    };
    assert_eq!(result.drawn, nothing);
}
