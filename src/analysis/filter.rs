//! Causal filters for one channel at 250 Hz.
//!
//! [`Chain::eeg`] passes 1 to 45 Hz and removes the mains frequency. Each
//! output depends only on the samples up to that point, so the chain can run
//! on a live stream one sample at a time.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::f64::consts::{FRAC_1_SQRT_2, TAU};

/// Sample rate of the headset, in Hz.
const SAMPLE_RATE_HZ: f64 = 250.0;
/// Corner of the high-pass section, in Hz.
const HIGH_PASS_HZ: f64 = 1.0;
/// Corner of the two low-pass sections, in Hz.
const LOW_PASS_HZ: f64 = 45.0;
/// Q of the two low-pass sections, which together are a fourth-order
/// Butterworth: `1 / (2 cos(π/8))` and `1 / (2 cos(3π/8))`, to the last
/// digit of an `f64`.
const LOW_PASS_Q: [f64; 2] = [0.541_196_100_146_197, 1.306_562_964_876_376_5];
/// Q of the mains notch: centre frequency over the width of the notch.
const NOTCH_Q: f64 = 30.0;

/// Frequency of the mains supply, which the notch removes. In serialized
/// form it is its number of Hz, `60.0` or `50.0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mains {
    #[default]
    Hz60,
    Hz50,
}

impl Mains {
    /// The frequency in Hz.
    pub fn hz(self) -> f64 {
        match self {
            Mains::Hz60 => 60.0,
            Mains::Hz50 => 50.0,
        }
    }
}

impl Serialize for Mains {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_f64(self.hz())
    }
}

impl<'de> Deserialize<'de> for Mains {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Mains, D::Error> {
        let hz = f64::deserialize(deserializer)?;
        [Mains::Hz60, Mains::Hz50]
            .into_iter()
            .find(|mains| mains.hz() == hz)
            .ok_or_else(|| {
                serde::de::Error::custom(format!("the mains frequency is 50 or 60 Hz, not {hz}"))
            })
    }
}

/// One second-order section in transposed direct form II, with `a0 = 1`.
#[derive(Debug, Clone)]
struct Biquad {
    b: [f64; 3],
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Biquad {
    fn new(b: [f64; 3], a1: f64, a2: f64) -> Biquad {
        Biquad {
            b,
            a1,
            a2,
            z1: 0.0,
            z2: 0.0,
        }
    }

    /// `(cos w, α)` for a corner at `hz` with quality `q`.
    fn corner(hz: f64, q: f64) -> (f64, f64) {
        let w = TAU * hz / SAMPLE_RATE_HZ;
        (w.cos(), w.sin() / (2.0 * q))
    }

    fn high_pass(hz: f64, q: f64) -> Biquad {
        let (c, alpha) = Biquad::corner(hz, q);
        let a0 = 1.0 + alpha;
        let k = (1.0 + c) / 2.0 / a0;
        Biquad::new([k, -2.0 * k, k], -2.0 * c / a0, (1.0 - alpha) / a0)
    }

    fn low_pass(hz: f64, q: f64) -> Biquad {
        let (c, alpha) = Biquad::corner(hz, q);
        let a0 = 1.0 + alpha;
        let k = (1.0 - c) / 2.0 / a0;
        Biquad::new([k, 2.0 * k, k], -2.0 * c / a0, (1.0 - alpha) / a0)
    }

    fn notch(hz: f64, q: f64) -> Biquad {
        let w = TAU * hz / SAMPLE_RATE_HZ;
        let c = w.cos();
        let g = 1.0 / (1.0 + (w / (2.0 * q)).tan());
        Biquad::new([g, -2.0 * g * c, g], -2.0 * g * c, 2.0 * g - 1.0)
    }

    fn step(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z1;
        self.z1 = self.b[1] * x - self.a1 * y + self.z2;
        self.z2 = self.b[2] * x - self.a2 * y;
        y
    }

    /// Set the state to what a constant input `x` settles to, and return the
    /// constant output.
    fn reset_to(&mut self, x: f64) -> f64 {
        let y = x * (self.b[0] + self.b[1] + self.b[2]) / (1.0 + self.a1 + self.a2);
        self.z1 = y - self.b[0] * x;
        self.z2 = self.b[2] * x - self.a2 * y;
        y
    }
}

/// Filter sections applied one after another to a single channel.
#[derive(Debug, Clone)]
pub struct Chain {
    sections: Vec<Biquad>,
}

impl Chain {
    /// The chain for EEG: a 1 Hz high-pass, a fourth-order 45 Hz low-pass
    /// (two sections) and a notch at the mains frequency.
    pub fn eeg(mains: Mains) -> Chain {
        Chain {
            sections: vec![
                Biquad::high_pass(HIGH_PASS_HZ, FRAC_1_SQRT_2),
                Biquad::low_pass(LOW_PASS_HZ, LOW_PASS_Q[0]),
                Biquad::low_pass(LOW_PASS_HZ, LOW_PASS_Q[1]),
                Biquad::notch(mains.hz(), NOTCH_Q),
            ],
        }
    }

    /// Put the chain in the state it settles to when every input is `x0`.
    /// Call it with the first sample of a stream, and again with the first
    /// sample after a gap, so that the electrode offset (which can be tens
    /// of millivolts) does not ring through the filters.
    pub fn reset_to(&mut self, x0: f64) {
        let mut x = x0;
        for section in &mut self.sections {
            x = section.reset_to(x);
        }
    }

    /// Filter one sample.
    pub fn step(&mut self, x: f64) -> f64 {
        self.sections.iter_mut().fold(x, |v, s| s.step(v))
    }
}
