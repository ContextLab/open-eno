//! Two indices and a muscle level computed from band powers, and the
//! statistics of a set of their values.
//!
//! The two are named the focus index and the calm index. Each is the
//! logarithm of a ratio of the power in theta (4 to 8 Hz), alpha (8 to
//! 13 Hz) and the lower part of beta (13 to 20 Hz); neither is a measurement
//! of a mental state. The calm index is the logit of alpha's share of the
//! power from 4 to 20 Hz, that is, relative alpha.
//!
//! Both indices are built from the same three powers, so they are not two
//! independent readings. More theta lowers both. More alpha raises the calm
//! index and lowers the focus index; more power from 13 to 20 Hz does the
//! reverse. With all three powers at 50 both indices are −0.693. If theta
//! falls to 10 they move together, both to −0.182. If instead alpha rises
//! to 200 they move apart: calm to 0.693, focus to −1.609.
//!
//! Beta stops at 20 Hz here because power above that at the
//! scalp is largely from muscle; the power from 30 to 45 Hz is kept apart
//! as a muscle level. The band powers are sums over the bins of each band
//! (see [`super::spectrum::power_in`]) and are used as they are, not divided
//! by the width of the band.

use super::spectrum::{power_in, Complex, ALPHA, BETA_LOW, MUSCLE, THETA};
use serde::{Deserialize, Serialize};

/// Fewest values from which [`baseline_stats`] gives statistics.
pub const MIN_BASELINE_VALUES: usize = 20;

/// Smallest standard deviation, exclusive, that counts as a spread of values.
const MIN_BASELINE_SD: f64 = 1e-9;

/// The smallest power from 30 to 45 Hz that [`muscle_level`] tells apart,
/// in µV²: a smaller one counts as this. It keeps the rounding remainder of
/// a signal with nothing in that band from looking like a change of level.
/// A convention, provisional.
pub const MUSCLE_FLOOR_UV2: f64 = 0.1;

/// The power of one signal in the bands the indices use, in µV².
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IndexBands {
    /// 4 to 8 Hz.
    pub theta: f64,
    /// 8 to 13 Hz.
    pub alpha: f64,
    /// 13 to 20 Hz.
    pub beta_low: f64,
    /// 30 to 45 Hz.
    pub muscle: f64,
}

/// The power in the bands the indices use, from the transform of one
/// segment.
///
/// # Panics
///
/// Panics unless there are [`super::spectrum::BINS`] coefficients.
pub fn index_bands(coefficients: &[Complex<f64>]) -> IndexBands {
    IndexBands {
        theta: power_in(coefficients, THETA),
        alpha: power_in(coefficients, ALPHA),
        beta_low: power_in(coefficients, BETA_LOW),
        muscle: power_in(coefficients, MUSCLE),
    }
}

/// The mean over segments of the power in each band, or `None` when there
/// are no segments.
pub fn mean_index_bands(segments: &[IndexBands]) -> Option<IndexBands> {
    if segments.is_empty() {
        return None;
    }
    let n = segments.len() as f64;
    let mean = |value: fn(&IndexBands) -> f64| segments.iter().map(value).sum::<f64>() / n;
    Some(IndexBands {
        theta: mean(|b| b.theta),
        alpha: mean(|b| b.alpha),
        beta_low: mean(|b| b.beta_low),
        muscle: mean(|b| b.muscle),
    })
}

/// `value` when it is finite.
fn finite(value: f64) -> Option<f64> {
    value.is_finite().then_some(value)
}

/// The focus index: `ln(beta_low / (alpha + theta))`. `None` unless that is
/// finite, as when a power is zero.
pub fn focus_index(b: &IndexBands) -> Option<f64> {
    finite((b.beta_low / (b.alpha + b.theta)).ln())
}

/// The calm index: `ln(alpha / (theta + beta_low))`, the logit of alpha's
/// share of the power from 4 to 20 Hz. `None` unless that is finite, as when
/// a power is zero.
pub fn calm_index(b: &IndexBands) -> Option<f64> {
    finite((b.alpha / (b.theta + b.beta_low)).ln())
}

/// The muscle level: the logarithm of the power from 30 to 45 Hz, a power
/// below [`MUSCLE_FLOOR_UV2`] counting as that. `None` unless it is finite.
pub fn muscle_level(b: &IndexBands) -> Option<f64> {
    // Written so that a power that is not a number stays one.
    let power = if b.muscle < MUSCLE_FLOOR_UV2 {
        MUSCLE_FLOOR_UV2
    } else {
        b.muscle
    };
    finite(power.ln())
}

/// The two indices and the muscle level of the central channels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Indices {
    pub focus: f64,
    pub calm: f64,
    pub muscle: f64,
}

/// The focus index, the calm index and the muscle level of the two central
/// channels: each is the mean of the two channels' values, so the logarithm
/// is taken for each channel before the mean is. `None` if either channel
/// has no value for any of the three.
pub fn central_indices(c4: &IndexBands, c3: &IndexBands) -> Option<Indices> {
    Some(Indices {
        focus: (focus_index(c4)? + focus_index(c3)?) / 2.0,
        calm: (calm_index(c4)? + calm_index(c3)?) / 2.0,
        muscle: (muscle_level(c4)? + muscle_level(c3)?) / 2.0,
    })
}

/// The median, standard deviation and count of a set of values.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BaselineStats {
    /// The middle value, or the mean of the two middle values of an even
    /// count.
    pub median: f64,
    /// The standard deviation about the mean, dividing by `n − 1`.
    pub sd: f64,
    /// The number of values.
    pub n: usize,
}

impl BaselineStats {
    /// The distance of `x` from the median in standard deviations:
    /// `(x − median) / sd`.
    pub fn z(&self, x: f64) -> f64 {
        (x - self.median) / self.sd
    }
}

/// The statistics of `values`, or `None` unless there are at least
/// [`MIN_BASELINE_VALUES`] of them, every one is finite and their standard
/// deviation is above 1e-9.
pub fn baseline_stats(values: &[f64]) -> Option<BaselineStats> {
    let n = values.len();
    if n < MIN_BASELINE_VALUES || values.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let median = if n.is_multiple_of(2) {
        (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0
    } else {
        sorted[n / 2]
    };
    let mean = values.iter().sum::<f64>() / n as f64;
    let sum_of_squares: f64 = values.iter().map(|v| (v - mean).powi(2)).sum();
    let sd = (sum_of_squares / (n - 1) as f64).sqrt();
    // Written so that a sum that overflowed to infinity is refused as well.
    if !(sd > MIN_BASELINE_SD && sd.is_finite()) {
        return None;
    }
    Some(BaselineStats { median, sd, n })
}
