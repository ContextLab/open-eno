#![cfg(feature = "analysis")]

mod common;

use common::signals::{rms, tone};
use open_eno::analysis::filter::Mains;
use open_eno::analysis::quality::{
    classify, contact_features, segment_usable, Contact, ContactFeatures, Thresholds,
};
use open_eno::analysis::spectrum::SegmentFft;
use std::collections::HashSet;

/// The class, under the default thresholds, of features that are those of a
/// good contact except for the one `change` makes.
fn class_with(change: impl Fn(&mut ContactFeatures)) -> Contact {
    let mut f = ContactFeatures {
        level_uv: 20.0,
        mains_uv: 5.0,
        drift_uv: 50.0,
    };
    change(&mut f);
    classify(&f, &Thresholds::default())
}

#[test]
fn mains_level_of_a_known_hum() {
    let raw: Vec<f64> = tone(&[(60.0, 100.0)], 0.0, 500)
        .iter()
        .map(|v| 2000.0 + v)
        .collect();
    let filtered = vec![0.0; 500];
    let fft = SegmentFft::new();

    let f = contact_features(&raw, &filtered, Mains::Hz60, &fft);
    assert!((f.mains_uv - 70.7107).abs() < 0.001, "{f:?}");

    let f = contact_features(&raw, &filtered, Mains::Hz50, &fft);
    assert!(f.mains_uv < 1e-6, "{f:?}");
}

#[test]
fn drift_of_a_known_ramp() {
    let raw: Vec<f64> = (0..500).map(|i| 1.6 * i as f64).collect();
    let f = contact_features(&raw, &vec![0.0; 500], Mains::Hz60, &SegmentFft::new());
    assert!((f.drift_uv - 600.0).abs() < 1e-6, "{f:?}");
}

#[test]
fn level_of_a_known_sine() {
    let filtered = tone(&[(10.0, 20.0)], 0.0, 500);
    let f = contact_features(&vec![0.0; 500], &filtered, Mains::Hz60, &SegmentFft::new());
    assert!((f.level_uv - 14.142136).abs() < 1e-6, "{f:?}");
    assert!((f.level_uv - rms(&filtered)).abs() < 1e-12, "{f:?}");
}

#[test]
fn each_feature_alone_decides() {
    assert_eq!(class_with(|_| {}), Contact::Good);

    assert_eq!(class_with(|f| f.level_uv = 60.0), Contact::Good);
    assert_eq!(class_with(|f| f.level_uv = 60.1), Contact::Weak);
    assert_eq!(class_with(|f| f.level_uv = 150.0), Contact::Weak);
    assert_eq!(class_with(|f| f.level_uv = 150.1), Contact::Off);
    assert_eq!(class_with(|f| f.level_uv = 0.04), Contact::Off);

    assert_eq!(class_with(|f| f.mains_uv = 20.1), Contact::Weak);
    assert_eq!(class_with(|f| f.mains_uv = 100.1), Contact::Off);

    assert_eq!(class_with(|f| f.drift_uv = 150.1), Contact::Weak);
    assert_eq!(class_with(|f| f.drift_uv = 600.1), Contact::Off);
}

#[test]
fn a_flat_channel_is_off_and_finite() {
    let zero = vec![0.0; 500];
    let f = contact_features(&zero, &zero, Mains::Hz60, &SegmentFft::new());
    assert_eq!(f.level_uv, 0.0);
    assert_eq!(f.mains_uv, 0.0);
    assert_eq!(f.drift_uv, 0.0);
    assert_eq!(classify(&f, &Thresholds::default()), Contact::Off);
}

#[test]
fn usable_needs_no_off_contact_and_a_peak_within_the_limit() {
    use Contact::{Good, Off, Weak};
    let t = Thresholds::default();
    assert!(segment_usable(&[Good, Weak, Good, Good], 100.0, &t));
    assert!(!segment_usable(&[Good, Weak, Good, Good], 100.1, &t));
    assert!(!segment_usable(&[Good, Good, Off, Good], 10.0, &t));
    assert!(!segment_usable(&[Good, Good, Good, Good], f64::NAN, &t));
    assert!(!segment_usable(
        &[Good, Good, Good, Good],
        f64::INFINITY,
        &t
    ));
}

#[test]
fn classes_are_serialised_in_lower_case() {
    let classes = [Contact::Good, Contact::Weak, Contact::Off];
    let json = serde_json::to_string(&classes).unwrap();
    assert_eq!(json, r#"["good","weak","off"]"#);

    let back: [Contact; 3] = serde_json::from_str(&json).unwrap();
    assert_eq!(back, classes);
    assert!(serde_json::from_str::<Contact>(r#""Good""#).is_err());
}

#[test]
fn classes_can_be_keys_of_a_hash_set() {
    let seen: HashSet<Contact> = [Contact::Weak, Contact::Off, Contact::Weak]
        .into_iter()
        .collect();
    assert_eq!(seen.len(), 2);
    assert!(seen.contains(&Contact::Off) && !seen.contains(&Contact::Good));
}

#[test]
fn a_feature_that_is_not_finite_is_off() {
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(class_with(|f| f.level_uv = bad), Contact::Off, "{bad}");
        assert_eq!(class_with(|f| f.mains_uv = bad), Contact::Off, "{bad}");
        assert_eq!(class_with(|f| f.drift_uv = bad), Contact::Off, "{bad}");
    }
}

#[test]
fn a_feature_equal_to_a_limit_is_not_beyond_it() {
    assert_eq!(class_with(|f| f.mains_uv = 20.0), Contact::Good);
    assert_eq!(class_with(|f| f.mains_uv = 100.0), Contact::Weak);
    assert_eq!(class_with(|f| f.drift_uv = 150.0), Contact::Good);
    assert_eq!(class_with(|f| f.drift_uv = 600.0), Contact::Weak);
    // A level of exactly the flat limit is not below it.
    assert_eq!(class_with(|f| f.level_uv = 0.05), Contact::Good);
}

#[test]
fn off_outranks_weak() {
    let weak_level_off_mains = class_with(|f| {
        f.level_uv = 60.1;
        f.mains_uv = 100.1;
    });
    assert_eq!(weak_level_off_mains, Contact::Off);
    let off_level_weak_drift = class_with(|f| {
        f.level_uv = 150.1;
        f.drift_uv = 150.1;
    });
    assert_eq!(off_level_weak_drift, Contact::Off);
    let weak_mains_off_drift = class_with(|f| {
        f.mains_uv = 20.1;
        f.drift_uv = 600.1;
    });
    assert_eq!(weak_mains_off_drift, Contact::Off);
}

#[test]
fn a_falling_ramp_drifts_as_far_as_a_rising_one() {
    let raw: Vec<f64> = (0..500).map(|i| -1.6 * i as f64).collect();
    let f = contact_features(&raw, &vec![0.0; 500], Mains::Hz60, &SegmentFft::new());
    assert!((f.drift_uv - 600.0).abs() < 1e-6, "{f:?}");
}

// A tone of amplitude 100 on a bin has two thirds of its power of 5000 µV²
// in that bin and one sixth in each neighbour. The mains level counts bins
// 118 to 122 for 60 Hz, so a tone on bin 121 is counted whole, a tone on
// bin 122 loses the sixth in bin 123, and a tone on bin 123 keeps only the
// sixth in bin 122: the square roots of 5000, 4166.667 and 833.333.
#[test]
fn the_mains_level_counts_two_bins_each_side_of_the_mains_bin() {
    let fft = SegmentFft::new();
    for (hz, want) in [
        (60.5, 70.7107),
        (59.5, 70.7107),
        (61.0, 64.5497),
        (59.0, 64.5497),
        (61.5, 28.8675),
        (58.5, 28.8675),
    ] {
        let raw = tone(&[(hz, 100.0)], 0.0, 500);
        let f = contact_features(&raw, &vec![0.0; 500], Mains::Hz60, &fft);
        assert!((f.mains_uv - want).abs() < 0.001, "{hz} Hz: {f:?}");
    }
}

#[test]
#[should_panic(expected = "the raw segment is 500 samples")]
fn a_raw_segment_of_the_wrong_length_is_refused() {
    contact_features(&[0.0; 499], &[0.0; 500], Mains::Hz60, &SegmentFft::new());
}

#[test]
#[should_panic(expected = "the filtered segment is 500 samples")]
fn a_filtered_segment_of_the_wrong_length_is_refused() {
    contact_features(&[0.0; 500], &[0.0; 499], Mains::Hz60, &SegmentFft::new());
}
