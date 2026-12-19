//! Three numbers computed from one segment of one sensor, a contact class
//! computed from them, and the rule for whether a segment is used.
//!
//! The class is the result of comparing the three numbers with fixed limits.
//! It is not a measurement of the electrical contact between a sensor and
//! the skin.

use super::filter::Mains;
use super::spectrum::{bin_power, SegmentFft};
use super::SEGMENT_SAMPLES;
use serde::{Deserialize, Serialize};

/// Samples at each end of a segment whose means give the drift: half a
/// second at 250 Hz.
const DRIFT_SAMPLES: usize = 125;
/// Bins on each side of the mains bin that count towards the mains level:
/// 1 Hz in steps of 0.5 Hz.
const MAINS_HALF_WIDTH_BINS: usize = 2;
/// Bins in 1 Hz: a segment of 2 seconds gives steps of 0.5 Hz.
const BINS_PER_HZ: f64 = 2.0;

/// The class of one sensor's contact in one segment, from [`classify`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Contact {
    Good,
    Weak,
    Off,
}

/// The three numbers [`contact_features`] computes from one segment of one
/// sensor, in µV.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ContactFeatures {
    /// Root mean square of the filtered segment.
    pub level_uv: f64,
    /// Square root of the power of the raw segment within 1 Hz of the mains
    /// frequency.
    pub mains_uv: f64,
    /// Absolute difference between the mean of the last half second of the
    /// raw segment and the mean of the first.
    pub drift_uv: f64,
}

/// The limits the features and the peak are compared with, in µV.
///
/// The default values are provisional. They are conventions, not
/// measurements: no worn recording longer than 40 seconds exists to set
/// them from, and they are to be revisited when longer recordings do.
///
/// More limits may be added in a later version, so outside this crate a
/// value is made with [`Thresholds::default`] and adjusted by assigning to
/// its fields.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[non_exhaustive]
pub struct Thresholds {
    /// A segment with any filtered sample beyond this, in any derivation,
    /// is not used.
    pub amplitude_limit_uv: f64,
    /// A level above this is weak.
    pub weak_level_uv: f64,
    /// A level above this is off.
    pub off_level_uv: f64,
    /// A level below this is off: a channel that carries no signal.
    pub flat_level_uv: f64,
    /// A mains level above this is weak.
    pub weak_mains_uv: f64,
    /// A mains level above this is off.
    pub off_mains_uv: f64,
    /// A drift above this is weak.
    pub weak_drift_uv: f64,
    /// A drift above this is off.
    pub off_drift_uv: f64,
}

impl Default for Thresholds {
    fn default() -> Thresholds {
        Thresholds {
            amplitude_limit_uv: 100.0,
            weak_level_uv: 60.0,
            off_level_uv: 150.0,
            flat_level_uv: 0.05,
            weak_mains_uv: 20.0,
            off_mains_uv: 100.0,
            weak_drift_uv: 150.0,
            off_drift_uv: 600.0,
        }
    }
}

/// The mean of `x`.
fn mean(x: &[f64]) -> f64 {
    x.iter().sum::<f64>() / x.len() as f64
}

/// The features of one segment of one sensor: `raw` as it came from the
/// headset and `filtered` the same samples after the filter chain.
///
/// The mains level is the square root of the sum of [`bin_power`] over the
/// five bins from 1 Hz below `mains` to 1 Hz above it, of `raw` minus its
/// mean.
///
/// # Panics
///
/// Panics unless `raw` holds [`SEGMENT_SAMPLES`] samples and `filtered`
/// holds [`SEGMENT_SAMPLES`] samples.
pub fn contact_features(
    raw: &[f64],
    filtered: &[f64],
    mains: Mains,
    fft: &SegmentFft,
) -> ContactFeatures {
    assert_eq!(
        raw.len(),
        SEGMENT_SAMPLES,
        "the raw segment is {SEGMENT_SAMPLES} samples"
    );
    assert_eq!(
        filtered.len(),
        SEGMENT_SAMPLES,
        "the filtered segment is {SEGMENT_SAMPLES} samples"
    );
    let level_uv = (filtered.iter().map(|v| v * v).sum::<f64>() / filtered.len() as f64).sqrt();

    let offset = mean(raw);
    let centred: Vec<f64> = raw.iter().map(|v| v - offset).collect();
    let coefficients = fft.coefficients(&centred);
    let mains_bin = (mains.hz() * BINS_PER_HZ).round() as usize;
    let mains_power: f64 = coefficients
        [mains_bin - MAINS_HALF_WIDTH_BINS..=mains_bin + MAINS_HALF_WIDTH_BINS]
        .iter()
        .map(|&c| bin_power(c))
        .sum();

    let first = mean(&raw[..DRIFT_SAMPLES]);
    let last = mean(&raw[SEGMENT_SAMPLES - DRIFT_SAMPLES..]);

    ContactFeatures {
        level_uv,
        mains_uv: mains_power.sqrt(),
        drift_uv: (last - first).abs(),
    }
}

/// The class of a set of features: off if any feature is not finite (NaN or
/// infinite), if the level is below `flat_level_uv` or if any feature is
/// above its off value; otherwise weak if any feature is above its weak
/// value; otherwise good. A feature equal to a value is neither above nor
/// below it.
pub fn classify(f: &ContactFeatures, t: &Thresholds) -> Contact {
    let finite = f.level_uv.is_finite() && f.mains_uv.is_finite() && f.drift_uv.is_finite();
    if !finite
        || f.level_uv < t.flat_level_uv
        || f.level_uv > t.off_level_uv
        || f.mains_uv > t.off_mains_uv
        || f.drift_uv > t.off_drift_uv
    {
        Contact::Off
    } else if f.level_uv > t.weak_level_uv
        || f.mains_uv > t.weak_mains_uv
        || f.drift_uv > t.weak_drift_uv
    {
        Contact::Weak
    } else {
        Contact::Good
    }
}

/// Whether a segment is used: no sensor's contact is off, and `peak_uv`, the
/// largest absolute filtered sample of the segment in any derivation, is not
/// above `amplitude_limit_uv`. A peak that is NaN is not used.
pub fn segment_usable(contact: &[Contact; 4], peak_uv: f64, t: &Thresholds) -> bool {
    !contact.contains(&Contact::Off) && peak_uv <= t.amplitude_limit_uv
}
