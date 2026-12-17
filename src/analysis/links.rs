//! The debiased weighted phase-lag index (dwPLI) between the six pairs of
//! sensors, and the value it has to exceed for a link to be drawn.
//!
//! The index of a pair in a band is computed from the imaginary part of the
//! cross-spectrum of the two signals over a run of segments (Vinck and
//! others 2011, <https://doi.org/10.1016/j.neuroimage.2011.01.055>, the
//! debiased estimator). It is near 1 when one signal steadily leads or lags
//! the other at the band's frequencies, and near 0 when the two have no
//! steady phase difference or one of exactly zero or half a cycle. It can be
//! a little below 0. It is a number computed from two signals: it does not
//! say what produced the lag.
//!
//! The threshold comes from the same segments with the channels shifted
//! against each other in time, which keeps each channel's own spectrum and
//! removes any steady phase difference between channels.
//!
//! # The signals the links are computed on
//!
//! The functions here take whatever four signals they are given. The session
//! analysis gives them the four channels as the headset delivers them, after
//! the filters, with no re-referencing. On signals re-referenced to the mean
//! of the four channels, the imaginary cross-spectra of each sensor with the
//! other three sum to zero, so the six values of a segment have only three
//! degrees of freedom, and a sensor whose signal is unrelated to the others
//! still shows links: in generated noise where two pairs share a lagged
//! source and one channel is independent, five of the six alpha links stood
//! above the threshold after re-referencing and only the two lagged pairs
//! did without it. The cost of using the signals as delivered is that the
//! values depend on where the hardware reference is, which is not known.

use super::spectrum::{band_bins, Complex, ALPHA, BETA, THETA};
use super::BandValues;
use serde::Serialize;

/// The six pairs of channels, as positions in a sample row: A2–A1, A2–C4,
/// A2–C3, A1–C4, A1–C3, C4–C3.
pub const PAIRS: [(usize, usize); 6] = [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)];

/// Length of the window the links are computed over, in seconds.
pub const LINK_WINDOW_S: u64 = 40;
/// Time between one computation of the links and the next, in seconds.
pub const LINK_STEP_S: u64 = 5;
/// Fewest segments from which the links are computed.
pub const MIN_LINK_SEGMENTS: usize = 30;
/// Number of shifted copies of the segments the threshold is taken from.
pub const SURROGATES: usize = 40;

/// The part of the sorted surrogate maxima below the threshold.
const THRESHOLD_QUANTILE: f64 = 0.95;
/// Smallest denominator, exclusive, for which a bin has a value.
const MIN_DENOMINATOR: f64 = 1e-30;
/// Smallest sum of `|I|` over the segments, as a part of the larger of the
/// two channels' summed power in the bin, for which a bin has a value.
const MIN_CROSS_PART: f64 = 1e-9;
/// Smallest distance around the circle of segments between the shifts of
/// two channels.
const MIN_SHIFT_DISTANCE: usize = 2;

/// The coefficients of one segment for each of the four channels, as
/// [`super::spectrum::SegmentFft::coefficients`] gives them.
pub type SegmentCoefficients = [Vec<Complex<f64>>; 4];

/// The SplitMix64 generator: the same seed always gives the same values.
#[derive(Debug, Clone)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// A generator that starts from `seed`.
    pub fn new(seed: u64) -> SplitMix64 {
        SplitMix64 { state: seed }
    }

    /// The next value.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

/// A shift for each channel, in segments, each below `k`: four values
/// `next_u64() % k` in channel order, all four drawn again until every two
/// are at least 2 apart around the circle of `k`.
///
/// # Panics
///
/// Panics if `k` is below 8. Four shifts that are each 2 apart need 8
/// places around the circle, so with fewer no draw could be accepted and
/// the function would not return. [`null_threshold`] calls it with at least
/// [`MIN_LINK_SEGMENTS`].
pub fn surrogate_shifts(rng: &mut SplitMix64, k: usize) -> [usize; 4] {
    assert!(
        k >= 4 * MIN_SHIFT_DISTANCE,
        "four shifts {MIN_SHIFT_DISTANCE} apart need at least 8 segments, not {k}"
    );
    loop {
        let shifts: [usize; 4] = std::array::from_fn(|_| (rng.next_u64() % k as u64) as usize);
        let apart = PAIRS.iter().all(|&(i, j)| {
            let d = shifts[i].abs_diff(shifts[j]);
            d.min(k - d) >= MIN_SHIFT_DISTANCE
        });
        if apart {
            return shifts;
        }
    }
}

/// The dwPLI of each pair in each band, where channel `c` of segment `r` is
/// channel `c` of `segments[(r + shifts[c]) % K]`.
fn shifted_dwpli(segments: &[SegmentCoefficients], shifts: [usize; 4]) -> BandValues<[f64; 6]> {
    let k = segments.len();
    let bin_value = |(i, j): (usize, usize), f: usize| -> f64 {
        let mut sum = 0.0;
        let mut sum_of_magnitudes = 0.0;
        let mut sum_of_squares = 0.0;
        let mut power = [0.0, 0.0];
        for r in 0..k {
            let a = segments[(r + shifts[i]) % k][i][f];
            let b = segments[(r + shifts[j]) % k][j][f];
            let imaginary = (a * b.conj()).im;
            sum += imaginary;
            sum_of_magnitudes += imaginary.abs();
            sum_of_squares += imaginary * imaginary;
            power[0] += a.norm_sqr();
            power[1] += b.norm_sqr();
        }
        let denominator = sum_of_magnitudes * sum_of_magnitudes - sum_of_squares;
        // Both sides are sums over the same segments of products of two
        // coefficients as the transform gives them, so no scaling is needed.
        let above_rounding = sum_of_magnitudes >= MIN_CROSS_PART * power[0].max(power[1]);
        if above_rounding && denominator > MIN_DENOMINATOR {
            (sum * sum - sum_of_squares) / denominator
        } else {
            0.0
        }
    };
    let band = |band: (f64, f64)| -> [f64; 6] {
        let bins = band_bins(band);
        let count = bins.len() as f64;
        PAIRS.map(|pair| bins.clone().map(|f| bin_value(pair, f)).sum::<f64>() / count)
    };
    BandValues {
        theta: band(THETA),
        alpha: band(ALPHA),
        beta: band(BETA),
    }
}

/// The dwPLI of each pair, in the order of [`PAIRS`], in each band, or
/// `None` when there are fewer than [`MIN_LINK_SEGMENTS`] segments.
///
/// For a pair `(i, j)` and a bin, with `I` the imaginary part of
/// `X_i × conj(X_j)` in each segment, the value of the bin is
/// `((Σ I)² − Σ I²) / ((Σ |I|)² − Σ I²)`. The value of a band is the mean
/// over its bins.
///
/// A bin is 0 instead in two cases:
///
/// - `Σ |I|` is below 1e-9 times the larger of `Σ |X_i|²` and `Σ |X_j|²`,
///   the sums being over the same segments. A channel with no signal in a
///   bin still has the rounding of the transform there, about 1e-15 of the
///   largest coefficient of the segment. Next to a channel that does hold a
///   signal, that makes `I` small but far from zero, and the estimator would
///   return a value made of rounding alone. Both sides of the comparison
///   scale with the square of the signals, so the rule does not depend on
///   their units, and a channel at a thousandth of the amplitude of the
///   other keeps its value.
/// - The denominator is not above 1e-30, which covers signals that are all
///   zero.
///
/// The shifted copies behind [`null_threshold`] are computed by the same
/// rule.
///
/// # Panics
///
/// Panics if a channel of a segment has fewer coefficients than the beta
/// band reaches.
pub fn dwpli(segments: &[SegmentCoefficients]) -> Option<BandValues<[f64; 6]>> {
    if segments.len() < MIN_LINK_SEGMENTS {
        return None;
    }
    Some(shifted_dwpli(segments, [0; 4]))
}

/// The value at `quantile` of the way through the sorted `values`, with
/// linear interpolation between neighbours.
fn percentile(values: &mut [f64], quantile: f64) -> f64 {
    values.sort_by(f64::total_cmp);
    let position = quantile * (values.len() - 1) as f64;
    let below = position.floor() as usize;
    let above = (below + 1).min(values.len() - 1);
    let fraction = position - below as f64;
    values[below] + fraction * (values[above] - values[below])
}

/// The value in each band that the dwPLI of a pair has to exceed, or `None`
/// when there are fewer than [`MIN_LINK_SEGMENTS`] segments.
///
/// [`SURROGATES`] times, with a generator started from `seed`, each channel
/// is shifted by its own number of segments ([`surrogate_shifts`]), the
/// dwPLI is computed, and the largest of the six values of each band is
/// kept. The threshold of a band is the 95th percentile of those largest
/// values. The same segments and seed always give the same thresholds.
///
/// # Panics
///
/// As [`dwpli`].
pub fn null_threshold(segments: &[SegmentCoefficients], seed: u64) -> Option<BandValues<f64>> {
    if segments.len() < MIN_LINK_SEGMENTS {
        return None;
    }
    let mut rng = SplitMix64::new(seed);
    let largest = |values: [f64; 6]| values.into_iter().fold(f64::NEG_INFINITY, f64::max);
    let mut theta = Vec::with_capacity(SURROGATES);
    let mut alpha = Vec::with_capacity(SURROGATES);
    let mut beta = Vec::with_capacity(SURROGATES);
    for _ in 0..SURROGATES {
        let shifts = surrogate_shifts(&mut rng, segments.len());
        let value = shifted_dwpli(segments, shifts);
        theta.push(largest(value.theta));
        alpha.push(largest(value.alpha));
        beta.push(largest(value.beta));
    }
    Some(BandValues {
        theta: percentile(&mut theta, THRESHOLD_QUANTILE),
        alpha: percentile(&mut alpha, THRESHOLD_QUANTILE),
        beta: percentile(&mut beta, THRESHOLD_QUANTILE),
    })
}

/// The dwPLI of the six pairs over one window, the thresholds, and which
/// pairs are above them.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Links {
    /// The second of the session at which the window ends.
    pub window_end_s: u64,
    /// The number of segments the values were computed from.
    pub segments: usize,
    /// The dwPLI of each pair, in the order of [`PAIRS`], in each band.
    pub value: BandValues<[f64; 6]>,
    /// The threshold of each band.
    pub threshold: BandValues<f64>,
    /// Whether the value of each pair is above the threshold of its band.
    pub drawn: BandValues<[bool; 6]>,
}

/// The links of the window that ends at `window_end_s`, or `None` when there
/// are fewer than [`MIN_LINK_SEGMENTS`] segments. The thresholds are
/// [`null_threshold`] with the seed `seed + window_end_s`, wrapping.
///
/// # Panics
///
/// As [`dwpli`].
pub fn links(window_end_s: u64, segments: &[SegmentCoefficients], seed: u64) -> Option<Links> {
    let value = dwpli(segments)?;
    let threshold = null_threshold(segments, seed.wrapping_add(window_end_s))?;
    let above = |values: [f64; 6], threshold: f64| values.map(|v| v > threshold);
    Some(Links {
        window_end_s,
        segments: segments.len(),
        drawn: BandValues {
            theta: above(value.theta, threshold.theta),
            alpha: above(value.alpha, threshold.alpha),
            beta: above(value.beta, threshold.beta),
        },
        value,
        threshold,
    })
}
