//! Two ratios of band powers, and the statistics of a set of their values.
//!
//! The ratios are named the focus index and the calm index. Each is a number
//! computed from the power in the theta, alpha and beta bands; neither is a
//! measurement of a mental state. The band powers are sums over the bins of
//! each band (see [`super::spectrum::band_power`]) and are used as they are,
//! not divided by the width of the band.

use super::Bands;
use serde::{Deserialize, Serialize};

/// Fewest values from which [`baseline_stats`] gives statistics.
pub const MIN_BASELINE_VALUES: usize = 20;

/// Smallest standard deviation, exclusive, that counts as a spread of values.
const MIN_BASELINE_SD: f64 = 1e-9;

/// `numerator / divisor`, or `None` when the divisor is not above 0 or the
/// result is not finite.
fn ratio(numerator: f64, divisor: f64) -> Option<f64> {
    if divisor.is_nan() || divisor <= 0.0 {
        return None;
    }
    Some(numerator / divisor).filter(|v| v.is_finite())
}

/// The focus index: `beta / (alpha + theta)`. `None` when the divisor is not
/// above 0 or the result is not finite.
pub fn focus_index(b: &Bands) -> Option<f64> {
    ratio(b.beta, b.alpha + b.theta)
}

/// The calm index: `alpha / (theta + alpha + beta)`. `None` when the divisor
/// is not above 0 or the result is not finite.
pub fn calm_index(b: &Bands) -> Option<f64> {
    ratio(b.alpha, b.theta + b.alpha + b.beta)
}

/// The focus index and the calm index of the two central channels: each is
/// the mean of the two channels' values, so the division is done for each
/// channel before the mean is taken. `None` if either channel has no value
/// for either index.
pub fn central_indices(c4: &Bands, c3: &Bands) -> Option<(f64, f64)> {
    let focus = (focus_index(c4)? + focus_index(c3)?) / 2.0;
    let calm = (calm_index(c4)? + calm_index(c3)?) / 2.0;
    Some((focus, calm))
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
