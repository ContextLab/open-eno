//! Signal analysis of the four channels (feature `analysis`).
//!
//! A sample row holds the four channels in the order of
//! [`crate::packet::CHANNELS`]: A2, A1, C4, C3. [`central`] and
//! [`average_reference`] are differences between channels, so anything added
//! equally to all four cancels in them. The links ([`links`]) are computed on
//! the four channels as they are given, so there it does not cancel.
//! The app-style values ([`appstyle`]) are computed on the channels as they
//! are given, each minus A2, with a filter of their own.
//! [`pipeline::Analyzer`] puts the parts together and gives one line of
//! results for each second of a stream.

pub mod appstyle;
pub mod areas;
pub mod filter;
pub mod index;
pub mod links;
pub mod pipeline;
pub mod quality;
pub mod spectrum;
pub mod state;

use serde::{Deserialize, Serialize};

/// Position of ear channel A2 in a sample row.
pub const A2: usize = 0;
/// Position of ear channel A1 in a sample row.
pub const A1: usize = 1;
/// Position of central channel C4 in a sample row.
pub const C4: usize = 2;
/// Position of central channel C3 in a sample row.
pub const C3: usize = 3;

/// Samples in one analysis segment: 2 seconds at 250 Hz.
pub const SEGMENT_SAMPLES: usize = 500;
/// Samples between the starts of consecutive segments: 1 second at 250 Hz.
pub const STEP_SAMPLES: usize = 250;

/// One value for each of the three frequency bands.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BandValues<T> {
    pub theta: T,
    pub alpha: T,
    pub beta: T,
}

/// Power in each band, in µV².
pub type Bands = BandValues<f64>;

/// The two central channels against the mean of the two ear channels:
/// `[C4 − (A1 + A2)/2, C3 − (A1 + A2)/2]`.
pub fn central(row: &[f64; 4]) -> [f64; 2] {
    let ears = (row[A1] + row[A2]) / 2.0;
    [row[C4] - ears, row[C3] - ears]
}

/// Each channel minus the mean of the four, in the order of the row.
pub fn average_reference(row: &[f64; 4]) -> [f64; 4] {
    let mean = row.iter().sum::<f64>() / 4.0;
    row.map(|v| v - mean)
}
