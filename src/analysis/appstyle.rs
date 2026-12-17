//! The app-style values: ratios of band powers over the last 10 seconds, and
//! scores that count the seconds at which a ratio was at or above a level.
//! They are numbers computed from the four signals, not a measurement of a
//! mental state.
//!
//! A window of [`WINDOW_SAMPLES`] rows (10 s at 250 Hz) gives three
//! derivations: A1, C4 and C3, each minus A2. Each derivation goes through a
//! band-pass filter forwards and backwards ([`band_pass`],
//! [`forward_backward`]), loses [`TRIM_SAMPLES`] at both ends and is scaled
//! to a standard deviation of 1. Its spectrum is the mean over seven
//! segments of [`FFT_SAMPLES`] samples, each [`FFT_STEP_SAMPLES`] after the
//! one before, with a Hamming window. The power in theta, alpha, beta and
//! gamma is divided by the sum of the four ([`Shares`]), and the shares of
//! the three derivations are averaged. The calm ratio is the alpha share
//! over the beta share, the focus ratio the beta share over the theta share
//! ([`AppValues`]).
//!
//! There is no baseline and nothing is smoothed beyond the 10 s window.
//! Nothing is rejected for what the signal holds: all seven segments of
//! every window are used. The only samples of a window that are not used
//! are the [`TRIM_SAMPLES`] at each end of the filtered signal. [`score`]
//! turns the ratios of a session into a number from 0 to 100.
//!
//! Four details are this project's choices, made where the description of
//! the method it follows was not exact: which band a bin on a band edge
//! belongs to ([`band_bins`]), the upper edge of gamma at 45 Hz
//! ([`GAMMA_UPPER_HZ`]), a standard deviation that divides by `n − 1`, and
//! that all seven segments are kept.

use super::spectrum::{Complex, ALPHA, BETA, THETA};
use super::{A1, A2, C3, C4};
use rustfft::{Fft, FftPlanner};
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};
use std::ops::Range;
use std::sync::Arc;

/// Rows in one window: 10 seconds at 250 Hz.
pub const WINDOW_SAMPLES: usize = 2500;
/// Samples dropped from each end of a filtered window: half a second.
pub const TRIM_SAMPLES: usize = 125;
/// Samples in one segment of the spectrum: 3 seconds.
pub const FFT_SAMPLES: usize = 750;
/// Samples between the starts of consecutive segments: 1 second.
pub const FFT_STEP_SAMPLES: usize = 250;
/// Second-order sections of the band-pass filter.
pub const SECTIONS: usize = 12;
/// The edges of the band-pass filter, in Hz.
pub const PASS_BAND_HZ: (f64, f64) = (0.5, 45.0);
/// The upper edge of the gamma band, in Hz. This project's choice: the
/// description of the method did not settle it.
pub const GAMMA_UPPER_HZ: f64 = 45.0;
/// The calm ratio counts towards its score at or above this level.
pub const CALM_LEVEL: f64 = 1.3;
/// The focus ratio counts towards its score at or above this level.
pub const FOCUS_LEVEL: f64 = 0.4;

/// Sample rate of the headset, in Hz.
const SAMPLE_RATE_HZ: f64 = 250.0;
/// Bins kept from the transform of one segment: 0 Hz to 125 Hz.
const BINS: usize = FFT_SAMPLES / 2 + 1;
/// Segments in one trimmed window.
const SEGMENTS: usize = (WINDOW_SAMPLES - 2 * TRIM_SAMPLES - FFT_SAMPLES) / FFT_STEP_SAMPLES + 1;
/// Theta, alpha, beta and gamma, in Hz. Gamma runs from the upper edge of
/// beta to [`GAMMA_UPPER_HZ`]. [`band_bins`] says which bins each holds.
const BANDS_HZ: [(f64, f64); 4] = [THETA, ALPHA, BETA, (BETA.1, GAMMA_UPPER_HZ)];

/// One second-order section of the band-pass filter:
/// `y[n] = gain (x[n] − x[n−2]) − a1 y[n−1] − a2 y[n−2]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Section {
    pub gain: f64,
    pub a1: f64,
    pub a2: f64,
}

/// The Butterworth band-pass filter of order 12 with edges [`PASS_BAND_HZ`]
/// at 250 Hz, as 12 second-order sections: the design by the bilinear
/// transform with pre-warped edges.
///
/// With `w1` and `w2` the pre-warped edges, each of the six poles `p` of the
/// low-pass prototype that lie above the real axis gives the two band-pass
/// poles `h ± sqrt(h² − w1 w2)`, `h = (w2 − w1) p / 2`, and each of those a
/// section whose poles are `z = (2 fs + s) / (2 fs − s)` and its conjugate.
/// The sections are in ascending order of the angle of `z`. All have the
/// same gain, chosen so that the twelve together have a gain of 1 at the
/// frequency where the design has: the geometric mean of the edges on the
/// pre-warped axis, 5.018 Hz.
pub fn band_pass() -> [Section; SECTIONS] {
    let fs2 = 2.0 * SAMPLE_RATE_HZ;
    let t1 = (PI * PASS_BAND_HZ.0 / SAMPLE_RATE_HZ).tan();
    let t2 = (PI * PASS_BAND_HZ.1 / SAMPLE_RATE_HZ).tan();
    let (w1, w2) = (fs2 * t1, fs2 * t2);
    let (bw, w0sq) = (w2 - w1, w1 * w2);

    let order = SECTIONS as f64;
    let mut poles: Vec<Complex<f64>> = Vec::with_capacity(SECTIONS);
    for k in 0..SECTIONS / 2 {
        let angle = PI * (2.0 * k as f64 + order + 1.0) / (2.0 * order);
        let h = Complex::new(0.0, angle).exp() * (bw / 2.0);
        let r = (h * h - w0sq).sqrt();
        for s in [h + r, h - r] {
            poles.push((fs2 + s) / (fs2 - s));
        }
    }
    poles.sort_by(|a, b| a.arg().abs().total_cmp(&b.arg().abs()));

    let w = 2.0 * (t1 * t2).sqrt().atan();
    let e1 = Complex::new(0.0, -w).exp();
    let e2 = Complex::new(0.0, -2.0 * w).exp();
    let magnitude: f64 = poles
        .iter()
        .map(|z| ((1.0 - e2) / (1.0 - 2.0 * z.re * e1 + z.norm_sqr() * e2)).norm())
        .product();
    let gain = (1.0 / magnitude).powf(1.0 / order);

    std::array::from_fn(|i| Section {
        gain,
        a1: -2.0 * poles[i].re,
        a2: poles[i].norm_sqr(),
    })
}

/// The sections one after the other over `x`, every state starting at zero.
fn forward(sections: &[Section; SECTIONS], x: &[f64]) -> Vec<f64> {
    let mut signal = x.to_vec();
    for section in sections {
        let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
        for value in &mut signal {
            let x0 = *value;
            let y0 = section.gain * (x0 - x2) - section.a1 * y1 - section.a2 * y2;
            (x2, x1) = (x1, x0);
            (y2, y1) = (y1, y0);
            *value = y0;
        }
    }
    signal
}

/// `x` through the filter forwards and then backwards: the sections over
/// `x` from zero state, the result reversed, the sections again from zero
/// state, and reversed again. The result has the length of `x`; nothing is
/// added at the ends.
pub fn forward_backward(sections: &[Section; SECTIONS], x: &[f64]) -> Vec<f64> {
    let mut y = forward(sections, x);
    y.reverse();
    let mut y = forward(sections, &y);
    y.reverse();
    y
}

/// The bins of a band given in Hz, among the bins 0 to 375 of a segment's
/// transform: from the first bin at or above `lo_hz` up to, not including,
/// the first bin at or above `hi_hz`.
///
/// The frequency of a bin is reached by adding `250 / 750` to zero once per
/// bin in `f64`, not by multiplying, so it is not exactly a third of the
/// bin's number. The sum for bin 24 comes out just below 8 and the sum for
/// bin 90 just below 30: the 8 Hz bin counts as theta and the 30 Hz bin as
/// beta. Which band the edge bins belong to is this project's choice: the
/// description of the method did not settle it.
pub fn band_bins(lo_hz: f64, hi_hz: f64) -> Range<usize> {
    let step = SAMPLE_RATE_HZ / FFT_SAMPLES as f64;
    let (mut lo, mut hi) = (None, None);
    let mut hz = 0.0;
    for k in 0..BINS {
        if lo.is_none() && hz >= lo_hz {
            lo = Some(k);
        }
        if hi.is_none() && hz >= hi_hz {
            hi = Some(k);
        }
        hz += step;
    }
    let hi = hi.unwrap_or(BINS);
    lo.unwrap_or(BINS).min(hi)..hi
}

/// The share of each band in the power of the four bands together, for one
/// derivation. The four add up to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shares {
    pub theta: f64,
    pub alpha: f64,
    pub beta: f64,
    pub gamma: f64,
}

/// The app-style values of one window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppValues {
    /// The theta share: the mean over the three derivations.
    pub theta: f64,
    /// The alpha share likewise.
    pub alpha: f64,
    /// The beta share likewise.
    pub beta: f64,
    /// The gamma share likewise.
    pub gamma: f64,
    /// The calm ratio, `alpha / beta`, or `None` when it is not finite.
    pub calm: Option<f64>,
    /// The focus ratio, `beta / theta`, or `None` when it is not finite.
    pub focus: Option<f64>,
}

/// Computes the app-style values of a window: the filter and the transform,
/// set up once and used for every window.
pub struct AppStyle {
    sections: [Section; SECTIONS],
    fft: Arc<dyn Fft<f64>>,
    /// The symmetric Hamming window of [`FFT_SAMPLES`] samples:
    /// `0.54 − 0.46 cos(2π i / 749)`.
    window: Vec<f64>,
    /// The bins of theta, alpha, beta and gamma.
    bands: [Range<usize>; 4],
}

impl AppStyle {
    /// Designs the filter and plans the transform of [`FFT_SAMPLES`] samples.
    pub fn new() -> AppStyle {
        let last = (FFT_SAMPLES - 1) as f64;
        AppStyle {
            sections: band_pass(),
            fft: FftPlanner::<f64>::new().plan_fft_forward(FFT_SAMPLES),
            window: (0..FFT_SAMPLES)
                .map(|i| 0.54 - 0.46 * (TAU * i as f64 / last).cos())
                .collect(),
            bands: BANDS_HZ.map(|(lo, hi)| band_bins(lo, hi)),
        }
    }

    /// The band shares of one derivation of [`WINDOW_SAMPLES`] samples.
    ///
    /// `None` when there are not exactly that many samples, when the
    /// filtered signal has no spread (a constant derivation) or a spread
    /// that is not finite, and when the four bands together have no power.
    ///
    /// The standard deviation divides by `n − 1` and every segment is used;
    /// both are this project's choices, which the description of the method
    /// did not settle. The first cannot change a share.
    pub fn shares(&self, derivation: &[f64]) -> Option<Shares> {
        if derivation.len() != WINDOW_SAMPLES {
            return None;
        }
        let filtered = forward_backward(&self.sections, derivation);
        let kept = &filtered[TRIM_SAMPLES..WINDOW_SAMPLES - TRIM_SAMPLES];
        let n = kept.len() as f64;
        let mean = kept.iter().sum::<f64>() / n;
        let sd = (kept.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / (n - 1.0)).sqrt();
        if !(sd.is_finite() && sd > 0.0) {
            return None;
        }
        let scaled: Vec<f64> = kept.iter().map(|v| (v - mean) / sd).collect();

        // The power of each bin as the square of the amplitude
        // `2 |c| / 750`, averaged over the segments.
        let mut power = [0.0; BINS];
        let mut buffer = vec![Complex::new(0.0, 0.0); FFT_SAMPLES];
        for segment in 0..SEGMENTS {
            let start = segment * FFT_STEP_SAMPLES;
            let part = &scaled[start..start + FFT_SAMPLES];
            let part_mean = part.iter().sum::<f64>() / FFT_SAMPLES as f64;
            for ((slot, value), w) in buffer.iter_mut().zip(part).zip(&self.window) {
                *slot = Complex::new((value - part_mean) * w, 0.0);
            }
            self.fft.process(&mut buffer);
            for (p, c) in power.iter_mut().zip(&buffer) {
                let amplitude = 2.0 * c.norm() / FFT_SAMPLES as f64;
                *p += amplitude * amplitude;
            }
        }
        let band = |b: usize| -> f64 {
            power[self.bands[b].clone()].iter().sum::<f64>() / SEGMENTS as f64
        };
        let (theta, alpha, beta, gamma) = (band(0), band(1), band(2), band(3));
        let total = theta + alpha + beta + gamma;
        if !(total.is_finite() && total > 0.0) {
            return None;
        }
        Some(Shares {
            theta: theta / total,
            alpha: alpha / total,
            beta: beta / total,
            gamma: gamma / total,
        })
    }

    /// The app-style values of one window of rows in the order A2, A1, C4,
    /// C3: the mean of the [`Shares`] of A1 − A2, C4 − A2 and C3 − A2, and
    /// the two ratios.
    ///
    /// `None` unless there are exactly [`WINDOW_SAMPLES`] rows and every
    /// value is finite, and when any of the three derivations has no shares.
    pub fn second(&self, window: &[[f64; 4]]) -> Option<AppValues> {
        if window.len() != WINDOW_SAMPLES || !window.iter().flatten().all(|v| v.is_finite()) {
            return None;
        }
        let mut sum = [0.0; 4];
        for channel in [A1, C4, C3] {
            let derivation: Vec<f64> = window.iter().map(|row| row[channel] - row[A2]).collect();
            let shares = self.shares(&derivation)?;
            sum[0] += shares.theta;
            sum[1] += shares.alpha;
            sum[2] += shares.beta;
            sum[3] += shares.gamma;
        }
        let [theta, alpha, beta, gamma] = sum.map(|v| v / 3.0);
        let finite = |v: f64| v.is_finite().then_some(v);
        Some(AppValues {
            theta,
            alpha,
            beta,
            gamma,
            calm: finite(alpha / beta),
            focus: finite(beta / theta),
        })
    }
}

impl Default for AppStyle {
    fn default() -> AppStyle {
        AppStyle::new()
    }
}

/// The score of a series of ratios: of the values that are there and
/// finite, the percentage at or above `level`, rounded to a whole number
/// with halves going up. `None` when there is no such value.
pub fn score(values: &[Option<f64>], level: f64) -> Option<u8> {
    let (mut count, mut at_or_above) = (0u64, 0u64);
    for value in values.iter().flatten().filter(|v| v.is_finite()) {
        count += 1;
        if *value >= level {
            at_or_above += 1;
        }
    }
    if count == 0 {
        return None;
    }
    // Whole-number arithmetic: floor(100 a / c + 1/2) = (200 a + c) / (2 c).
    Some(((200 * at_or_above + count) / (2 * count)) as u8)
}

/// Where a score lies among the three parts of the scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Zone {
    /// A score of 70 or more.
    Above,
    /// A score from 40 to 69.
    In,
    /// A score below 40.
    Below,
}

/// The zone of a score: [`Zone::Above`] from 70, [`Zone::In`] from 40,
/// otherwise [`Zone::Below`].
pub fn zone(score: u8) -> Zone {
    match score {
        70.. => Zone::Above,
        40..=69 => Zone::In,
        _ => Zone::Below,
    }
}
