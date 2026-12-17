//! Spectra of 2 second segments and the power in the theta, alpha and beta
//! bands, and in the two bands the indices use beside them.
//!
//! A segment of [`SEGMENT_SAMPLES`] samples at 250 Hz is multiplied by a Hann
//! window and transformed. Bin `k` is centred on `k / 2` Hz. Powers are in
//! µV² and scaled so that a sine wave of amplitude `a` µV has a total power
//! of `a² / 2`.

use super::{Bands, SEGMENT_SAMPLES};
use rustfft::{Fft, FftPlanner};
use std::f64::consts::TAU;
use std::sync::Arc;

pub use rustfft::num_complex::Complex;

/// Bins kept from the transform of one segment: 0 Hz to 125 Hz in steps of
/// 0.5 Hz.
pub const BINS: usize = 251;

/// Theta band, in Hz: from the first value up to but not including the second.
pub const THETA: (f64, f64) = (4.0, 8.0);
/// Alpha band, in Hz: from the first value up to but not including the second.
pub const ALPHA: (f64, f64) = (8.0, 13.0);
/// Beta band, in Hz: from the first value up to but not including the second.
pub const BETA: (f64, f64) = (13.0, 30.0);
/// The lower part of beta, in Hz, which the indices use
/// ([`super::index`]): from the first value up to but not including the
/// second.
pub const BETA_LOW: (f64, f64) = (13.0, 20.0);
/// The band of the muscle level ([`super::index::muscle_level`]), in Hz:
/// from the first value up to but not including the second.
pub const MUSCLE: (f64, f64) = (30.0, 45.0);

/// Sample rate of the headset, in Hz.
const SAMPLE_RATE_HZ: f64 = 250.0;
/// Sum of the squares of the Hann window of [`SEGMENT_SAMPLES`] samples.
const WINDOW_SQUARED_SUM: f64 = 187.5;

/// The periodic Hann window of `n` samples: `0.5 − 0.5 cos(2π i / n)`.
pub fn hann(n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| 0.5 - 0.5 * (TAU * i as f64 / n as f64).cos())
        .collect()
}

/// The bins of a band given in Hz: the bin at the lower edge is in the band,
/// the bin at the upper edge is not.
pub fn band_bins(band: (f64, f64)) -> std::ops::Range<usize> {
    let bin = |hz: f64| (hz * SEGMENT_SAMPLES as f64 / SAMPLE_RATE_HZ).round() as usize;
    bin(band.0)..bin(band.1)
}

/// The transform of one segment, planned once and used for every segment.
pub struct SegmentFft {
    fft: Arc<dyn Fft<f64>>,
    window: Vec<f64>,
}

impl SegmentFft {
    /// Plans the forward transform of [`SEGMENT_SAMPLES`] samples.
    pub fn new() -> SegmentFft {
        SegmentFft {
            fft: FftPlanner::<f64>::new().plan_fft_forward(SEGMENT_SAMPLES),
            window: hann(SEGMENT_SAMPLES),
        }
    }

    /// Bins 0 to 250 of the transform of the segment times the Hann window,
    /// not normalised.
    ///
    /// # Panics
    ///
    /// Panics unless the segment holds [`SEGMENT_SAMPLES`] samples.
    pub fn coefficients(&self, segment: &[f64]) -> Vec<Complex<f64>> {
        assert_eq!(
            segment.len(),
            SEGMENT_SAMPLES,
            "a segment is {SEGMENT_SAMPLES} samples"
        );
        let mut buffer: Vec<Complex<f64>> = segment
            .iter()
            .zip(&self.window)
            .map(|(v, w)| Complex::new(v * w, 0.0))
            .collect();
        self.fft.process(&mut buffer);
        buffer.truncate(BINS);
        buffer
    }
}

impl Default for SegmentFft {
    fn default() -> SegmentFft {
        SegmentFft::new()
    }
}

/// Power of one bin in µV²: `2 |c|² / (500 × 187.5)`. The factor 2 counts
/// the matching negative frequency, so bins 0 and 250, which have none,
/// come out doubled.
pub fn bin_power(c: Complex<f64>) -> f64 {
    2.0 * c.norm_sqr() / (SEGMENT_SAMPLES as f64 * WINDOW_SQUARED_SUM)
}

/// Power in one band given in Hz, in µV²: the sum of [`bin_power`] over
/// [`band_bins`] of the band.
///
/// # Panics
///
/// Panics unless there are [`BINS`] coefficients.
pub fn power_in(coefficients: &[Complex<f64>], band: (f64, f64)) -> f64 {
    assert_eq!(coefficients.len(), BINS, "a spectrum is {BINS} bins");
    coefficients[band_bins(band)]
        .iter()
        .map(|&c| bin_power(c))
        .sum()
}

/// Power in each band, in µV²: [`power_in`] theta, alpha and beta.
///
/// # Panics
///
/// Panics unless there are [`BINS`] coefficients.
pub fn band_power(coefficients: &[Complex<f64>]) -> Bands {
    Bands {
        theta: power_in(coefficients, THETA),
        alpha: power_in(coefficients, ALPHA),
        beta: power_in(coefficients, BETA),
    }
}

/// The mean over segments of the power in each band, or `None` when there
/// are no segments.
pub fn mean_bands(segments: &[Bands]) -> Option<Bands> {
    if segments.is_empty() {
        return None;
    }
    let n = segments.len() as f64;
    let mean = |value: fn(&Bands) -> f64| segments.iter().map(value).sum::<f64>() / n;
    Some(Bands {
        theta: mean(|b| b.theta),
        alpha: mean(|b| b.alpha),
        beta: mean(|b| b.beta),
    })
}
