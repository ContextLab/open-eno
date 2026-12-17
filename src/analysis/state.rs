//! The state label of a session, second by second.
//!
//! A label is the outcome of a rule applied to the focus index and the calm
//! index (see [`super::index`]): whether each index has stayed above a level
//! set from the session's own baseline. It names what the rule gave for
//! those numbers; it is not a measurement of a mental state.

use serde::{Deserialize, Serialize};

/// The kind of session, chosen when it starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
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

/// The numbers of the state rule (see [`step_latch`]).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct StateNumbers {
    /// The level, in baseline standard deviations, at or above which an
    /// index counts towards turning on.
    pub enter_sd: f64,
    /// Seconds in a row at or above `enter_sd` that turn an index on.
    pub enter_hold_s: u32,
    /// The level, in baseline standard deviations, below which an index
    /// counts towards turning off.
    pub leave_sd: f64,
    /// Seconds in a row below `leave_sd` that turn an index off.
    pub leave_hold_s: u32,
}

impl Default for StateNumbers {
    /// The starting numbers: on after 5 seconds at or above 1.0, off after
    /// 5 seconds below 0.5.
    fn default() -> Self {
        Self {
            enter_sd: 1.0,
            enter_hold_s: 5,
            leave_sd: 0.5,
            leave_hold_s: 5,
        }
    }
}

/// What the state rule carries from one second to the next for one index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Latch {
    /// Whether the index currently counts as above its level.
    pub on: bool,
    /// Seconds in a row the index has been on the other side of the level
    /// that would change `on`.
    pub run_s: u32,
}

/// The state rule for one index (focus or calm), called once a second after
/// the baseline has ended.
///
/// `latch.on` says whether the index currently counts as "above its level".
/// `latch.run_s` is how many seconds in a row the index has been on the
/// other side of the level that would change that. `z` is this second's
/// index as a distance from the session's baseline median, in baseline
/// standard deviations; `None` means this second had no reading. Returns
/// the latch after this second.
///
/// Starting numbers (`StateNumbers::default()`): turn on once `z` has been
/// at or above `enter_sd` (1.0) for `enter_hold_s` (5) seconds in a row;
/// turn off once `z` has been below `leave_sd` (0.5) for `leave_hold_s` (5)
/// seconds in a row. Between the two levels nothing changes, which is what
/// stops the state flickering.
///
/// The body is the builder's default, put in on 2026-12-17. The numbers and
/// the logic remain the owner's to change (design, section 6, "State").
pub fn step_latch(latch: Latch, z: Option<f64>, numbers: &StateNumbers) -> Latch {
    let Some(z) = z else { return latch };
    let crossing = if latch.on {
        z < numbers.leave_sd
    } else {
        z >= numbers.enter_sd
    };
    if !crossing {
        return Latch {
            on: latch.on,
            run_s: 0,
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
        }
    } else {
        Latch {
            on: latch.on,
            run_s: latch.run_s + 1,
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
