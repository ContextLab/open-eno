#![cfg(feature = "analysis")]

use open_eno::analysis::state::{state_for, step_latch, Latch, SessionKind, State, StateNumbers};

/// A latch that is on, with no seconds counted towards turning off.
const ON: Latch = Latch {
    on: true,
    run_s: 0,
    quiet_s: 0,
};

/// The latch after `step_latch` has been called once for each of `zs`, in
/// order, starting from `start`.
fn run(start: Latch, zs: &[Option<f64>], n: &StateNumbers) -> Latch {
    zs.iter().fold(start, |latch, z| step_latch(latch, *z, n))
}

#[test]
fn the_starting_numbers() {
    assert_eq!(
        StateNumbers::default(),
        StateNumbers::new(3.5, 10, 2.0, 5, 30, 2.0, 45)
    );
    assert_eq!(
        Latch::default(),
        Latch {
            on: false,
            run_s: 0,
            quiet_s: 0
        }
    );
}

#[test]
fn turns_on_at_the_tenth_second_at_or_above_3_5_sd() {
    let d = StateNumbers::default();
    let after_nine = run(Latch::default(), &[Some(3.5); 9], &d);
    assert!(!after_nine.on);
    let after_ten = run(after_nine, &[Some(3.5)], &d);
    assert!(after_ten.on);
}

#[test]
fn a_dip_restarts_the_count() {
    let d = StateNumbers::default();
    let mut zs = vec![Some(3.7); 9];
    zs.push(Some(3.4));
    zs.extend([Some(3.7); 9]);
    let latch = run(Latch::default(), &zs, &d);
    assert!(!latch.on);
    let latch = run(latch, &[Some(3.7)], &d);
    assert!(latch.on);
}

#[test]
fn between_the_levels_nothing_changes() {
    let d = StateNumbers::default();
    assert!(run(ON, &[Some(2.7); 20], &d).on);
    assert!(!run(Latch::default(), &[Some(2.7); 20], &d).on);
}

#[test]
fn turns_off_at_the_fifth_second_below_two_sd() {
    let d = StateNumbers::default();
    let after_four = run(ON, &[Some(1.99); 4], &d);
    assert!(after_four.on);
    let after_five = run(after_four, &[Some(1.99)], &d);
    assert!(!after_five.on);
}

#[test]
fn exactly_the_leave_level_is_not_below() {
    let d = StateNumbers::default();
    assert!(run(ON, &[Some(2.0); 10], &d).on);
}

#[test]
fn a_second_with_no_reading_only_counts_the_quiet() {
    let d = StateNumbers::default();
    let start = Latch {
        on: false,
        run_s: 8,
        quiet_s: 0,
    };
    let latch = step_latch(start, None, &d);
    assert_eq!(
        latch,
        Latch {
            on: false,
            run_s: 8,
            quiet_s: 1
        }
    );
    let latch = run(latch, &[Some(3.5); 2], &d);
    assert!(latch.on);
    assert_eq!(latch.quiet_s, 0);
}

#[test]
fn a_latch_is_dropped_after_more_than_thirty_quiet_seconds() {
    let d = StateNumbers::default();
    let latch = run(ON, &[None; 30], &d);
    assert!(latch.on);
    assert_eq!(latch.quiet_s, 30);
    assert_eq!(step_latch(latch, None, &d), Latch::default());

    // A second with a z starts the quiet count again.
    let mut zs = vec![None; 20];
    zs.push(Some(3.0));
    zs.extend([None; 20]);
    assert!(run(ON, &zs, &d).on);

    let mut short = StateNumbers::default();
    short.max_gap_s = 2;
    assert_eq!(run(ON, &[None; 3], &short), Latch::default());
}

#[test]
fn the_count_is_kept_through_seconds_with_no_reading() {
    // The seconds that count need not follow one another: 5 at the level,
    // 30 without a reading and 5 more at the level turn the latch on.
    let d = StateNumbers::default();
    let five = run(Latch::default(), &[Some(3.5); 5], &d);
    assert_eq!(
        five,
        Latch {
            on: false,
            run_s: 5,
            quiet_s: 0
        }
    );
    let kept = run(five, &[None; 30], &d);
    assert_eq!(
        kept,
        Latch {
            on: false,
            run_s: 5,
            quiet_s: 30
        }
    );
    assert!(!run(kept, &[Some(3.5); 4], &d).on);
    assert!(run(kept, &[Some(3.5); 5], &d).on);

    // One more second without a reading, 31, and the count is dropped: 5
    // more at the level are then only 5 of the 10.
    let dropped = step_latch(kept, None, &d);
    assert_eq!(dropped, Latch::default());
    let after = run(dropped, &[Some(3.5); 5], &d);
    assert_eq!(
        after,
        Latch {
            on: false,
            run_s: 5,
            quiet_s: 0
        }
    );
}

#[test]
fn a_second_that_counts_ends_the_quiet() {
    // 20 seconds without a reading on each side of one second with a z are
    // two stretches of 20, not one of 40, whichever way that second counts.
    let d = StateNumbers::default();
    let mut zs = vec![None; 20];
    zs.push(Some(3.5));
    zs.extend([None; 20]);
    assert_eq!(
        run(Latch::default(), &zs, &d),
        Latch {
            on: false,
            run_s: 1,
            quiet_s: 20
        }
    );
    zs[20] = Some(1.0);
    assert_eq!(
        run(ON, &zs, &d),
        Latch {
            on: true,
            run_s: 1,
            quiet_s: 20
        }
    );
    // The second at which the latch changes ends the quiet as well.
    let mut zs = vec![Some(3.5); 9];
    zs.extend([None; 20]);
    zs.push(Some(3.5));
    zs.extend([None; 20]);
    assert_eq!(
        run(Latch::default(), &zs, &d),
        Latch {
            on: true,
            run_s: 0,
            quiet_s: 20
        }
    );
}

#[test]
fn the_numbers_come_from_the_argument() {
    let mut n = StateNumbers::default();
    n.enter_sd = 2.0;
    n.enter_hold_s = 2;
    n.leave_sd = 0.5;
    n.leave_hold_s = 5;
    let latch = run(Latch::default(), &[Some(1.5); 10], &n);
    assert!(!latch.on);
    let latch = run(latch, &[Some(2.0); 2], &n);
    assert!(latch.on);
}

#[test]
fn session_kind_decides_when_both_are_on() {
    use SessionKind::{Focus, Meditation, RecordOnly};
    assert_eq!(state_for(Focus, true, true, true), Some(State::Focused));
    assert_eq!(state_for(Meditation, true, true, true), Some(State::Calm));
    assert_eq!(state_for(Focus, true, false, true), Some(State::Calm));
    assert_eq!(
        state_for(Meditation, true, true, false),
        Some(State::Focused)
    );
    assert_eq!(state_for(Focus, true, false, false), Some(State::Neither));
    assert_eq!(state_for(Focus, false, true, true), Some(State::NoReading));
    assert_eq!(state_for(RecordOnly, true, true, true), None);
    assert_eq!(state_for(RecordOnly, false, false, false), None);
}

#[test]
fn labels_are_written_in_lower_case_with_underscores() {
    let json = |s: State| serde_json::to_string(&s).unwrap();
    assert_eq!(json(State::Focused), "\"focused\"");
    assert_eq!(json(State::Calm), "\"calm\"");
    assert_eq!(json(State::Neither), "\"neither\"");
    assert_eq!(json(State::NoReading), "\"no_reading\"");
    assert_eq!(
        serde_json::to_string(&SessionKind::RecordOnly).unwrap(),
        "\"record_only\""
    );
}

#[test]
fn a_session_kind_reads_back_from_json() {
    for (kind, text) in [
        (SessionKind::Focus, "\"focus\""),
        (SessionKind::Meditation, "\"meditation\""),
        (SessionKind::RecordOnly, "\"record_only\""),
    ] {
        assert_eq!(serde_json::to_string(&kind).unwrap(), text);
        assert_eq!(serde_json::from_str::<SessionKind>(text).unwrap(), kind);
    }
    assert!(serde_json::from_str::<SessionKind>("\"other\"").is_err());
}
