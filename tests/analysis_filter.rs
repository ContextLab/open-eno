#![cfg(feature = "analysis")]

mod common;

use common::signals::{rms, tone, worn};
use open_eno::analysis::filter::{Chain, Mains};
use open_eno::analysis::{average_reference, central};

/// Steady-state gain of the chain for a 20 µV tone at `hz`: the ratio of
/// output to input RMS over the second half of 8 seconds.
fn gain(mains: Mains, hz: f64) -> f64 {
    let mut chain = Chain::eeg(mains);
    let x = tone(&[(hz, 20.0)], 0.0, 2000);
    chain.reset_to(x[0]);
    let y: Vec<f64> = x.iter().map(|&v| chain.step(v)).collect();
    rms(&y[1000..]) / rms(&x[1000..])
}

// The gain at 1 Hz is that of the whole chain, which happens to round to the
// digits of 1/sqrt(2); it is a measured design value, not the constant.
#[allow(clippy::approx_constant)]
#[test]
fn gains_match_the_design() {
    for (hz, want) in [
        (1.0, 0.707107),
        (6.0, 0.999609),
        (10.0, 0.999926),
        (20.0, 0.999528),
        (30.0, 0.988388),
        (45.0, 0.705723),
    ] {
        assert!((gain(Mains::Hz60, hz) - want).abs() < 0.0005, "{hz} Hz");
    }
    assert!(gain(Mains::Hz60, 60.0) < 0.001);
    assert!(gain(Mains::Hz50, 50.0) < 0.001);
    assert!((gain(Mains::Hz50, 60.0) - 0.203455).abs() < 0.0005);
}

#[test]
fn a_large_offset_makes_no_transient_at_the_start_or_after_a_reset() {
    let mut chain = Chain::eeg(Mains::Hz60);
    chain.reset_to(2000.0);
    assert!((0..500).all(|_| chain.step(2000.0).abs() < 1e-6));
    chain.reset_to(-33000.0);
    assert!((0..500).all(|_| chain.step(-33000.0).abs() < 1e-6));
}

#[test]
fn derivations_do_not_depend_on_what_is_common_to_all_four() {
    let row = [10.0, 30.0, 50.0, 100.0]; // A2, A1, C4, C3
    assert_eq!(central(&row), [30.0, 80.0]);
    assert_eq!(average_reference(&row), [-37.5, -17.5, 2.5, 52.5]);
    let shifted = row.map(|v| v + 1000.0);
    assert_eq!(central(&shifted), [30.0, 80.0]);
    assert_eq!(average_reference(&shifted), [-37.5, -17.5, 2.5, 52.5]);
}

#[test]
fn the_worn_recording_is_brought_to_zero_mean() {
    let data = worn();
    for ch in 0..4 {
        let mut chain = Chain::eeg(Mains::Hz60);
        chain.reset_to(data[0][ch]);
        let y: Vec<f64> = data.iter().map(|r| chain.step(r[ch])).collect();
        let raw_mean = data.iter().map(|r| r[ch]).sum::<f64>() / data.len() as f64;
        let mean = y[500..].iter().sum::<f64>() / (y.len() - 500) as f64;
        assert!(
            raw_mean.abs() > 100.0 && mean.abs() < 10.0,
            "channel {ch}: {raw_mean} -> {mean}"
        );
    }
}
