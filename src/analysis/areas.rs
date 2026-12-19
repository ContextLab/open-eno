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
use crate::packet::CHANNELS;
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
/// The `model` of the weights file this module reads: the name the build
/// script gives the head, the inverse and the five areas it used.
pub const MODEL: &str = "fsaverage-eloreta-5areas-1";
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
///
/// More fields may be added in a later version, so outside this crate a
/// value comes from [`AreaWeights::shipped`] or [`AreaWeights::from_json`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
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
    /// `"open-eno-area-weights"` and 1; a `model` other than [`MODEL`];
    /// `channels` other than [`crate::packet::CHANNELS`] (A2, A1, C4, C3)
    /// in that order; areas whose identifiers are not [`AREA_IDS`] in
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
        if file.model != MODEL {
            return Err(WeightsError(format!(
                "model is {:?}, not {MODEL:?}",
                file.model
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

/// The values of the five areas over a run of segments, with each band's
/// share worked out.
///
/// The analyzer does not use this: the per-second lines hold
/// [`AreaValues`], which is smaller and rounded. This is a per-recording
/// calculation over any run of segments at full precision, kept for the
/// tests' cross-check of the lines against it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[non_exhaustive]
pub struct AreaActivity {
    /// For each band, the mean over the segments of each area's value, in
    /// µV².
    pub power: BandValues<[f64; 5]>,
    /// For each band, that mean as a part of the mean of the area's value
    /// from 1 to 45 Hz: between 0 and 1 ([`AreaValues::share`]).
    pub share: BandValues<[f64; 5]>,
}

/// The mean values of the five areas over `segments`, or `None` when there
/// are none.
///
/// These are the values of [`area_values`], not rounded: `power` is the
/// mean over the segments of [`AreaSegment::band`], and `share` is
/// [`AreaValues::share`] of those means, which is 0 for an area that has no
/// signal at all.
pub fn area_activity(segments: &[AreaSegment]) -> Option<AreaActivity> {
    let values = area_values(segments)?;
    Some(AreaActivity {
        power: BandValues {
            theta: values.power(AreaBand::Theta),
            alpha: values.power(AreaBand::Alpha),
            beta: values.power(AreaBand::Beta),
        },
        share: BandValues {
            theta: values.share(AreaBand::Theta),
            alpha: values.share(AreaBand::Alpha),
            beta: values.share(AreaBand::Beta),
        },
    })
}

/// What each of the four numbers of an area's row in a line is, in order:
/// the power from 4 to 8 Hz, from 8 to 13 Hz, from 13 to 30 Hz, and from 1
/// to 45 Hz ([`BROAD_BINS`]).
pub const ROW_VALUES: [&str; 4] = ["theta", "alpha", "beta", "total"];

/// Significant figures of an area value in a line ([`AreaValues::rounded`]).
pub const WRITTEN_FIGURES: usize = 4;

/// The largest value [`AreaValues::rounded`] gives: the largest `f64` that
/// has [`WRITTEN_FIGURES`] significant figures.
pub const LARGEST_ROUNDED: f64 = 1.797e308;

/// One of the three bands an area has a value for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AreaBand {
    Theta,
    Alpha,
    Beta,
}

impl AreaBand {
    /// The band's name, as in [`ROW_VALUES`].
    pub fn name(self) -> &'static str {
        ROW_VALUES[self as usize]
    }

    /// The band of that name; `None` for any other text, `"total"` included.
    pub fn named(name: &str) -> Option<AreaBand> {
        [AreaBand::Theta, AreaBand::Alpha, AreaBand::Beta]
            .into_iter()
            .find(|band| band.name() == name)
    }
}

/// The values of the five areas: one row for each area in the order of
/// [`AREA_IDS`], and in each row the four numbers of [`ROW_VALUES`], in
/// µV²: the mean over the segments of the area's power in theta, alpha and
/// beta, and of its power from 1 to 45 Hz. A band's share is worked out
/// from them ([`AreaValues::share`]).
///
/// It is written as five bare arrays of four numbers, with no names, each
/// number as it is held, and reads back the same.
///
/// The values in a second's line are rounded once, when the line is made
/// ([`AreaValues::rounded`]), to [`WRITTEN_FIGURES`] significant figures:
/// they are estimates from four sensors through a standard head, more
/// figures would say nothing, and a line is kept small. What the line holds
/// is then exactly what is written. [`area_values`] gives them not rounded.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AreaValues(pub [[f64; 4]; 5]);

/// A finite `v` rounded to [`WRITTEN_FIGURES`] significant figures, and no
/// further from zero than [`LARGEST_ROUNDED`].
fn rounded(v: f64) -> f64 {
    let figures = WRITTEN_FIGURES - 1;
    let r: f64 = format!("{v:.figures$e}").parse().unwrap_or(v);
    r.clamp(-LARGEST_ROUNDED, LARGEST_ROUNDED)
}

impl AreaValues {
    /// The four numbers of area `area` (its position in [`AREA_IDS`]).
    ///
    /// # Panics
    ///
    /// Panics if `area` is 5 or more.
    pub fn row(&self, area: usize) -> [f64; 4] {
        self.0[area]
    }

    /// The four numbers of the area with identifier `id`, or `None` when
    /// `id` is not one of [`AREA_IDS`].
    pub fn area(&self, id: &str) -> Option<[f64; 4]> {
        AREA_IDS.iter().position(|&a| a == id).map(|a| self.0[a])
    }

    /// The power of each area in `band`, in µV².
    pub fn power(&self, band: AreaBand) -> [f64; 5] {
        self.0.map(|row| row[band as usize])
    }

    /// The power of each area from 1 to 45 Hz, in µV².
    pub fn total(&self) -> [f64; 5] {
        self.0.map(|row| row[3])
    }

    /// For each area, its power in `band` as a part of its power from 1 to
    /// 45 Hz: between 0 and 1, and 0 for an area with no power at all.
    ///
    /// The three bands lie within 1 to 45 Hz, so their sum is at most the
    /// total; but each of the four numbers of a line is rounded on its own,
    /// and then the three can add up to as much as 0.1 % more than the
    /// total. The share is therefore the band's power divided by the larger
    /// of the total and the sum of the three bands, so that no share is
    /// above 1 and the three shares of an area never add up to more than 1
    /// (but for the last bit of the division).
    pub fn share(&self, band: AreaBand) -> [f64; 5] {
        self.0.map(|row| {
            let whole = row[3].max(row[0] + row[1] + row[2]);
            if whole > 0.0 {
                row[band as usize] / whole
            } else {
                0.0
            }
        })
    }

    /// The values as a line holds them: each rounded to
    /// [`WRITTEN_FIGURES`] significant figures, a half going away from
    /// zero or to the nearer `f64`. `None` when any of the twenty is not
    /// finite (NaN or infinite): a row with such a number in it would be
    /// written with a `null` and could not be read back, so the second has
    /// no area values at all.
    ///
    /// A value so large that it would round up past the largest `f64`
    /// becomes [`LARGEST_ROUNDED`] and not infinity. Zero stays zero and
    /// keeps its sign, and a value below the smallest normal `f64` is
    /// rounded to the nearest value there is.
    pub fn rounded(&self) -> Option<AreaValues> {
        let finite = self.0.iter().flatten().all(|v| v.is_finite());
        finite.then(|| AreaValues(self.0.map(|row| row.map(rounded))))
    }
}

/// The mean values of the five areas over `segments`, not rounded, or
/// `None` when there are none: for each area the mean over the segments of
/// its value in each band ([`AreaSegment::band`]) and from 1 to 45 Hz
/// ([`AreaSegment::broad`]).
pub fn area_values(segments: &[AreaSegment]) -> Option<AreaValues> {
    if segments.is_empty() {
        return None;
    }
    let count = segments.len() as f64;
    let mut sum = [[0.0; 4]; 5];
    for segment in segments {
        let parts = [
            segment.band.theta,
            segment.band.alpha,
            segment.band.beta,
            segment.broad,
        ];
        for (a, row) in sum.iter_mut().enumerate() {
            for (total, part) in row.iter_mut().zip(&parts) {
                *total += part[a];
            }
        }
    }
    Some(AreaValues(sum.map(|row| row.map(|total| total / count))))
}
