//! How a gap is classed: kept by the analysis, or long (a new baseline).

use open_eno::analysis::pipeline::MAX_LOST_SAMPLES;
use open_eno_app::gaps::{
    align_up, between_links, inside_link, unexplained_is_long, GapKind, COUNTER_SPAN_S,
};

#[test]
fn the_longest_gap_the_counter_can_express_is_kept() {
    assert_eq!(MAX_LOST_SAMPLES, 65_535);
    assert_eq!(COUNTER_SPAN_S, 262.144);
    assert_eq!(between_links(Some(262.14)), GapKind::Kept { lost: 65535 });
    assert_eq!(
        between_links(Some(262.144)),
        GapKind::Long { samples: 65536 }
    );
    assert_eq!(between_links(None), GapKind::Long { samples: 0 });
    assert_eq!(between_links(Some(0.0)), GapKind::Kept { lost: 0 });
    assert_eq!(between_links(Some(30.0)), GapKind::Kept { lost: 7500 });
    assert_eq!(
        between_links(Some(600.0)),
        GapKind::Long { samples: 150_000 }
    );
    // A gap that is not a length is not known.
    assert_eq!(between_links(Some(f64::NAN)), GapKind::Long { samples: 0 });
    assert_eq!(between_links(Some(-1.0)), GapKind::Long { samples: 0 });
}

#[test]
fn a_wrapped_counter_is_caught_by_the_clock() {
    assert_eq!(inside_link(0, 300.0, 25), GapKind::Long { samples: 75000 });
    assert_eq!(inside_link(10, 0.2, 25), GapKind::Kept { lost: 10 });
    // 300 s by the clock, 151.4 s by the counter: 148.6 s apart, above half the span.
    assert_eq!(
        inside_link(37_856, 300.0, 0),
        GapKind::Long { samples: 75000 }
    );
    // 262.1 s by the clock, 260 s by the counter: the counter is believed.
    assert_eq!(inside_link(65_000, 262.1, 0), GapKind::Kept { lost: 65000 });
    // Exactly half the span apart is long; just under it is kept.
    assert_eq!(inside_link(0, 131.072, 0), GapKind::Long { samples: 32768 });
    assert_eq!(inside_link(0, 131.0, 0), GapKind::Kept { lost: 0 });
    // A clock that says less than the counter (chunks read late, in a burst) is kept.
    assert_eq!(inside_link(500, 0.0, 25), GapKind::Kept { lost: 500 });
}

#[test]
fn align_up_goes_to_a_whole_second() {
    assert_eq!(align_up(0), 0);
    assert_eq!(align_up(1), 250);
    assert_eq!(align_up(250), 250);
    assert_eq!(align_up(115_000), 115_000);
    assert_eq!(align_up(105_536), 105_750);
}

#[test]
fn chunks_that_come_at_once_after_a_silence_account_for_it() {
    // A reader held up for 1.4 s at speed 100: 140 s on the clock, and then the 140 s of
    // samples all at once. Nothing is unaccounted for.
    assert!(!unexplained_is_long(140.0, 35_000));
    // The same silence with only the chunk that ended it: it looks long.
    assert!(unexplained_is_long(140.0, 25));
    // A real silence of 300 s with the half second of samples that came while looking.
    assert!(unexplained_is_long(300.5, 125));
    // The boundary: half the counter's span, 131.072 s.
    assert!(unexplained_is_long(131.072, 0));
    assert!(!unexplained_is_long(131.071, 0));
    assert!(!unexplained_is_long(131.072 + 1.0, 251));
    assert!(!unexplained_is_long(f64::NAN, 0));
}
