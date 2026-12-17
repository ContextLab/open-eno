#![cfg(feature = "analysis")]

use open_eno::analysis::index::{
    baseline_stats, calm_index, central_indices, focus_index, BaselineStats, MIN_BASELINE_VALUES,
};
use open_eno::analysis::Bands;

/// Band powers with most of the power in alpha.
const ALPHA_HEAVY: Bands = Bands {
    theta: 50.0,
    alpha: 200.0,
    beta: 50.0,
};

/// Band powers with most of the power in beta.
const BETA_HEAVY: Bands = Bands {
    theta: 50.0,
    alpha: 50.0,
    beta: 200.0,
};

/// The whole numbers from 1 to `n`.
fn one_to(n: usize) -> Vec<f64> {
    (1..=n).map(|v| v as f64).collect()
}

#[test]
fn indices_of_known_powers() {
    let focus = focus_index(&ALPHA_HEAVY).unwrap();
    let calm = calm_index(&ALPHA_HEAVY).unwrap();
    assert!((focus - 0.2).abs() < 1e-6, "{focus}");
    assert!((calm - 0.666667).abs() < 1e-6, "{calm}");

    let focus = focus_index(&BETA_HEAVY).unwrap();
    let calm = calm_index(&BETA_HEAVY).unwrap();
    assert!((focus - 2.0).abs() < 1e-6, "{focus}");
    assert!((calm - 0.166667).abs() < 1e-6, "{calm}");
}

#[test]
fn two_channels_are_averaged_after_the_division() {
    let (focus, calm) = central_indices(&ALPHA_HEAVY, &BETA_HEAVY).unwrap();
    assert!((focus - 1.1).abs() < 1e-6, "{focus}");
    assert!((calm - 0.416667).abs() < 1e-6, "{calm}");
    // 0.714286 is the ratio of the mean powers: 125 / (125 + 50).
    assert!((focus - 0.714286).abs() > 0.3, "{focus}");
}

#[test]
fn no_power_gives_no_index() {
    let zero = Bands {
        theta: 0.0,
        alpha: 0.0,
        beta: 0.0,
    };
    let nan = Bands {
        theta: f64::NAN,
        alpha: f64::NAN,
        beta: f64::NAN,
    };
    for b in [zero, nan] {
        assert_eq!(focus_index(&b), None, "{b:?}");
        assert_eq!(calm_index(&b), None, "{b:?}");
        assert_eq!(central_indices(&b, &b), None, "{b:?}");
        assert_eq!(central_indices(&ALPHA_HEAVY, &b), None, "{b:?}");
        assert_eq!(central_indices(&b, &ALPHA_HEAVY), None, "{b:?}");
    }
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
