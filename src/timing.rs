//! Host timestamps for samples.
//!
//! The headset sends no timestamps and bytes arrive in bursts, so many
//! samples share one arrival time. Sample `n` is digitized at `n / 250` s on
//! the headset's clock and seen by the host at `n / 250 + offset + delay`,
//! where `delay` is never negative. So `arrival - n / 250` is never below
//! `offset`, and the smallest value seen estimates it. A sample's time is
//! `n / 250 + offset`: evenly spaced, with the jitter of the link removed.
//!
//! The offset drifts (the two clocks differ by up to a few hundred parts per
//! million). Downward moves are taken at once. Upward moves are taken once
//! per [`WINDOW_SECONDS`] of host time from the smallest value in that
//! window, limited to [`MAX_DRIFT`]. If [`RESYNC_WINDOWS`] windows in a row
//! all sit more than [`RESYNC_SECONDS`] above the offset, the stream has
//! jumped and the offset moves there in one step.
//!
//! Times are host Unix times at which a sample reached this program over the
//! fastest path seen, not the moment it was digitized.

use crate::packet::SAMPLE_RATE;

/// How often the offset may move upward, in seconds of host time.
pub const WINDOW_SECONDS: f64 = 2.0;
/// Largest clock-rate difference followed upward, as a fraction (500 ppm).
pub const MAX_DRIFT: f64 = 500e-6;
/// Windows this far above the offset, in seconds, point to a jump.
pub const RESYNC_SECONDS: f64 = 0.25;
/// Consecutive windows that must agree before a jump is taken.
pub const RESYNC_WINDOWS: u32 = 5;
/// Samples between the anchor and now before `rate()` leaves the nominal.
const MIN_RATE_SPAN: u64 = 2500;

/// Running clock model for one stream.
#[derive(Debug, Clone, Default)]
pub struct ClockModel {
    /// Current estimate of `arrival - index / 250` at zero delay.
    offset: Option<f64>,
    /// Smallest `arrival - index / 250` in the current window.
    window_min: Option<f64>,
    window_start: f64,
    /// Arrival time of the read being observed.
    read_arrival: f64,
    late_windows: u32,
    /// Offset and sample index when the first window closed (for `rate`).
    anchor: Option<(u64, f64)>,
    last_index: u64,
}

impl ClockModel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Take in one sample's arrival. Call for every sample, in order, before
    /// asking for times of the read it came in.
    pub fn observe(&mut self, sample_index: u64, host_time: f64) {
        if !host_time.is_finite() {
            return;
        }
        let seen = host_time - sample_index as f64 / SAMPLE_RATE;
        self.last_index = sample_index;
        let Some(offset) = self.offset else {
            self.offset = Some(seen);
            self.window_start = host_time;
            self.read_arrival = host_time;
            return;
        };
        // A window closes only when a new read begins: within one read the
        // oldest samples always look late.
        if host_time != self.read_arrival {
            let window = host_time - self.window_start;
            if !(0.0..WINDOW_SECONDS * 10.0).contains(&window) {
                // The host clock was set, or nothing was read for a long
                // time: this window measures nothing. Start again.
                self.window_min = None;
                self.window_start = host_time;
            } else if window >= WINDOW_SECONDS {
                self.close_window(offset, window, sample_index);
                self.window_start = host_time;
            }
            self.read_arrival = host_time;
        }
        if self.offset.is_some_and(|o| seen < o) {
            self.offset = Some(seen);
        }
        self.window_min = Some(self.window_min.map_or(seen, |m| m.min(seen)));
    }

    fn close_window(&mut self, offset: f64, window: f64, index: u64) {
        let Some(smallest) = self.window_min.take() else {
            return;
        };
        let excess = smallest - offset;
        if excess > RESYNC_SECONDS {
            self.late_windows += 1;
            if self.late_windows >= RESYNC_WINDOWS {
                self.offset = Some(smallest);
                self.late_windows = 0;
            }
            return;
        }
        self.late_windows = 0;
        if excess > 0.0 {
            self.offset = Some(offset + excess.min(MAX_DRIFT * window));
        }
        if self.anchor.is_none() {
            self.anchor = self.offset.map(|o| (index, o));
        }
    }

    /// Host time, in seconds, of sample `sample_index`. Before anything has
    /// been observed the result is `sample_index / 250`.
    pub fn time_of(&self, sample_index: u64) -> f64 {
        sample_index as f64 / SAMPLE_RATE + self.offset.unwrap_or(0.0)
    }

    /// Estimated samples per second of host time. The nominal 250 Hz until
    /// at least 2,500 samples have passed since the first window closed.
    pub fn rate(&self) -> f64 {
        let (Some((index, anchor)), Some(offset)) = (self.anchor, self.offset) else {
            return SAMPLE_RATE;
        };
        let span = self.last_index.saturating_sub(index);
        if span < MIN_RATE_SPAN {
            return SAMPLE_RATE;
        }
        // Host seconds per sample: one nominal period plus the offset drift.
        let period = 1.0 / SAMPLE_RATE + (offset - anchor) / span as f64;
        1.0 / period
    }
}
