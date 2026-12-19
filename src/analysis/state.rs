//! The state label of a session, second by second.
//!
//! A label is the outcome of a rule applied to the focus index and the calm
//! index (see [`super::index`]): whether each index has stayed above a level
//! set from the session's own baseline. It names what the rule gave for
//! those numbers; it is not a measurement of a mental state. The numbers of
//! the rule ([`StateNumbers`]) are provisional.

use serde::{Deserialize, Serialize};

/// The kind of session, chosen when it starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionKind {
    /// A session in which the focus index decides when both indices are on.
    Focus,
    /// A session in which the calm index decides when both indices are on.
    Meditation,
    /// A session that is recorded without a state label.
    RecordOnly,
}

/// The label for one second.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// The focus index is on.
    Focused,
    /// The calm index is on.
    Calm,
    /// Neither index is on.
    Neither,
    /// This second had no reading.
    NoReading,
}

/// The numbers of the state rule (see [`step_latch`]) and of what is given
/// to it. All of them are provisional: they were chosen by simulation on
/// noise and have not been tried on a worn headset.
///
/// More numbers may be added in a later version, so outside this crate a
/// value is made with [`StateNumbers::default`] or [`StateNumbers::new`] and
/// adjusted by assigning to its fields.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[non_exhaustive]
pub struct StateNumbers {
    /// The level, in baseline standard deviations, at or above which an
    /// index counts towards turning on.
    pub enter_sd: f64,
    /// Seconds at or above `enter_sd`, with no second below it between
    /// them, that turn an index on. Seconds without a z do not count and do
    /// not break the run.
    pub enter_hold_s: u32,
    /// The level, in baseline standard deviations, below which an index
    /// counts towards turning off.
    pub leave_sd: f64,
    /// Seconds below `leave_sd`, with no second at or above it between
    /// them, that turn an index off. Seconds without a z do not count and
    /// do not break the run.
    pub leave_hold_s: u32,
    /// The most seconds in a row without a z that a latch is kept through.
    pub max_gap_s: u32,
    /// The muscle gate: a second whose power from 30 to 45 Hz is more than
    /// this many times the baseline's median has no z, and such a second is
    /// left out of the baseline.
    pub muscle_factor: f64,
    /// Fewest seconds that pass the muscle gate for the baseline to close.
    pub min_baseline_values: usize,
}

impl StateNumbers {
    /// The numbers with every value given, in the order of the fields.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        enter_sd: f64,
        enter_hold_s: u32,
        leave_sd: f64,
        leave_hold_s: u32,
        max_gap_s: u32,
        muscle_factor: f64,
        min_baseline_values: usize,
    ) -> StateNumbers {
        StateNumbers {
            enter_sd,
            enter_hold_s,
            leave_sd,
            leave_hold_s,
            max_gap_s,
            muscle_factor,
            min_baseline_values,
        }
    }
}

impl Default for StateNumbers {
    /// The starting numbers: on after 10 seconds at or above 3.5, off after
    /// 5 seconds below 2.0, a latch dropped after more than 30 seconds
    /// without a z, a muscle gate at 2 times the baseline's median, and a
    /// baseline of at least 45 values.
    fn default() -> Self {
        Self {
            enter_sd: 3.5,
            enter_hold_s: 10,
            leave_sd: 2.0,
            leave_hold_s: 5,
            max_gap_s: 30,
            muscle_factor: 2.0,
            min_baseline_values: 45,
        }
    }
}

/// What the state rule carries from one second to the next for one index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Latch {
    /// Whether the index currently counts as above its level.
    pub on: bool,
    /// Seconds the index has been on the other side of the level that
    /// would change `on`, with no second on this side between them. Seconds
    /// without a z are not counted and do not end the run.
    pub run_s: u32,
    /// Seconds in a row without a z.
    pub quiet_s: u32,
}

/// The state rule for one index (focus or calm), called once a second after
/// the baseline has ended.
///
/// `latch.on` says whether the index currently counts as "above its level".
/// `latch.run_s` is how many seconds the index has been on the other side
/// of the level that would change that, and `latch.quiet_s` how many
/// seconds in a row had no z. `z` is this second's index as a distance
/// from the session's baseline median, in baseline standard deviations;
/// `None` means this second had none. Returns the latch after this second.
///
/// With a z: turn on once `z` has been at or above `enter_sd` (3.5) for
/// `enter_hold_s` (10) seconds; turn off once `z` has been below
/// `leave_sd` (2.0) for `leave_hold_s` (5) seconds. The count starts again
/// at any second with a z that is not counting. Between the two levels
/// nothing changes, which is what stops the state flickering.
///
/// Without a z: the whole latch stays as it was, the count included, so a
/// short loss of signal does not end a state, but only for `max_gap_s`
/// (30) seconds in a row. One more and the latch starts again from off
/// with a count of zero.
///
/// So the seconds that count need not follow one another on the clock.
/// Five seconds at or above 3.5, then up to 30 seconds without a z, then
/// five more at or above 3.5 turn the index on. With 31 seconds without a
/// z in between, the first five are dropped and ten more are needed.
///
/// The numbers (`StateNumbers::default()`) were chosen by simulation on
/// noise: of 300 simulated hours each of white noise and of 1/f noise, no
/// session had an index on for as much as 5 % of its seconds. They are
/// provisional. No source in the literature gives such numbers and they
/// have not been tried on a worn headset. The builder wrote this body on
/// the owner's delegation, on 2026-12-17 (design, section 6, "State rule").
pub fn step_latch(latch: Latch, z: Option<f64>, numbers: &StateNumbers) -> Latch {
    let Some(z) = z else {
        let quiet_s = latch.quiet_s.saturating_add(1);
        if quiet_s > numbers.max_gap_s {
            return Latch::default();
        }
        return Latch { quiet_s, ..latch };
    };
    let crossing = if latch.on {
        z < numbers.leave_sd
    } else {
        z >= numbers.enter_sd
    };
    if !crossing {
        return Latch {
            on: latch.on,
            run_s: 0,
            quiet_s: 0,
        };
    }
    let needed = if latch.on {
        numbers.leave_hold_s
    } else {
        numbers.enter_hold_s
    };
    if latch.run_s + 1 >= needed {
        Latch {
            on: !latch.on,
            run_s: 0,
            quiet_s: 0,
        }
    } else {
        Latch {
            on: latch.on,
            run_s: latch.run_s + 1,
            quiet_s: 0,
        }
    }
}

/// The label for one second of a session of `kind`. `reading` says whether
/// this second had a reading; `focus_on` and `calm_on` are the two latches.
///
/// A record-only session has no label (`None`). Otherwise a second with no
/// reading is [`State::NoReading`]. When both indices are on, the kind of
/// session decides: [`State::Focused`] in a focus session, [`State::Calm`]
/// in a meditation session. When one is on, the label is that one's; when
/// neither is, [`State::Neither`].
pub fn state_for(kind: SessionKind, reading: bool, focus_on: bool, calm_on: bool) -> Option<State> {
    if kind == SessionKind::RecordOnly {
        return None;
    }
    if !reading {
        return Some(State::NoReading);
    }
    Some(match (focus_on, calm_on) {
        (true, true) if kind == SessionKind::Meditation => State::Calm,
        (true, _) => State::Focused,
        (false, true) => State::Calm,
        (false, false) => State::Neither,
    })
}
