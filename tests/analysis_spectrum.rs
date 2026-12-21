#![cfg(feature = "analysis")]

mod common;

use common::signals::{tone, worn};
use open_eno::analysis::spectrum::{
    band_bins, band_power, bin_power, hann, mean_bands, power_in, SegmentFft, ALPHA, BETA,
    BETA_LOW, MUSCLE, THETA,
};
use open_eno::analysis::{Bands, C3};

/// Band power of one 2 second segment of a sum of sine waves.
fn bands(parts: &[(f64, f64)], phase: f64) -> Bands {
    band_power(&SegmentFft::new().coefficients(&tone(parts, phase, 500)))
}

#[test]
fn bins_are_half_open() {
    assert_eq!(band_bins(THETA), 8..16);
    assert_eq!(band_bins(ALPHA), 16..26);
    assert_eq!(band_bins(BETA), 26..60);
    assert_eq!(band_bins(BETA_LOW), 26..40);
    assert_eq!(band_bins(MUSCLE), 60..90);
}

#[test]
fn power_in_counts_only_its_band() {
    let c =
        SegmentFft::new().coefficients(&tone(&[(16.0, 10.0), (20.0, 20.0), (38.0, 4.0)], 0.0, 500));
    // 50 from the 16 Hz tone and a sixth of the 20 Hz tone's 200, which sits
    // on the upper edge.
    let low = power_in(&c, BETA_LOW);
    assert!((low - 83.333333).abs() < 1e-6, "{low}");
    let muscle = power_in(&c, MUSCLE);
    assert!((muscle - 8.0).abs() < 1e-6, "{muscle}");
}

#[test]
fn a_10_hz_sine_of_20_microvolts_gives_200_in_alpha() {
    let b = bands(&[(10.0, 20.0)], 0.0);
    assert!(
        (b.alpha - 200.0).abs() < 1e-9 && b.theta < 1e-9 && b.beta < 1e-9,
        "{b:?}"
    );
}

#[test]
fn a_mixture_gives_each_band_its_own_power() {
    let b = bands(&[(6.0, 10.0), (10.0, 20.0), (20.0, 10.0)], 0.0);
    assert!(
        (b.theta - 50.0).abs() < 1e-9
            && (b.alpha - 200.0).abs() < 1e-9
            && (b.beta - 50.0).abs() < 1e-9,
        "{b:?}"
    );
}

#[test]
fn a_tone_on_a_band_edge_is_split_one_sixth_to_five_sixths() {
    let b = bands(&[(13.0, 20.0)], 0.0);
    assert!(
        (b.alpha - 33.333333).abs() < 1e-6 && (b.beta - 166.666667).abs() < 1e-6,
        "{b:?}"
    );
}

#[test]
fn a_tone_between_bins_keeps_its_power() {
    for phase in [0.0, 1.0] {
        let b = bands(&[(10.25, 20.0)], phase);
        assert!(
            (b.alpha - 200.0).abs() < 0.01 && b.theta + b.beta < 0.01,
            "{b:?}"
        );
    }
}

#[test]
fn power_over_all_bins_equals_the_windowed_signal_power_on_the_worn_recording() {
    let x: Vec<f64> = worn()[2000..2500].iter().map(|r| r[C3]).collect();
    let c = SegmentFft::new().coefficients(&x);
    let inner: f64 = c[1..250].iter().map(|&v| bin_power(v)).sum();
    let total = inner + (bin_power(c[0]) + bin_power(c[250])) / 2.0;
    let w = hann(500);
    let want = x.iter().zip(&w).map(|(v, w)| (v * w).powi(2)).sum::<f64>() / 187.5;
    assert!((total / want - 1.0).abs() < 1e-9);
}

#[test]
fn the_mean_of_segments_is_taken_band_by_band() {
    assert_eq!(mean_bands(&[]), None);
    let a = Bands {
        theta: 50.0,
        alpha: 200.0,
        beta: 50.0,
    };
    let b = Bands {
        theta: 50.0,
        alpha: 50.0,
        beta: 200.0,
    };
    let want = Bands {
        theta: 50.0,
        alpha: 125.0,
        beta: 125.0,
    };
    assert_eq!(mean_bands(&[a, b]), Some(want));
}
