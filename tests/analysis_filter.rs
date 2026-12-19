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

/// The magnitude of the chain's response at `hz`, from its impulse response:
/// 80 seconds of it, by which it has died away.
fn response(mains: Mains, hz: f64) -> f64 {
    let mut chain = Chain::eeg(mains);
    let w = std::f64::consts::TAU * hz / 250.0;
    let (mut re, mut im) = (0.0, 0.0);
    for n in 0..20000 {
        let h = chain.step(if n == 0 { 1.0 } else { 0.0 });
        re += h * (w * n as f64).cos();
        im -= h * (w * n as f64).sin();
    }
    re.hypot(im)
}

/// The magnitude the design has at `hz`: a Butterworth high-pass of order 2
/// at 1 Hz, a Butterworth low-pass of order 4 at 45 Hz and a notch of Q 30
/// at the mains frequency, each by the bilinear transform with a pre-warped
/// corner.
fn design(mains: Mains, hz: f64) -> f64 {
    let warped = |f: f64| (std::f64::consts::PI * f / 250.0).tan();
    let high = 1.0 / (1.0 + (warped(1.0) / warped(hz)).powi(4));
    let low = 1.0 / (1.0 + (warped(hz) / warped(45.0)).powi(8));
    let w = std::f64::consts::TAU * hz / 250.0;
    let w0 = std::f64::consts::TAU * mains.hz() / 250.0;
    let width = (w0 / (2.0 * 30.0)).tan() * w.sin();
    let depth = w.cos() - w0.cos();
    let notch = depth * depth / (depth * depth + width * width);
    (high * low * notch).sqrt()
}

// The low-pass sections were once given their Q to nine digits, which put
// the response 4e-9 from the Butterworth design near the corner: enough to
// show against an independent implementation in the power from 30 to 45 Hz.
#[test]
fn the_response_is_the_design_to_rounding() {
    for mains in [Mains::Hz60, Mains::Hz50] {
        for hz in [
            0.5, 1.0, 4.0, 10.0, 20.0, 30.0, 38.0, 42.0, 45.0, 48.0, 55.0,
        ] {
            let (got, want) = (response(mains, hz), design(mains, hz));
            assert!(
                (got / want - 1.0).abs() < 1e-11,
                "{hz} Hz: {got} against {want} ({:e})",
                got / want - 1.0
            );
        }
    }
}
