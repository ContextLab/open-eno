//! Signals with known answers for the analysis tests: sums of sine waves at
//! the headset's 250 Hz sample rate, a sensor pattern carrying such a sum,
//! seeded noise with a lagged shared source, two four-channel signals for the
//! per-second analyzer, white noise and a sum of sine waves for the app-style
//! values, white noise with a sine wave or a burst added for the state rule,
//! and the worn and desk recordings.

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

/// `n` rows in which every channel holds the same sum of sine waves, each
/// scaled by its entry of `pattern`: row `i` is
/// `pattern[c] * tone(parts, 0.0, n)[i]` for each channel `c`.
pub fn planted(pattern: &[f64; 4], parts: &[(f64, f64)], n: usize) -> Vec<[f64; 4]> {
    tone(parts, 0.0, n)
        .into_iter()
        .map(|v| pattern.map(|p| p * v))
        .collect()
}

/// The sum of two four-channel signals of equal length, sample by sample.
pub fn add(a: &[[f64; 4]], b: &[[f64; 4]]) -> Vec<[f64; 4]> {
    assert_eq!(a.len(), b.len(), "the two signals differ in length");
    a.iter()
        .zip(b)
        .map(|(x, y)| std::array::from_fn(|c| x[c] + y[c]))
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

/// Every sample of `desk_6min.bin`, in microvolts: 93620 rows, none lost.
pub fn desk() -> Vec<[f64; 4]> {
    let mut decoder = Decoder::new();
    let mut events = decoder.push(&fixture("desk_6min.bin"));
    events.extend(decoder.finish());
    let mut data = Vec::new();
    for event in events {
        match event {
            Event::Sample(sample) => data.push(sample.microvolts),
            Event::Lost { at_index, count } => {
                panic!("desk_6min.bin lost {count} samples at {at_index}")
            }
        }
    }
    assert_eq!(data.len(), 93620);
    data
}

/// One draw from the standard normal distribution by the Box–Muller
/// transform: with `u1` and `u2` two successive values of
/// `(next_u64() >> 11) / 2⁵³`, the value is `sqrt(−2 ln(1 − u1)) cos(2π u2)`.
#[cfg(feature = "analysis")]
pub fn gaussian(rng: &mut open_eno::analysis::links::SplitMix64) -> f64 {
    let mut uniform = || (rng.next_u64() >> 11) as f64 / 9007199254740992.0;
    let u1: f64 = uniform();
    let u2: f64 = uniform();
    (-2.0 * (1.0 - u1).ln()).sqrt() * (TAU * u2).cos()
}

/// `n` rows of noise with a shared source. Channels 0 and 3 hold the source
/// at the same time, channel 1 holds it 6 samples (24 ms) later, and channel
/// 2 holds none of it; each channel also has noise of its own.
///
/// With one generator seeded with `seed`, `g[r][c]` is filled with
/// [`gaussian`] values for `r` in `0..n + 6` and `c` in `0..5`, row by row.
/// Row `t` is `[g[t+6][0] + g[t+6][1], g[t][0] + g[t+6][2], g[t+6][3],
/// g[t+6][0] + g[t+6][4]]`.
#[cfg(feature = "analysis")]
pub fn lagged_noise(seed: u64, n: usize) -> Vec<[f64; 4]> {
    let mut rng = open_eno::analysis::links::SplitMix64::new(seed);
    let g: Vec<[f64; 5]> = (0..n + 6)
        .map(|_| std::array::from_fn(|_| gaussian(&mut rng)))
        .collect();
    (0..n)
        .map(|t| {
            let late = &g[t + 6];
            [
                late[0] + late[1],
                g[t][0] + late[2],
                late[3],
                late[0] + late[4],
            ]
        })
        .collect()
}

/// `n` rows of four independent channels of noise with a standard deviation
/// of 5 µV: with one generator seeded with `seed`, each value is
/// `5.0 * gaussian(..)`, drawn row by row and channel by channel.
#[cfg(feature = "analysis")]
pub fn white_noise(seed: u64, n: usize) -> Vec<[f64; 4]> {
    let mut rng = open_eno::analysis::links::SplitMix64::new(seed);
    (0..n)
        .map(|_| std::array::from_fn(|_| 5.0 * gaussian(&mut rng)))
        .collect()
}

/// 480 seconds of noise in which a sine wave is added to both central
/// channels for two minutes: `white_noise(seed, 120000)` with
/// `amplitude * sin(2π hz i / 250)` added to C4 and to C3 for
/// `75000 <= i < 105000`, which is seconds 301 to 420.
#[cfg(feature = "analysis")]
pub fn planted_sine(seed: u64, hz: f64, amplitude: f64) -> Vec<[f64; 4]> {
    let mut x = white_noise(seed, 120000);
    for (i, row) in x.iter_mut().enumerate().take(105000).skip(75000) {
        let v = amplitude * (TAU * hz * i as f64 / 250.0).sin();
        row[C4_ROW] += v;
        row[C3_ROW] += v;
    }
    x
}

/// Adds a 38 Hz sine wave of amplitude 20 to both central channels of the
/// rows `from <= i < to`: `20.0 * sin(2π 38 i / 250)`, `i` counted from the
/// first row of `x`.
pub fn add_burst(x: &mut [[f64; 4]], from: usize, to: usize) {
    for (i, row) in x.iter_mut().enumerate().take(to).skip(from) {
        let v = 20.0 * (TAU * 38.0 * i as f64 / 250.0).sin();
        row[C4_ROW] += v;
        row[C3_ROW] += v;
    }
}

/// `seconds` seconds of sine waves for the app-style values, all at phase 0.
/// A2 is 2 Hz at amplitude 10. A1 is 2, 6 and 10 Hz at 10, 10 and 20; C4 is
/// 2, 10 and 20 Hz at 10, 10 and 20; C3 is 2, 6, 20 and 35 Hz at 10 each.
/// The 2 Hz part cancels in each channel minus A2.
pub fn app_tones(seconds: usize) -> Vec<[f64; 4]> {
    let n = seconds * 250;
    rows(
        &tone(&[(2.0, 10.0)], 0.0, n),
        &tone(&[(2.0, 10.0), (6.0, 10.0), (10.0, 20.0)], 0.0, n),
        &tone(&[(2.0, 10.0), (10.0, 10.0), (20.0, 20.0)], 0.0, n),
        &tone(
            &[(2.0, 10.0), (6.0, 10.0), (20.0, 10.0), (35.0, 10.0)],
            0.0,
            n,
        ),
    )
}

/// `seconds` seconds of four steady channels. A2 is a 2 Hz sine wave of
/// amplitude 10 and A1 a 3 Hz one of amplitude 10, both outside the three
/// bands. C4 is 6, 10 and 20 Hz at amplitudes 10, 10 and 20; C3 is the same
/// frequencies at 10, 20 and 10. The 20 Hz part sits on the upper edge of
/// the 13 to 20 Hz band, which counts a sixth of its power.
pub fn steady(seconds: usize) -> Vec<[f64; 4]> {
    let n = seconds * 250;
    rows(
        &tone(&[(2.0, 10.0)], 0.0, n),
        &tone(&[(3.0, 10.0)], 0.0, n),
        &tone(&[(6.0, 10.0), (10.0, 10.0), (20.0, 20.0)], 0.0, n),
        &tone(&[(6.0, 10.0), (10.0, 20.0), (20.0, 10.0)], 0.0, n),
    )
}

/// 160 seconds in which the 20 Hz part of both central channels changes
/// amplitude. The ears are as in [`steady`]. C4 and C3 are both 6 Hz at
/// amplitude 10, 10 Hz at 20 and 20 Hz at an amplitude that depends on the
/// second `s = i / 250` of sample `i`: 30 for `60 <= s < 100`, 10 for
/// `s >= 100`, and before second 60 it is 9 when `s / 10` is even and 11
/// when it is odd.
pub fn stepped() -> Vec<[f64; 4]> {
    let n = 160 * 250;
    let ears = steady(160);
    let fixed = tone(&[(6.0, 10.0), (10.0, 20.0)], 0.0, n);
    (0..n)
        .map(|i| {
            let s = i / 250;
            let amplitude = if (60..100).contains(&s) {
                30.0
            } else if s >= 100 {
                10.0
            } else if (s / 10).is_multiple_of(2) {
                9.0
            } else {
                11.0
            };
            let c = fixed[i] + amplitude * (TAU * 20.0 * i as f64 / 250.0).sin();
            [ears[i][A2_ROW], ears[i][A1_ROW], c, c]
        })
        .collect()
}

/// Position of A2 in a row.
const A2_ROW: usize = 0;
/// Position of A1 in a row.
const A1_ROW: usize = 1;
/// Position of C4 in a row.
const C4_ROW: usize = 2;
/// Position of C3 in a row.
const C3_ROW: usize = 3;
