#![cfg(feature = "analysis")]

mod common;

use common::signals::{rms, tone};
use open_eno::analysis::filter::Mains;
use open_eno::analysis::quality::{
    classify, contact_features, segment_usable, Contact, ContactFeatures, Thresholds,
};
use open_eno::analysis::spectrum::SegmentFft;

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
}

#[test]
fn classes_are_serialised_in_lower_case() {
    let json = serde_json::to_string(&[Contact::Good, Contact::Weak, Contact::Off]).unwrap();
    assert_eq!(json, r#"["good","weak","off"]"#);
}
