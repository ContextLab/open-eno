//! How a gap in the stream is classed.
//!
//! The headset numbers its packets with a 16 bit counter, so the most samples a gap can be
//! known to have lost is 65 535. A gap up to that length is given to the analysis as lost
//! samples and everything the analysis holds is kept. A longer gap, or one of unknown length,
//! is a long gap: the analysis starts again after it, with a new baseline.

use open_eno::analysis::pipeline::MAX_LOST_SAMPLES;

/// Samples a second.
const RATE: f64 = 250.0;

/// Seconds after which the packet counter repeats: 65 536 samples at 250 a second.
pub const COUNTER_SPAN_S: f64 = 262.144;

/// What a gap is to the analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GapKind {
    /// The analysis goes on, with `lost` samples lost.
    Kept { lost: u64 },
    /// The analysis starts again `samples` positions after the end of what came before
    /// (0 when the length is not known).
    Long { samples: u64 },
}

/// A length in seconds as a whole number of samples.
fn samples_of(seconds: f64) -> u64 {
    (seconds * RATE).round() as u64
}

/// The gap between two links, `gap_s` seconds long on the source's clock (`None` when it is
/// not known): kept when it is at most [`MAX_LOST_SAMPLES`] samples.
pub fn between_links(gap_s: Option<f64>) -> GapKind {
    match gap_s {
        Some(gap_s) if gap_s.is_finite() && gap_s >= 0.0 => {
            let samples = samples_of(gap_s);
            if samples <= MAX_LOST_SAMPLES {
                GapKind::Kept { lost: samples }
            } else {
                GapKind::Long { samples }
            }
        }
        _ => GapKind::Long { samples: 0 },
    }
}

/// A gap inside one link, measured twice: `counter_lost` samples by the packet counter, and
/// `clock_gap_s` seconds on the source's clock between two points of the stream that have
/// `rows_between` received samples between them. When the clock says at least half the
/// counter's span more than the counter accounts for, the counter has wrapped: the gap is
/// long and is placed by the clock. Otherwise the counter is believed.
pub fn inside_link(counter_lost: u64, clock_gap_s: f64, rows_between: u64) -> GapKind {
    let by_counter_s = counter_lost.saturating_add(rows_between) as f64 / RATE;
    if clock_gap_s.is_finite() && clock_gap_s - by_counter_s >= COUNTER_SPAN_S / 2.0 {
        GapKind::Long {
            samples: samples_of(clock_gap_s),
        }
    } else {
        GapKind::Kept { lost: counter_lost }
    }
}

/// Whether `clock_gap_s` seconds on the source's clock stay unaccounted for by `positions`
/// sample positions (received and lost) that came with them: at least half the counter's
/// span more than those positions take. A reader that was only held up delivers the samples
/// of the silence all at once afterwards, and they account for it.
pub fn unexplained_is_long(clock_gap_s: f64, positions: u64) -> bool {
    clock_gap_s.is_finite() && clock_gap_s - positions as f64 / RATE >= COUNTER_SPAN_S / 2.0
}

/// The next multiple of 250 at or after `position`: the start of a whole second.
pub fn align_up(position: u64) -> u64 {
    position.div_ceil(250).saturating_mul(250)
}
