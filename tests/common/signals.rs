//! Signals with known answers for the analysis tests: sums of sine waves at
//! the headset's 250 Hz sample rate, and the worn recording.

use super::fixture;
use open_eno::packet::{Decoder, Event};
use std::f64::consts::TAU;

/// `n` samples at 250 Hz of the sum, over `(hz, amplitude)` in `parts`, of
/// `amplitude * sin(2π hz i / 250 + phase)`.
pub fn tone(parts: &[(f64, f64)], phase: f64, n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| {
            parts
                .iter()
                .map(|&(hz, amplitude)| amplitude * (TAU * hz * i as f64 / 250.0 + phase).sin())
                .sum()
        })
        .collect()
}

/// Four channel signals of equal length as rows in channel order A2, A1,
/// C4, C3.
pub fn rows(a2: &[f64], a1: &[f64], c4: &[f64], c3: &[f64]) -> Vec<[f64; 4]> {
    assert!(
        a1.len() == a2.len() && c4.len() == a2.len() && c3.len() == a2.len(),
        "the four channels differ in length"
    );
    (0..a2.len())
        .map(|i| [a2[i], a1[i], c4[i], c3[i]])
        .collect()
}

/// Root mean square of `x`.
pub fn rms(x: &[f64]) -> f64 {
    (x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64).sqrt()
}

/// Every sample of `worn_cues_40s.bin`, in microvolts: 9996 rows, none lost.
pub fn worn() -> Vec<[f64; 4]> {
    let mut decoder = Decoder::new();
    let mut events = decoder.push(&fixture("worn_cues_40s.bin"));
    events.extend(decoder.finish());
    let mut data = Vec::new();
    for event in events {
        match event {
            Event::Sample(sample) => data.push(sample.microvolts),
            Event::Lost { at_index, count } => {
                panic!("worn_cues_40s.bin lost {count} samples at {at_index}")
            }
        }
    }
    assert_eq!(data.len(), 9996);
    data
}
