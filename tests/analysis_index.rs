#![cfg(feature = "analysis")]

use open_eno::analysis::index::{
    baseline_stats, calm_index, central_indices, focus_index, mean_index_bands, muscle_level,
    BaselineStats, IndexBands, MIN_BASELINE_VALUES, MUSCLE_FLOOR_UV2,
};

/// Band powers with most of the power in alpha.
const ALPHA_HEAVY: IndexBands = IndexBands {
    theta: 50.0,
    alpha: 200.0,
    beta_low: 50.0,
    muscle: 1.0,
};

/// Band powers with most of the power in 13 to 20 Hz.
const BETA_HEAVY: IndexBands = IndexBands {
    theta: 50.0,
    alpha: 50.0,
    beta_low: 200.0,
    muscle: 1.0,
};

/// The whole numbers from 1 to `n`.
fn one_to(n: usize) -> Vec<f64> {
    (1..=n).map(|v| v as f64).collect()
}

// The expected values are given to six places, as the others are; some of
// them are the logarithm of 2 or of 10.
#[allow(clippy::approx_constant)]
#[test]
fn indices_of_known_powers() {
    let focus = focus_index(&ALPHA_HEAVY).unwrap();
    let calm = calm_index(&ALPHA_HEAVY).unwrap();
    assert!((focus + 1.609438).abs() < 1e-6, "{focus}");
    assert!((calm - 0.693147).abs() < 1e-6, "{calm}");

    let focus = focus_index(&BETA_HEAVY).unwrap();
    let calm = calm_index(&BETA_HEAVY).unwrap();
    assert!((focus - 0.693147).abs() < 1e-6, "{focus}");
    assert!((calm + 1.609438).abs() < 1e-6, "{calm}");

    assert_eq!(MUSCLE_FLOOR_UV2, 0.1);
    for b in [ALPHA_HEAVY, BETA_HEAVY] {
        let level = muscle_level(&b).unwrap();
        assert!(level.abs() < 1e-6, "{level}");
    }
    // A level below the floor counts as the floor.
    for muscle in [0.01, 0.0] {
        let level = muscle_level(&IndexBands {
            muscle,
            ..ALPHA_HEAVY
        })
        .unwrap();
        assert!((level + 2.302585).abs() < 1e-6, "{muscle}: {level}");
    }
}

#[test]
fn two_channels_are_averaged_after_the_division() {
    let indices = central_indices(&ALPHA_HEAVY, &BETA_HEAVY).unwrap();
    assert!((indices.focus + 0.458145).abs() < 1e-6, "{indices:?}");
    assert!((indices.calm + 0.458145).abs() < 1e-6, "{indices:?}");
    assert!(indices.muscle.abs() < 1e-6, "{indices:?}");
    // -0.336472 is the logarithm of the ratio of the mean powers:
    // ln(125 / (125 + 50)).
    assert!((indices.focus + 0.336472).abs() > 0.1, "{indices:?}");
}

// The two indices share all three band powers. More theta lowers both;
// more alpha raises calm and lowers focus; more 13 to 20 Hz power raises
// focus and lowers calm.
#[allow(clippy::approx_constant)]
#[test]
fn the_indices_can_move_together_and_apart() {
    let bands = |theta: f64, alpha: f64, beta_low: f64| IndexBands {
        theta,
        alpha,
        beta_low,
        muscle: 1.0,
    };
    let near = |actual: f64, expected: f64| {
        assert!((actual - expected).abs() < 1e-6, "{actual} for {expected}");
    };
    let start = bands(50.0, 50.0, 50.0);
    near(focus_index(&start).unwrap(), -0.693147);
    near(calm_index(&start).unwrap(), -0.693147);

    // Together: theta falls from 50 to 10 and both indices rise.
    let less_theta = bands(10.0, 50.0, 50.0);
    near(focus_index(&less_theta).unwrap(), -0.182322);
    near(calm_index(&less_theta).unwrap(), -0.182322);

    // Apart: alpha rises from 50 to 200; calm rises and focus falls.
    let more_alpha = bands(50.0, 200.0, 50.0);
    near(focus_index(&more_alpha).unwrap(), -1.609438);
    near(calm_index(&more_alpha).unwrap(), 0.693147);

    // Apart the other way: 13 to 20 Hz rises from 50 to 200.
    let more_beta = bands(50.0, 50.0, 200.0);
    near(focus_index(&more_beta).unwrap(), 0.693147);
    near(calm_index(&more_beta).unwrap(), -1.609438);
}

#[test]
fn no_power_gives_no_index() {
    let zero = IndexBands {
        theta: 0.0,
        alpha: 0.0,
        beta_low: 0.0,
        muscle: 0.0,
    };
    let nan = IndexBands {
        theta: f64::NAN,
        alpha: f64::NAN,
        beta_low: f64::NAN,
        muscle: f64::NAN,
    };
    for b in [zero, nan] {
        assert_eq!(focus_index(&b), None, "{b:?}");
        assert_eq!(calm_index(&b), None, "{b:?}");
        assert_eq!(central_indices(&b, &b), None, "{b:?}");
        assert_eq!(central_indices(&ALPHA_HEAVY, &b), None, "{b:?}");
        assert_eq!(central_indices(&b, &ALPHA_HEAVY), None, "{b:?}");
    }
    // No alpha: the logarithm of zero is not a value.
    let no_alpha = IndexBands {
        alpha: 0.0,
        ..BETA_HEAVY
    };
    assert_eq!(calm_index(&no_alpha), None);
    assert_eq!(mean_index_bands(&[]), None);
}

#[test]
fn baseline_of_known_values() {
    let s = baseline_stats(&one_to(21)).unwrap();
    assert!((s.median - 11.0).abs() < 1e-6, "{s:?}");
    assert!((s.sd - 6.204837).abs() < 1e-6, "{s:?}");
    assert_eq!(s.n, 21);

    let s = baseline_stats(&one_to(20)).unwrap();
    assert!((s.median - 10.5).abs() < 1e-6, "{s:?}");
    assert!((s.sd - 5.916080).abs() < 1e-6, "{s:?}");
    assert_eq!(s.n, 20);
}

// Expected values from Python's statistics.median and statistics.stdev.
// Taken in the order given, the middle value of the 21 is 0.41 and the mean
// of the two middle values of the first 20 is 0.35.
#[test]
fn baseline_of_values_that_are_not_in_order() {
    let values = [
        0.31, 0.12, 0.45, 0.27, 0.09, 0.38, 0.22, 0.51, 0.17, 0.29, 0.41, 0.05, 0.33, 0.24, 0.48,
        0.14, 0.36, 0.19, 0.43, 0.26, 0.07,
    ];
    let s = baseline_stats(&values).unwrap();
    assert!((s.median - 0.27).abs() < 1e-9, "{s:?}");
    assert!((s.sd - 0.138694594).abs() < 1e-9, "{s:?}");
    assert_eq!(s.n, 21);

    let s = baseline_stats(&values[..20]).unwrap();
    assert!((s.median - 0.28).abs() < 1e-9, "{s:?}");
    assert!((s.sd - 0.133908846).abs() < 1e-9, "{s:?}");
    assert_eq!(s.n, 20);
}

#[test]
fn too_few_values_or_no_spread_is_no_baseline() {
    assert_eq!(MIN_BASELINE_VALUES, 20);
    assert_eq!(baseline_stats(&one_to(19)), None);

    assert_eq!(baseline_stats(&[0.3; 20]), None);

    let mut nearly_flat = vec![0.3; 19];
    nearly_flat.push(0.3 + 1e-12);
    assert_eq!(baseline_stats(&nearly_flat), None);

    let mut with_nan = one_to(21);
    with_nan[5] = f64::NAN;
    assert_eq!(baseline_stats(&with_nan), None);
}

#[test]
fn z_is_distance_in_baseline_sds() {
    let s = BaselineStats {
        median: 0.2,
        sd: 0.05,
        n: 20,
    };
    assert!((s.z(0.25) - 1.0).abs() < 1e-12, "{}", s.z(0.25));
    assert!((s.z(0.175) + 0.5).abs() < 1e-12, "{}", s.z(0.175));
}
