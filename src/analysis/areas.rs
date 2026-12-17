//! An estimate for each of five areas of a standard head, computed from the
//! four channels with fixed weights.
//!
//! # Where the weights come from
//!
//! The weights are in `src/analysis/data/areas-v1.json`, which is compiled
//! into the library ([`SHIPPED_JSON`]); nothing is read or fetched when the
//! library runs. A developer builds the file with
//! `scripts/model/build_weights.py`, which uses MNE-Python and a standard
//! head (fsaverage, three layers) with sensors at the standard sites C3, C4,
//! TP9 (for A1) and TP10 (for A2), and the eLORETA inverse. The file beside
//! it, `areas-v1.provenance.json`, records the package versions, the sensor
//! positions, the date, the checksum of the weights file and what the
//! script's checks measured.
//!
//! Each area has a row of four weights that sums to zero and has unit
//! length, and a lead field: the pattern, in µV per nAm, that a source
//! spread over the area gives at the four sensors of that head.
//!
//! # What the values are
//!
//! A value is the power of a weighted sum of the four channels. It is an
//! estimate through a standard head from four sensors. It is not a
//! measurement of the activity of an area of the brain, and the head is not
//! the wearer's. The weight rows have unit length, so a value is in µV² of a
//! unit-length combination of the sensors, not a source strength.
//!
//! Four sensors whose reference is not known give three independent
//! signals, and five values are computed from them, so the five are not
//! independent of each other: the largest correlation between two weight
//! rows is 0.72. A pattern planted in one area also gives a value in the
//! others; for the Left upper pattern the Middle area's value is 63 % of
//! Left upper's own.
//!
//! The build script plants simulated sources in the head model, with
//! simulated background and sensor noise, and counts how often the area
//! with the largest value is the one the source was in. These are counts
//! from a simulation, not from a headset:
//!
//! - Of 200 runs, 40 in each area, the area was named correctly in 85
//!   (43 %; 20 % would be chance), by area 20, 19, 13, 16 and 17 of 40 in
//!   the order of [`AREA_IDS`].
//! - Of the 66 runs answered Middle, the source was there in 17 (26 %).
//! - A source under sensor C3 was named Left upper, and one under C4 Right
//!   upper, in 20 runs of 20.
//!
//! The prototype this model was developed in also moved every sensor 15 mm
//! and then counted 39 % correct; the build script does not repeat that
//! run. That the channels labelled left and right are on those sides of a
//! worn headset has not been confirmed on a headset.
//!
//! # The reference
//!
//! The mean of the four channels is removed in every bin before the weights
//! are applied, so anything added equally to all four channels changes no
//! value.

use super::links::SegmentCoefficients;
use super::spectrum::{band_bins, bin_power, Complex, ALPHA, BETA, THETA};
use super::BandValues;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// The number of areas.
pub const AREA_COUNT: usize = 5;

/// The identifiers of the areas, in the order of every array of five in
/// this module.
pub const AREA_IDS: [&str; 5] = [
    "left_upper",
    "right_upper",
    "left_lower",
    "right_lower",
    "middle",
];

/// The weights file that is compiled into the library.
pub const SHIPPED_JSON: &str = include_str!("data/areas-v1.json");

/// The bins from 1.0 to 45.0 Hz, both included, which a band's share is
/// taken of.
pub const BROAD_BINS: std::ops::Range<usize> = 2..91;

/// The `format` of a weights file.
const FORMAT: &str = "open-eno-area-weights";
/// The `version` of a weights file this module reads.
const VERSION: u64 = 1;
/// The `channels` of a weights file: the order of a sample row.
const CHANNELS: [&str; 4] = ["A2", "A1", "C4", "C3"];
/// How far the sum of a weight row may be from 0 and its length from 1. The
/// file holds 6 decimals.
const ROW_TOLERANCE: f64 = 1e-5;

/// Why a weights file was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeightsError(pub String);

impl std::fmt::Display for WeightsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "area weights refused: {}", self.0)
    }
}

impl std::error::Error for WeightsError {}

/// A weights file as it is written. Every field has to be present.
#[derive(Deserialize)]
struct WeightsFile {
    format: String,
    version: u64,
    model: String,
    channels: Vec<String>,
    #[allow(dead_code)]
    leadfield_unit: String,
    areas: Vec<AreaEntry>,
}

/// One area of a weights file.
#[derive(Deserialize)]
#[allow(dead_code)]
struct AreaEntry {
    id: String,
    name: String,
    lobes: Vec<String>,
    sources: u64,
    weights: [f64; 4],
    leadfield: [f64; 4],
}

/// The weights and the lead field of the five areas, in the order of
/// [`AREA_IDS`], each over the channels A2, A1, C4, C3.
#[derive(Debug, Clone, PartialEq)]
pub struct AreaWeights {
    /// The name of the model the weights were built from.
    pub model: String,
    /// For each area, the weight of each channel.
    pub weights: [[f64; 4]; 5],
    /// For each area, its pattern at the four sensors, in µV per nAm.
    pub leadfield: [[f64; 4]; 5],
}

impl AreaWeights {
    /// The weights in the text of a weights file.
    ///
    /// # Errors
    ///
    /// Refuses, with a message that names what is wrong: text that is not
    /// JSON of the file's shape; a `format` or `version` other than
    /// `"open-eno-area-weights"` and 1; `channels` other than A2, A1, C4,
    /// C3 in that order; areas whose identifiers are not [`AREA_IDS`] in
    /// order; a number that is not finite; a weight row whose sum is more
    /// than 1e-5 from zero or whose length is more than 1e-5 from 1.
    pub fn from_json(text: &str) -> Result<AreaWeights, WeightsError> {
        let file: WeightsFile = serde_json::from_str(text)
            .map_err(|e| WeightsError(format!("not a weights file: {e}")))?;
        if file.format != FORMAT || file.version != VERSION {
            return Err(WeightsError(format!(
                "format {:?} version {} is not {FORMAT:?} version {VERSION}",
                file.format, file.version
            )));
        }
        if file.channels != CHANNELS {
            return Err(WeightsError(format!(
                "channels are {:?}, not {CHANNELS:?}",
                file.channels
            )));
        }
        let ids: Vec<&str> = file.areas.iter().map(|area| area.id.as_str()).collect();
        if ids != AREA_IDS {
            return Err(WeightsError(format!("areas are {ids:?}, not {AREA_IDS:?}")));
        }
        let mut weights = [[0.0; 4]; 5];
        let mut leadfield = [[0.0; 4]; 5];
        for (a, area) in file.areas.iter().enumerate() {
            let finite = area.weights.iter().chain(&area.leadfield);
            if !finite.into_iter().all(|v| v.is_finite()) {
                return Err(WeightsError(format!(
                    "area {} holds a number that is not finite",
                    area.id
                )));
            }
            let sum: f64 = area.weights.iter().sum();
            let length = area.weights.iter().map(|v| v * v).sum::<f64>().sqrt();
            if sum.abs() > ROW_TOLERANCE {
                return Err(WeightsError(format!(
                    "the weights of area {} sum to {sum}, not 0",
                    area.id
                )));
            }
            if (length - 1.0).abs() > ROW_TOLERANCE {
                return Err(WeightsError(format!(
                    "the weights of area {} have length {length}, not 1",
                    area.id
                )));
            }
            weights[a] = area.weights;
            leadfield[a] = area.leadfield;
        }
        Ok(AreaWeights {
            model: file.model,
            weights,
            leadfield,
        })
    }

    /// The weights of [`SHIPPED_JSON`], parsed once.
    ///
    /// # Panics
    ///
    /// Panics if the compiled-in file is refused by
    /// [`AreaWeights::from_json`]. The tests load it, so a library whose
    /// tests pass does not panic here.
    pub fn shipped() -> &'static AreaWeights {
        static SHIPPED: OnceLock<AreaWeights> = OnceLock::new();
        SHIPPED.get_or_init(|| {
            AreaWeights::from_json(SHIPPED_JSON)
                .unwrap_or_else(|e| panic!("the weights file compiled into the library: {e}"))
        })
    }
}

/// The values of the five areas for one segment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AreaSegment {
    /// For each band, the value of each area, in µV².
    pub band: BandValues<[f64; 5]>,
    /// The value of each area over [`BROAD_BINS`], in µV².
    pub broad: [f64; 5],
}

/// The values of the five areas for one segment, from the coefficients of
/// its four channels.
///
/// In each bin `f` the mean of the four channels is removed,
/// `m(f) = (X_0(f) + X_1(f) + X_2(f) + X_3(f)) / 4`, and area `a` gets
/// `y_a(f) = Σ_c weights[a][c] × (X_c(f) − m(f))`. The value of a band is
/// the sum of [`bin_power`] of `y_a(f)` over the band's bins, and `broad`
/// is the same sum over [`BROAD_BINS`].
///
/// A coefficient that is not finite makes every value its bin enters not
/// finite.
///
/// # Panics
///
/// Panics if a channel has fewer than 91 coefficients.
pub fn area_segment(weights: &AreaWeights, coefficients: &SegmentCoefficients) -> AreaSegment {
    let over = |bins: std::ops::Range<usize>| -> [f64; 5] {
        let mut sum = [0.0; 5];
        for f in bins {
            let x: [Complex<f64>; 4] = std::array::from_fn(|c| coefficients[c][f]);
            let mean = (x[0] + x[1] + x[2] + x[3]) / 4.0;
            for (a, row) in weights.weights.iter().enumerate() {
                let y: Complex<f64> = row.iter().zip(&x).map(|(w, x)| (x - mean) * *w).sum();
                sum[a] += bin_power(y);
            }
        }
        sum
    };
    AreaSegment {
        band: BandValues {
            theta: over(band_bins(THETA)),
            alpha: over(band_bins(ALPHA)),
            beta: over(band_bins(BETA)),
        },
        broad: over(BROAD_BINS),
    }
}

/// The values of the five areas over a run of segments.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct AreaActivity {
    /// For each band, the mean over the segments of each area's value, in
    /// µV².
    pub power: BandValues<[f64; 5]>,
    /// For each band, that mean as a part of the mean of the area's value
    /// from 1 to 45 Hz: between 0 and 1.
    pub share: BandValues<[f64; 5]>,
}

/// The mean values of the five areas over `segments`, or `None` when there
/// are none.
///
/// `power` is the mean over the segments of [`AreaSegment::band`]. `share`
/// is that mean divided by the mean of [`AreaSegment::broad`], and 0 where
/// the mean of `broad` is not above 0, as it is for an area that has no
/// signal at all.
pub fn area_activity(segments: &[AreaSegment]) -> Option<AreaActivity> {
    if segments.is_empty() {
        return None;
    }
    let count = segments.len() as f64;
    let mean = |value: &dyn Fn(&AreaSegment) -> [f64; 5]| -> [f64; 5] {
        let mut sum = [0.0; 5];
        for segment in segments {
            for (total, v) in sum.iter_mut().zip(value(segment)) {
                *total += v;
            }
        }
        sum.map(|total| total / count)
    };
    let broad = mean(&|s| s.broad);
    let share = |power: [f64; 5]| -> [f64; 5] {
        std::array::from_fn(|a| {
            if broad[a] > 0.0 {
                power[a] / broad[a]
            } else {
                0.0
            }
        })
    };
    let power = BandValues {
        theta: mean(&|s| s.band.theta),
        alpha: mean(&|s| s.band.alpha),
        beta: mean(&|s| s.band.beta),
    };
    Some(AreaActivity {
        share: BandValues {
            theta: share(power.theta),
            alpha: share(power.alpha),
            beta: share(power.beta),
        },
        power,
    })
}
