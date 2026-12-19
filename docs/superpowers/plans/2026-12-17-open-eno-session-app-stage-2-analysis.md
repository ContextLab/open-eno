# Session App Stage 2 (Signal-Analysis Module) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A pure-computation module in the library crate, behind cargo feature `analysis`, that turns four channels of microvolts at 250 Hz into one line of numbers a second: band power, the focus and calm indices, contact and usable signal, the baseline, the state, and the six sensor links.

**Architecture:** `src/analysis/` holds one file per responsibility (filter, spectrum, index, quality, state, links, pipeline). The small functions are pure and tested alone on signals with known answers; `pipeline::Analyzer` strings them together on the sample-index timeline and is tested on synthesized signals, on the committed recordings, and against values computed independently with numpy and scipy. No device, no app, no file writing.

**Tech Stack:** Rust 1.100; `rustfft` 6.4.1 (crates.io, checked 2026-12-17: newest stable, MIT OR Apache-2.0, minimum Rust 1.61); `serde` 1 (already a dependency); for the independent reference only, the repository's Python environment with numpy and scipy.

**Spec:** `docs/superpowers/specs/2026-12-17-open-eno-session-app-design.md`, sections 3, 6, 8 ("Sensor links"), 10, 12, 13 and 14. Stage 1's plan: `docs/superpowers/plans/2026-12-17-open-eno-session-app-stage-1.md`.

Not in this plan, each a later plan: head-model weights and area activity; the session engine and the saved-session files; sound; screens. The Python package does not gain analysis functions (spec section 2, non-goals).

**Added 2026-12-17, after Tasks 1 to 7 were built:** Task 9 (the app-style measure) and Task 10 (the project's own measure, revised). They follow the owner's decisions of that day, recorded in the spec's section 6: the app shows both measures, the app-style one first; the builder writes all of it, the state rule included. Nothing is renumbered. **Order of work: Tasks 1 to 7, then 9, then 10, then 8.** Task 8 runs last because its reference script, its committed numbers and its documentation page cover Tasks 9 and 10. Every expected value in Tasks 9 and 10 comes from a numpy and scipy prototype written from the rules in those tasks and run on 2026-12-17; the prototype is not in the repository.

## Global Constraints

- No stand-in or mock objects in tests. Inputs are the committed recordings in `tests/fixtures/` decoded by the real `Decoder`, and synthesized signals with known answers. A synthesized sine of known frequency and amplitude is a real input with a known answer.
- Never weaken a test to make it pass. Every expected value in this plan was computed with numpy and scipy from the rules written here, independently of any Rust. If the code disagrees, find out which of the code or the plan is wrong and say so in the report; never move a number, widen a tolerance, skip or delete a test.
- No network: the module opens no connection and no test does. (Fetching `rustfft` when the lock file changes is a build step on the developer's machine, not something the code does.)
- No file in the repository holds a user name, a home-directory path, an email address, a headset's Bluetooth address or a phone model.
- The module is pure computation: nothing in `src/analysis/` opens a device, reads or writes a file, starts a thread or reads the clock. It compiles only with feature `analysis`; without the feature the crate builds as it does today.
- The spec's numbers, verbatim: four channels at 250 Hz, in microvolts, order A2, A1, C4, C3; "2 s segments, Hann window, half overlap; band power from the last 10 s, updated once a second"; "theta 4 to 8 Hz, alpha 8 to 13 Hz, beta 13 to 30 Hz"; high-pass near 1 Hz, low-pass near 45 Hz, notch at the mains frequency, 60 Hz by default and 50 Hz as a setting, causal; baseline 60 s by default; "enter at one baseline standard deviation above the baseline median held for 5 s, leave below half a standard deviation for 5 s"; links from "40 s windows moved every 5 s, each needing at least 30 usable 2 s segments".
- The contact and amplitude thresholds are provisional (spec sections 6 and 13 item 3). They are conventions, not measurements, and every place they appear (code comments, the documentation page) says so.
- Wording: text says what was computed, never that a mental state was measured (spec section 6). The documentation page of Task 8 is listed in the report for the owner to read before anything is pushed.
- These keep passing: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test --all-features`, `cargo build` (no features), `uv run pytest`, `uv run ruff check .`, `uv run ruff format --check .`, `uv run --group docs mkdocs build --strict`. If a fix changes anything, run all of them again. Quick loop while working: `cargo test --features analysis`.
- Documentation is updated when behaviour it describes changes. Pages under `docs/` (outside `docs/superpowers/`) use only `bash`, `python` or `text` code fences, and every `python` fence there is run by `tests/python/test_docs_snippets.py`; this stage's page uses `text` and `bash` only. Markdown tables use the minimum separator `|-|-|`.
- Each test file of this stage begins with `#![cfg(feature = "analysis")]`.
- From Task 10 on, the state rule's numbers in the bullet that quotes the spec ("enter at one baseline standard deviation ... 5 s") are replaced by Task 10's, and the spec's section 6 says so. A test's assertion may change only where Task 9 or Task 10 names the test, the old value, the new value and the reason. An assertion on those fields that the task does not name is not changed by guesswork: stop and report it.
- Nothing from the vendor's app enters the repository: no code, no coefficient or other constant copied from it, no asset, no text of its screens. The app-style method is written in this project's own words and built from the standard designs named in Task 9; its filter coefficients are computed by this crate's code and checked against scipy. The documentation may say that the method was checked against the vendor's Android app. The two research reports under `local/` are not committed and no text is copied from them.

## Builder's calls

The design leaves these open (section 14) or is silent. Each was decided by the writer and may be changed by the owner.

|Choice|Decision|Reason|
|-|-|-|
|FFT crate|`rustfft` 6.4.1, used directly (not `realfft`)|Pure Rust, no build script, handles length 500; one dependency fewer than the wrapper|
|Window|Periodic Hann, `w[i] = 0.5 - 0.5 cos(2π i / 500)`|With it an on-bin sine of amplitude A sums to exactly A²/2, so the known-answer tests are exact|
|Band power|Sum of one-sided power over the bins with `lo <= f < hi`, 0.5 Hz apart; no detrending|Half-open edges count each bin once; the input is already high-passed|
|Filters|Butterworth high-pass order 2 at 1.0 Hz, Butterworth low-pass order 4 at 45.0 Hz, notch with Q 30 at the mains frequency, as biquads written in this crate; state started at the steady state for the first sample and restarted after every gap|Section 14 leaves the designs to the builder; no dependency; the fixtures' raw channels sit thousands of microvolts from zero and would otherwise ring for seconds|
|Index over two channels|Each index is computed per central channel and the two values are averaged|"Mean of the two central channels" read literally; the other reading (ratio of mean powers) gives different numbers|
|Smoothing|The "smoothed index" is the index from the 10 s band power; no further smoothing|A 10 s window moved by 1 s is already a 10 s smoother|
|Too little usable signal|Fewer than 5 of the 9 segments in the last 10 s|More than half the window|
|Baseline statistics|Median and sample standard deviation (n − 1) of the per-second values; needs at least 20 values and a spread above 1e-9|The spec names median and standard deviation and no counts|
|Baseline with poor signal|It stays open past 60 s until both indices have 20 values|Otherwise a session would be judged against a baseline of almost nothing|
|No reading and the rule|Offered to the owner's function as `None`; the default leaves the latch as it was|It is part of the rule|
|Contact features|Per sensor, on its own channel, per 2 s segment: level of the filtered signal, level at mains ± 1 Hz of the raw signal, change in mean between the segment's first and last half second|The spec's three features; simple enough to check by hand|
|Provisional thresholds|Table in Task 4|Conventions; the committed recordings cannot set them (see Task 7 Step 1, last test)|
|Links reference|None: the four channels as delivered, after the filters, not re-referenced|The owner's decision of 2026-12-17 (not the writer's), replacing the average reference; spec sections 6 and 8; see the note in Task 6|
|Links null|40 surrogates per window, each channel's segments shifted in a circle by its own count, any two counts at least 2 apart; the 95th percentile of the largest of the six; `SplitMix64` written in this crate, seeded per window|As in open-cognionics; a generator in the crate makes the saved numbers reproducible anywhere|
|Lost samples inside a chunk|`Chunk` does not say where inside it samples were lost, so `push_chunk` counts such a chunk's whole span as lost|Conservative; `push` takes exact sample indices for callers that have them|

Added with Tasks 9 and 10. Rows of the table above that these replace: "Index over two channels", "Smoothing" and "Baseline statistics" now read as Task 10 says.

|Choice|Decision|Reason|
|-|-|-|
|App-style band edges|Bin `k` of the 750-point spectrum is given the frequency reached by adding 250/750 to zero `k` times in `f64`; a band runs from the first bin at or above its lower edge up to, not including, the first bin at or above its upper edge. That gives theta bins 12 to 24, alpha 25 to 38, beta 39 to 90, gamma 91 to 134: the 8.0 Hz bin counts as theta and the 30.0 Hz bin as beta|The static analysis of the vendor's app could not settle the edge bins; an earlier, unverified reading of it listed exactly these bins, and this rounding rule reproduces that list, which exact arithmetic does not (it would give 12 to 23, 24 to 38, 39 to 89). Not confirmed by running the app. Changing it moves single values by up to 44 % and the two recordings' scores by 0 to 6 points (Task 9)|
|App-style gamma upper edge|45 Hz, one constant `GAMMA_UPPER_HZ`|The analysis could not settle 45 against 55 Hz. After the 45 Hz band-pass the choice moves no value of either recording by more than 0.01 %|
|App-style standard deviation|Divides by n − 1|Not settled by the analysis; it cannot change a relative power|
|App-style segments|All seven 3 s segments of a window are used|The vendor's segment rejection was judged to reject nothing; not confirmed|
|App-style and lost samples|A 10 s window holding a lost or non-finite sample gives no value|What the vendor's app does then is unknown|
|App-style and contact|The value is computed whatever the contact, as the vendor's method has no rejection, and saved with `app_clean`: whether all nine 2 s segments of the same 10 s were usable under Task 4's rule. A per-second label from it (`app_state`) is "no reading" unless `app_clean`|The owner's sessions stay comparable with the vendor's app, and this app shows nothing from a sensor that is off|
|App-style per-second label|`app_state` from the vendor's two levels (calm at or above 1.3, focus at or above 0.4), the session's kind deciding when both hold|The vendor's app shows no live label; the session app needs one per second for whichever measure is chosen|
|Own measure: bands|Beta for the index is 13 to 20 Hz; 30 to 45 Hz is kept as a muscle level|Whitham and others 2007; Goncharova and others 2003 (Task 10)|
|Own measure: transform|Focus is `ln(beta_low / (alpha + theta))`; calm is `ln(alpha / (theta + beta_low))`, the logit of alpha's share of 4 to 20 Hz power; each per central channel, then the mean of the two|Gasser and others 1982 for the logit of a relative power; the log of the ratio is the builder's extension of it|
|Own measure: smoothing|Still the 10 s window moved by 1 s; the baseline's median and standard deviation are taken from that same per-second series|The literature report asks for 8 to 10 s and for the spread to come from the series the rule tests|
|Own measure: muscle gate|A second whose 30 to 45 Hz level is above twice the baseline's median level has no z and leaves the latches as they were; such seconds are left out of the baseline; levels below 0.1 µV² count as 0.1|Twice is a convention, provisional. The floor keeps rounding dust in a signal with nothing above 30 Hz from tripping the gate; the smallest level in the committed recordings is 0.34 µV²|
|Own measure: baseline size|At least 45 values that pass the gate|A convention, provisional; 20 values of a 10 s window are about two independent ones|
|State rule numbers|On after 10 s in a row at or above +3.5 baseline SD; off after 5 s in a row below +2.0; a latch is dropped after more than 30 s in a row without a z|Chosen by simulation (Task 10). Provisional: no literature source gives such numbers, and they were not tried on a worn headset|
|Saved lines|`baseline` only on the line of the second it closes, `links` only on the line of the second they are computed|The reviewer measured 5.8 MB an hour with both repeated on every line (Task 10)|

## Review Focus

1. A recording that is poor throughout (the committed worn recording is one under the provisional thresholds): every second has no index and no state other than "no reading", nothing is filled in, nothing panics. Task 7.
2. Lost samples in mid-stream, a few or thirty seconds of them: exactly one line per second, the segments that touch the gap unusable, the numbers after it unchanged. Task 7.
3. A large electrode offset at the start or after a gap: no filter transient that trips the amplitude limit. Task 1.
4. A flat or all-zero channel: contact off, no index, and no NaN or infinity in any output. Tasks 4 and 7.
5. A baseline with too few usable seconds or no spread: no state, and never a z-score from a zero spread. Tasks 3 and 7.
6. A signal that never changes its statistics (an hour of noise): the own measure labels almost none of it. Task 10.
7. A headset lying on a desk, or worn with a sensor off: the app-style numbers are computed and saved, marked not clean, and give no label. Task 9.
8. A burst above 30 Hz (a clenched jaw) during the baseline or after it: it is not counted as focus, it does not enter the baseline, and it does not end a state that was on. Task 10.

---

### Task 1: Feature, shared types, derivations and filters

**Files:**
- Modify: `Cargo.toml` (dependency `rustfft = { version = "6.4.1", optional = true }`; feature `analysis = ["dep:rustfft"]` with a one-line comment; add `"scripts/"` to `exclude`), `Cargo.lock`, `src/lib.rs` (`#[cfg(feature = "analysis")] pub mod analysis;`), `tests/common/mod.rs` (`pub mod signals;`)
- Create: `src/analysis/mod.rs`, `src/analysis/filter.rs`, `tests/common/signals.rs`
- Test: `tests/analysis_filter.rs`

**Interfaces:**
- Produces (`analysis`): `pub const A2: usize = 0; A1 = 1; C4 = 2; C3 = 3;` `pub const SEGMENT_SAMPLES: usize = 500;` `pub const STEP_SAMPLES: usize = 250;` `pub struct BandValues<T> { pub theta: T, pub alpha: T, pub beta: T }` (derives `Debug, Clone, Copy, PartialEq, Serialize`); `pub type Bands = BandValues<f64>;` (power in µV²); `pub fn central(row: &[f64; 4]) -> [f64; 2]` = `[C4 − (A1 + A2)/2, C3 − (A1 + A2)/2]`; `pub fn average_reference(row: &[f64; 4]) -> [f64; 4]` (each channel minus the mean of the four).
- Produces (`analysis::filter`): `pub enum Mains { Hz60, Hz50 }` (`Default` is `Hz60`; `pub fn hz(self) -> f64`); `pub struct Chain` with `pub fn eeg(mains: Mains) -> Chain`, `pub fn reset_to(&mut self, x0: f64)`, `pub fn step(&mut self, x: f64) -> f64`.
- Produces (`tests/common/signals.rs`): `pub fn tone(parts: &[(f64, f64)], phase: f64, n: usize) -> Vec<f64>` (sum over `(hz, amplitude)` of `amplitude * sin(2π hz i / 250 + phase)`), `pub fn rows(a2: &[f64], a1: &[f64], c4: &[f64], c3: &[f64]) -> Vec<[f64; 4]>`, `pub fn rms(x: &[f64]) -> f64`, `pub fn worn() -> Vec<[f64; 4]>` (every sample of `worn_cues_40s.bin` through `Decoder`; 9996 rows, none lost).

- [ ] **Step 1: Write the failing tests** in `tests/analysis_filter.rs`:

```rust
fn gain(mains: Mains, hz: f64) -> f64 {
    let mut chain = Chain::eeg(mains);
    let x = tone(&[(hz, 20.0)], 0.0, 2000);
    chain.reset_to(x[0]);
    let y: Vec<f64> = x.iter().map(|&v| chain.step(v)).collect();
    rms(&y[1000..]) / rms(&x[1000..])
}

#[test]
fn gains_match_the_design() {
    for (hz, want) in [(1.0, 0.707107), (6.0, 0.999609), (10.0, 0.999926),
                       (20.0, 0.999528), (30.0, 0.988388), (45.0, 0.705723)] {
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
        assert!(raw_mean.abs() > 100.0 && mean.abs() < 10.0, "channel {ch}: {raw_mean} -> {mean}");
    }
}
```

- [ ] **Step 2: Run them.** `cargo test --features analysis --test analysis_filter`. Expected: FAIL (no module `analysis`).

- [ ] **Step 3: Implement.** `Chain::eeg` is four biquads applied in this order: high-pass (Q 0.70710678), low-pass (Q 0.54119610), low-pass (Q 1.30656296), notch. With `w = 2π f / 250`, `c = cos w`, `α = sin w / (2Q)`, each normalised by `a0 = 1 + α`:

```text
high-pass  b = [(1+c)/2, -(1+c), (1+c)/2] / a0     a1 = -2c / a0   a2 = (1-α) / a0
low-pass   b = [(1-c)/2,  (1-c), (1-c)/2] / a0     a1 = -2c / a0   a2 = (1-α) / a0
notch      β = tan(w / (2 * 30)), g = 1 / (1 + β)
           b = [g, -2gc, g]                         a1 = -2gc       a2 = 2g - 1
step       y = b0 x + z1;  z1 = b1 x - a1 y + z2;  z2 = b2 x - a2 y
reset_to   per section, in order: y = x (b0+b1+b2) / (1+a1+a2);  z1 = y - b0 x;  z2 = b2 x - a2 y;  x = y
```

- [ ] **Step 4: Run the tests.** Expected: PASS, 4 tests. Then `cargo build` with no features and `cargo package --list --allow-dirty`: no path beginning `scripts/`.

- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add Cargo.toml Cargo.lock src/lib.rs src/analysis tests/common tests/analysis_filter.rs
git commit -m "analysis: feature, reference-free derivations and causal filters"
```

### Task 2: Spectra and band power

**Files:**
- Create: `src/analysis/spectrum.rs`
- Modify: `src/analysis/mod.rs`
- Test: `tests/analysis_spectrum.rs`

**Interfaces:**
- Consumes: `Bands`, `SEGMENT_SAMPLES`; `tone`, `worn`.
- Produces: `pub use rustfft::num_complex::Complex;` `pub const BINS: usize = 251;` `pub const THETA: (f64, f64) = (4.0, 8.0); ALPHA = (8.0, 13.0); BETA = (13.0, 30.0);` `pub fn hann(n: usize) -> Vec<f64>`; `pub fn band_bins(band: (f64, f64)) -> std::ops::Range<usize>`; `pub struct SegmentFft` with `pub fn new() -> SegmentFft` and `pub fn coefficients(&self, segment: &[f64]) -> Vec<Complex<f64>>` (panics unless the length is 500; returns bins 0 to 250 of the unnormalised transform of window × segment); `pub fn bin_power(c: Complex<f64>) -> f64` = `2 |c|² / (500 × 187.5)` (187.5 is the sum of the squared window); `pub fn band_power(coefficients: &[Complex<f64>]) -> Bands`; `pub fn mean_bands(segments: &[Bands]) -> Option<Bands>` (`None` for an empty slice).

- [ ] **Step 1: Write the failing tests:**

```rust
fn bands(parts: &[(f64, f64)], phase: f64) -> Bands {
    band_power(&SegmentFft::new().coefficients(&tone(parts, phase, 500)))
}

#[test]
fn bins_are_half_open() {
    assert_eq!(band_bins(THETA), 8..16);
    assert_eq!(band_bins(ALPHA), 16..26);
    assert_eq!(band_bins(BETA), 26..60);
}

#[test]
fn a_10_hz_sine_of_20_microvolts_gives_200_in_alpha() {
    let b = bands(&[(10.0, 20.0)], 0.0);
    assert!((b.alpha - 200.0).abs() < 1e-9 && b.theta < 1e-9 && b.beta < 1e-9, "{b:?}");
}

#[test]
fn a_mixture_gives_each_band_its_own_power() {
    let b = bands(&[(6.0, 10.0), (10.0, 20.0), (20.0, 10.0)], 0.0);
    assert!((b.theta - 50.0).abs() < 1e-9 && (b.alpha - 200.0).abs() < 1e-9 && (b.beta - 50.0).abs() < 1e-9);
}

#[test]
fn a_tone_on_a_band_edge_is_split_one_sixth_to_five_sixths() {
    let b = bands(&[(13.0, 20.0)], 0.0);
    assert!((b.alpha - 33.333333).abs() < 1e-6 && (b.beta - 166.666667).abs() < 1e-6);
}

#[test]
fn a_tone_between_bins_keeps_its_power() {
    for phase in [0.0, 1.0] {
        let b = bands(&[(10.25, 20.0)], phase);
        assert!((b.alpha - 200.0).abs() < 0.01 && b.theta + b.beta < 0.01, "{b:?}");
    }
}

#[test]
fn power_over_all_bins_equals_the_windowed_signal_power_on_the_worn_recording() {
    let x: Vec<f64> = worn()[2000..2500].iter().map(|r| r[C3]).collect();
    let c = SegmentFft::new().coefficients(&x);
    let inner: f64 = c[1..250].iter().map(|&v| bin_power(v)).sum();
    let total = inner + (bin_power(c[0]) + bin_power(c[250])) / 2.0;
    let w = hann(500);
    let want = x.iter().zip(&w).map(|(v, w)| (v * w).powi(2)).sum::<f64>() / 187.5;
    assert!((total / want - 1.0).abs() < 1e-9);
}
```

Also `mean_bands(&[])` is `None`, and the mean of `{50, 200, 50}` and `{50, 50, 200}` is `{50, 125, 125}`.

- [ ] **Step 2: Run them.** `cargo test --features analysis --test analysis_spectrum`. Expected: FAIL (no `spectrum`).

- [ ] **Step 3: Implement.** `SegmentFft::new` plans the forward transform of length 500 once (`FftPlanner::<f64>::new().plan_fft_forward(500)`) and keeps the window. `rustfft` does not normalise; the 200 µV² test is what proves the scaling.

- [ ] **Step 4: Run the tests.** Expected: PASS, 7 tests.

- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add src/analysis tests/analysis_spectrum.rs
git commit -m "analysis: Hann-windowed 2 s spectra and theta, alpha, beta power"
```

### Task 3: Indices and baseline

**Files:**
- Create: `src/analysis/index.rs`
- Modify: `src/analysis/mod.rs`
- Test: `tests/analysis_index.rs`

**Interfaces:**
- Consumes: `Bands`.
- Produces: `pub fn focus_index(b: &Bands) -> Option<f64>` (beta / (alpha + theta)); `pub fn calm_index(b: &Bands) -> Option<f64>` (alpha / (theta + alpha + beta)); both `None` when the divisor is not above 0 or the result is not finite. `pub fn central_indices(c4: &Bands, c3: &Bands) -> Option<(f64, f64)>` (focus, calm: each the mean of the two channels' values; `None` if either channel has none). `pub const MIN_BASELINE_VALUES: usize = 20;` `pub struct BaselineStats { pub median: f64, pub sd: f64, pub n: usize }` (derives `Debug, Clone, Copy, PartialEq, Serialize`); `pub fn baseline_stats(values: &[f64]) -> Option<BaselineStats>`; `impl BaselineStats { pub fn z(&self, x: f64) -> f64 }` = `(x − median) / sd`.

- [ ] **Step 1: Write the failing tests.** Names and assertions:
  - `indices_of_known_powers`: for `{theta 50, alpha 200, beta 50}` focus is `0.2` and calm `0.666667`; for `{50, 50, 200}` focus is `2.0` and calm `0.166667` (all within 1e-6).
  - `two_channels_are_averaged_after_the_division`: `central_indices` of those two is focus `1.1`, calm `0.416667` (1e-6); and focus is not `0.714286`, the ratio of the mean powers (differs by more than 0.3).
  - `no_power_gives_no_index`: all-zero bands, and bands holding `f64::NAN`, give `None` from all three functions.
  - `baseline_of_known_values`: `1.0..=21.0` gives median `11.0`, sd `6.204837` (1e-6), n 21; `1.0..=20.0` gives median `10.5`, sd `5.916080`.
  - `too_few_values_or_no_spread_is_no_baseline`: 19 values give `None`; twenty values of `0.3` give `None`; nineteen of `0.3` and one of `0.3 + 1e-12` give `None`; a slice holding a NaN gives `None`.
  - `z_is_distance_in_baseline_sds`: median 0.2, sd 0.05: `z(0.25)` is `1.0`, `z(0.175)` is `-0.5` (1e-12).

- [ ] **Step 2: Run them.** `cargo test --features analysis --test analysis_index`. Expected: FAIL.

- [ ] **Step 3: Implement.** Median of an even count is the mean of the two middle values. The sd divides by n − 1 about the mean. `None` unless n ≥ 20, every value is finite and sd > 1e-9.

- [ ] **Step 4: Run the tests.** Expected: PASS, 6 tests.

- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add src/analysis tests/analysis_index.rs
git commit -m "analysis: focus and calm indices, per-session baseline statistics"
```

### Task 4: Contact and usable signal

**Files:**
- Create: `src/analysis/quality.rs`
- Modify: `src/analysis/mod.rs`
- Test: `tests/analysis_quality.rs`

**Interfaces:**
- Consumes: `SegmentFft`, `bin_power`, `Mains`, `Chain`, `tone`, `rms`.
- Produces: `pub enum Contact { Good, Weak, Off }` (derives `Debug, Clone, Copy, PartialEq, Eq, Serialize`, serialised in lower case); `pub struct ContactFeatures { pub level_uv: f64, pub mains_uv: f64, pub drift_uv: f64 }`; `pub struct Thresholds { pub amplitude_limit_uv: f64, pub weak_level_uv: f64, pub off_level_uv: f64, pub flat_level_uv: f64, pub weak_mains_uv: f64, pub off_mains_uv: f64, pub weak_drift_uv: f64, pub off_drift_uv: f64 }` (derives `Debug, Clone, Copy, PartialEq, Serialize`; `Default` is the table below); `pub fn contact_features(raw: &[f64], filtered: &[f64], mains: Mains, fft: &SegmentFft) -> ContactFeatures` (both slices one 500-sample segment of one sensor); `pub fn classify(f: &ContactFeatures, t: &Thresholds) -> Contact`; `pub fn segment_usable(contact: &[Contact; 4], peak_uv: f64, t: &Thresholds) -> bool`.

Features: `level_uv` is the root mean square of `filtered`. `mains_uv` is the square root of the sum of `bin_power` over the bins from mains − 1 Hz to mains + 1 Hz inclusive (five bins) of `raw` minus its mean. `drift_uv` is the absolute difference between the mean of the last 125 samples of `raw` and the mean of the first 125.

Provisional thresholds (conventions, not measurements):

|Field|Default|Meaning|
|-|-|-|
|`amplitude_limit_uv`|100.0|a segment with any filtered sample beyond this, in any derivation, is unusable|
|`weak_level_uv`, `off_level_uv`|60.0, 150.0|filtered level above these|
|`flat_level_uv`|0.05|filtered level below this is off (a dead channel)|
|`weak_mains_uv`, `off_mains_uv`|20.0, 100.0|mains level above these|
|`weak_drift_uv`, `off_drift_uv`|150.0, 600.0|drift above these|

`classify`: off if the level is below `flat_level_uv` or any feature is above its off value; otherwise weak if any feature is above its weak value; otherwise good. "Above" is strictly greater. `segment_usable`: no contact is off and `peak_uv <= amplitude_limit_uv`.

- [ ] **Step 1: Write the failing tests.** Names and assertions:
  - `mains_level_of_a_known_hum`: raw = 2000 + a 60 Hz sine of amplitude 100: `mains_uv` is `70.7107` (0.001) with `Mains::Hz60` and below `1e-6` with `Mains::Hz50`.
  - `drift_of_a_known_ramp`: raw rising 1.6 µV per sample (400 µV a second): `drift_uv` is `600.0` (1e-6).
  - `level_of_a_known_sine`: filtered = a 10 Hz sine of amplitude 20: `level_uv` is `14.142136` (1e-6).
  - `each_feature_alone_decides`: with level 20, mains 5, drift 50: good. Changing one feature at a time: level 60.0 good, 60.1 weak, 150.0 weak, 150.1 off, 0.04 off; mains 20.1 weak, 100.1 off; drift 150.1 weak, 600.1 off.
  - `a_flat_channel_is_off_and_finite`: raw and filtered all zero: features are all `0.0` (not NaN) and the class is off.
  - `usable_needs_no_off_contact_and_a_peak_within_the_limit`: `[Good, Weak, Good, Good]` with peak 100.0 is usable; with peak 100.1 not; `[Good, Good, Off, Good]` with peak 10.0 not.

- [ ] **Step 2: Run them.** `cargo test --features analysis --test analysis_quality`. Expected: FAIL.

- [ ] **Step 3: Implement** as described above. The doc comment on `Thresholds` says the values are provisional and why (spec section 13 item 3).

- [ ] **Step 4: Run the tests.** Expected: PASS, 6 tests.

- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add src/analysis tests/analysis_quality.rs
git commit -m "analysis: contact features and classes, usable-segment rule (provisional thresholds)"
```

### Task 5: The state rule (the owner writes the body)

The spec gives this rule's numbers and logic to the owner, "in one small, documented function". In this task the implementer writes everything around that function: the types, the signature, the doc comment, the tests. **The implementer does not write the body.** The body is left as a marked place for the owner. The implementer supplies the default body below only if the owner declines to write it, and says in the report which of the two happened.

**Files:**
- Create: `src/analysis/state.rs`
- Modify: `src/analysis/mod.rs`
- Test: `tests/analysis_state.rs`

**Interfaces:**
- Produces: `pub enum SessionKind { Focus, Meditation, RecordOnly }`; `pub enum State { Focused, Calm, Neither, NoReading }` (both derive `Debug, Clone, Copy, PartialEq, Eq, Serialize`, lower-case with underscores); `pub struct StateNumbers { pub enter_sd: f64, pub enter_hold_s: u32, pub leave_sd: f64, pub leave_hold_s: u32 }` (derives `Debug, Clone, Copy, PartialEq, Serialize`; `Default` is `1.0, 5, 0.5, 5`); `pub struct Latch { pub on: bool, pub run_s: u32 }` (derives `Debug, Clone, Copy, PartialEq, Eq, Default`); `pub fn step_latch(latch: Latch, z: Option<f64>, numbers: &StateNumbers) -> Latch`; `pub fn state_for(kind: SessionKind, reading: bool, focus_on: bool, calm_on: bool) -> Option<State>`.

`state_for` is the implementer's (its shape is fixed by the spec): `RecordOnly` gives `None`; otherwise no reading gives `Some(NoReading)`; both on gives `Focused` in a Focus session and `Calm` in a Meditation session; one on gives that one's state; neither gives `Neither`.

- [ ] **Step 1: Write the types, `state_for`, and the owner's function with this doc comment and this body, exactly:**

```rust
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
/// THE OWNER WRITES THIS BODY. The numbers and the logic are theirs to set
/// (design, section 6, "State"). About 5 to 10 lines.
pub fn step_latch(latch: Latch, z: Option<f64>, numbers: &StateNumbers) -> Latch {
    todo!("owner: write the state rule here")
}
```

- [ ] **Step 2: Write the tests** in `tests/analysis_state.rs`. They state the starting numbers; with the `todo!` body they fail. Helper: `fn run(start: Latch, zs: &[Option<f64>], n: &StateNumbers) -> Latch` folds `step_latch` over `zs`. `d` is `StateNumbers::default()`, `on` is `Latch { on: true, run_s: 0 }`.
  - `turns_on_at_the_fifth_second_at_or_above_one_sd`: from the default latch, four of `Some(1.0)` leave `on == false`; the fifth gives `on == true`.
  - `a_dip_restarts_the_count`: four of `Some(1.2)`, one `Some(0.9)`, four of `Some(1.2)`: still off; one more `Some(1.2)`: on.
  - `between_the_levels_nothing_changes`: from `on`, twenty of `Some(0.7)`: still on; from the default latch, twenty of `Some(0.7)`: still off.
  - `turns_off_at_the_fifth_second_below_half_an_sd`: from `on`, four of `Some(0.49)`: still on; the fifth: off.
  - `exactly_half_an_sd_is_not_below`: from `on`, ten of `Some(0.5)`: still on.
  - `a_second_with_no_reading_changes_nothing`: `Latch { on: false, run_s: 3 }` after `None` is unchanged; then two of `Some(1.0)`: on.
  - `the_numbers_come_from_the_argument`: with `StateNumbers { enter_sd: 2.0, enter_hold_s: 2, leave_sd: 0.5, leave_hold_s: 5 }`, ten of `Some(1.5)` leave it off and two of `Some(2.0)` turn it on.
  - `session_kind_decides_when_both_are_on` (for `state_for`, passes now): `(Focus, true, true, true)` is `Some(Focused)`; `(Meditation, true, true, true)` is `Some(Calm)`; `(Focus, true, false, true)` is `Some(Calm)`; `(Meditation, true, true, false)` is `Some(Focused)`; `(Focus, true, false, false)` is `Some(Neither)`; `(Focus, false, true, true)` is `Some(NoReading)`; `(RecordOnly, true, true, true)` and `(RecordOnly, false, false, false)` are `None`.

- [ ] **Step 3: Run them.** `cargo test --features analysis --test analysis_state`. Expected: `session_kind_decides_when_both_are_on` passes; the other seven fail at `todo!`.

- [ ] **Step 4: Commit the scaffold locally and hand over. Do not push.** This one commit is knowingly not clean: seven tests fail and the compiler warns that the function's arguments are unused. Do not silence either; Step 7 runs the checks once the body is in.

```bash
git add src/analysis tests/analysis_state.rs
git commit -m "analysis: state types and tests; the rule's body waits for the owner"
```

Stop this task and report: the file and line of `step_latch`, its doc comment, the seven failing tests and what each says. The question for the owner is: "Write the body of `step_latch` (about 5 to 10 lines), or say that the builder should supply the default." Task 6 does not use this function and may go ahead meanwhile. Task 7 does and must not start before the body exists.

- [ ] **Step 5: Put the body in.** If the owner wrote one, use it unchanged. If its logic differs from the starting rule, the owner's rule is the specification: ask them which of the seven tests should change and to what, and change only those, on their word. If the owner declined, supply this default:

```rust
    let Some(z) = z else { return latch };
    let crossing = if latch.on { z < numbers.leave_sd } else { z >= numbers.enter_sd };
    if !crossing {
        return Latch { on: latch.on, run_s: 0 };
    }
    let needed = if latch.on { numbers.leave_hold_s } else { numbers.enter_hold_s };
    if latch.run_s + 1 >= needed {
        Latch { on: !latch.on, run_s: 0 }
    } else {
        Latch { on: latch.on, run_s: latch.run_s + 1 }
    }
```

Keep the doc comment; replace its last paragraph with one line saying who wrote the body and on what date.

- [ ] **Step 6: Run the tests.** Expected: PASS, 8 tests.

- [ ] **Step 7: Run every check in Global Constraints, then commit.**

```bash
git add src/analysis tests/analysis_state.rs
git commit -m "analysis: the state rule's body"
```

### Task 6: Sensor links (dwPLI) and their null

**Files:**
- Create: `src/analysis/links.rs`
- Modify: `src/analysis/mod.rs`, `tests/common/signals.rs`
- Test: `tests/analysis_links.rs`

**Interfaces:**
- Consumes: `SegmentFft`, `Complex`, `band_bins`, `BandValues`, `tone`.
- Produces: `pub const PAIRS: [(usize, usize); 6] = [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)];` (in channel order: A2–A1, A2–C4, A2–C3, A1–C4, A1–C3, C4–C3); `pub const LINK_WINDOW_S: u64 = 40; LINK_STEP_S: u64 = 5; MIN_LINK_SEGMENTS: usize = 30; SURROGATES: usize = 40;` `pub type SegmentCoefficients = [Vec<Complex<f64>>; 4];` `pub struct SplitMix64` with `pub fn new(seed: u64) -> SplitMix64` and `pub fn next_u64(&mut self) -> u64`; `pub fn surrogate_shifts(rng: &mut SplitMix64, k: usize) -> [usize; 4]`; `pub fn dwpli(segments: &[SegmentCoefficients]) -> Option<BandValues<[f64; 6]>>`; `pub fn null_threshold(segments: &[SegmentCoefficients], seed: u64) -> Option<BandValues<f64>>`; `pub struct Links { pub window_end_s: u64, pub segments: usize, pub value: BandValues<[f64; 6]>, pub threshold: BandValues<f64>, pub drawn: BandValues<[bool; 6]> }` (derives `Debug, Clone, PartialEq, Serialize`); `pub fn links(window_end_s: u64, segments: &[SegmentCoefficients], seed: u64) -> Option<Links>`.
- Produces (`tests/common/signals.rs`): `pub fn gaussian(rng: &mut SplitMix64) -> f64` and `pub fn lagged_noise(seed: u64, n: usize) -> Vec<[f64; 4]>`, defined in Step 1.

The algorithm (Vinck and others 2011, <https://doi.org/10.1016/j.neuroimage.2011.01.055>, the debiased estimator, as open-cognionics computes it):

```text
for a pair (i, j), a bin f, and the K segments given, in order:
    I_k    = Im( X_i,k(f) * conj(X_j,k(f)) )
    num    = (sum I_k)^2 - sum I_k^2
    den    = (sum |I_k|)^2 - sum I_k^2
    d(f)   = num / den  if den > 1e-30, else 0
             (amended 2026-12-19 to match the code: d(f) is 0 in three cases, not
             one. Either channel's power in the bin, summed over the segments, is
             below 1e-18 of its summed power in bins 1 to 249; sum |I_k| is below
             1e-9 of the larger of the two channels' summed power in the bin; or
             den is not above 1e-30. See src/analysis/links.rs and docs/analysis.md.)
band value = mean of d(f) over the band's bins (band_bins)
dwpli: None if K < 30.

SplitMix64::next_u64:
    state += 0x9E3779B97F4A7C15 (wrapping); z = state
    z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9 (wrapping)
    z = (z ^ (z >> 27)) * 0x94D049BB133111EB (wrapping)
    return z ^ (z >> 31)

surrogate_shifts(rng, k): draw four values next_u64() % k, in channel order; if any two are
    closer than 2 around the circle of k (min(d, k - d) < 2), draw all four again.

null_threshold(segments, seed): None if K < 30. rng = SplitMix64::new(seed). 40 times:
    s = surrogate_shifts(rng, K); channel c of surrogate segment r is channel c of segment (r + s[c]) % K;
    take the largest of the six band values of dwpli on those. Per band, the threshold is the
    95th percentile of the 40 largest values (sorted, position 0.95 * 39, linear interpolation).

links(end, segments, seed): value = dwpli; threshold = null_threshold(segments, seed.wrapping_add(end));
    drawn = value > threshold, per band and pair. None if K < 30.
```

**Note on the reference, to carry into the documentation and the report.** The links are computed on the raw signals: the four channels as the headset delivers them, after the filters, with no re-referencing. The owner decided this on 2026-12-17; the design first said the four-channel average reference. Why, from the numpy prototype behind this plan: on the average reference the six values per segment have only three degrees of freedom (the imaginary cross-spectra of each sensor with the other three sum to zero), and a sensor whose signal is unrelated to the others still shows links. In the `lagged_noise` signal below, channel 2 is independent noise; after average referencing all three of its pairs stand above the null in alpha (`[true, true, false, true, true, true]` at second 40 of Task 7's links test), and on the raw signals only the two lagged pairs do (`[true, false, false, false, true, false]`). What the raw signals cost: their values depend on where the hardware reference is, which is unknown. A simulation with a head model (spec section 8, "Signals the links are computed on"; simulated, not measured on a headset) gave, for one lagged pair of sources under two sensors, the true link in 92 to 99 % of windows with 0.8 to 2.1 of the 5 other links drawn on the raw signals, depending on the reference site, against 99 % with 3.1 on the average reference; and 3.4 to 3.5 links of 6, none real, when a lagged source lies under the reference site itself. `lagged_noise` has no spreading of a source across sensors, so it shows neither effect. The functions here take whatever four signals they are given; the choice is made in one place in Task 7 (rule 3).

- [ ] **Step 1: Add the two signal helpers.** `gaussian`: `u1` and `u2` are two successive `(next_u64() >> 11) as f64 / 9007199254740992.0`; the value is `sqrt(-2 ln(1 - u1)) * cos(2π u2)`. `lagged_noise(seed, n)`: with one generator, fill `g[r][c]` for `r` in `0..n + 6` and `c` in `0..5`, row by row; then for `t` in `0..n` the row is `[g[t+6][0] + g[t+6][1], g[t][0] + g[t+6][2], g[t+6][3], g[t+6][0] + g[t+6][4]]`. Channels 0 and 3 share a source at zero lag, channel 1 has it 6 samples (24 ms) later, channel 2 is on its own.

- [ ] **Step 2: Write the failing tests.** Helper: `fn segments(x: &[[f64; 4]]) -> Vec<SegmentCoefficients>` cuts `x` into 500-sample segments every 250 samples and transforms each channel as given (no filter, no re-reference).
  - `splitmix_matches_its_published_values`: `SplitMix64::new(0)` gives `0xE220A8397B1DCDAF`, `0x6E789E6AA1B965F4`, `0x06C45D188009454F`.
  - `shifts_are_at_least_two_apart`: from `SplitMix64::new(7)` with k 39 the first two results are `[10, 6, 4, 33]` and `[3, 19, 33, 9]`; over 1000 draws every pair satisfies `min(d, 39 - d) >= 2`.
  - `the_generator_draws_the_documented_noise`: the first three `gaussian` values from seed 1 are `-0.034267321791851`, `-2.500067493369868`, `0.087722468314886` (1e-12).
  - `a_steady_quarter_cycle_lag_is_one_and_zero_lag_is_zero`: 40 s of four channels: `sin(2π 10 t)`, `sin(2π 10 t − π/2)`, `sin(2π 10 t)`, `sin(2π 6 t)` (39 segments). Alpha of pair (0, 1) is `0.3` (1e-9): three of the band's ten bins hold the tone and are exactly 1, the other seven hold nothing and are 0. Alpha of pairs (0, 2) and (0, 3) is `0.0` (1e-9).
  - `a_lagged_shared_source_stands_above_the_null_and_a_zero_lag_one_does_not`: `segments(&lagged_noise(1, 10000))` (39 segments). `dwpli` alpha is `[0.6995, -0.0252, -0.0060, -0.0225, 0.6899, 0.0034]`, theta `[0.4195, 0.0391, -0.0276, 0.0164, 0.5253, 0.0207]`, beta `[0.3562, -0.0030, 0.0228, -0.0093, 0.2559, 0.0089]` (each within 0.002). `null_threshold(.., 7)` is theta `0.0873`, alpha `0.0752`, beta `0.0314` (0.002). `links(40, .., 7)` (whose null is seeded with 7 + 40 = 47) has `window_end_s == 40`, `segments == 39`, thresholds theta `0.0816`, alpha `0.0762`, beta `0.0326` (0.002), and in every band `drawn == [true, false, false, false, true, false]`: the two lagged pairs and nothing else.
  - `fewer_than_thirty_segments_is_no_value`: the first 29 segments give `None` from `dwpli`, `null_threshold` and `links`; the first 30 give `Some`.
  - `silence_gives_zeros_not_nan`: 39 segments of all-zero channels: every value is `0.0`, every threshold `0.0`, nothing drawn.

- [ ] **Step 3: Run them.** `cargo test --features analysis --test analysis_links`. Expected: FAIL.

- [ ] **Step 4: Implement** from the block above.

- [ ] **Step 5: Run the tests.** Expected: PASS, 7 tests.

- [ ] **Step 6: Run every check in Global Constraints, then commit.**

```bash
git add src/analysis tests/common/signals.rs tests/analysis_links.rs
git commit -m "analysis: dwPLI between the six sensor pairs with a time-shift null"
```

### Task 7: The analyzer (one line a second)

**Files:**
- Create: `src/analysis/pipeline.rs`
- Modify: `src/analysis/mod.rs`, `tests/common/signals.rs`
- Test: `tests/analysis_pipeline.rs`

**Interfaces:**
- Consumes: everything Tasks 1 to 6 produce; `open_eno::chunk::{Chunk, Chunker}`, `open_eno::replay::Recording`, `common::damaged_capture`.
- Produces: `pub struct Config { pub kind: SessionKind, pub mains: Mains, pub baseline_seconds: u32, pub thresholds: Thresholds, pub numbers: StateNumbers, pub link_seed: u64 }` (derives `Debug, Clone, PartialEq, Serialize`) with `pub fn new(kind: SessionKind) -> Config` (60 Hz, 60 s, the default thresholds and numbers, seed 0).
- Produces: `pub struct BandPower { pub average_reference: [Bands; 4], pub central: [Bands; 2] }` (central order: C4, C3); `pub struct Baseline { pub focus: BaselineStats, pub calm: BaselineStats }`; `pub struct Metrics { pub second: u64, pub usable_fraction: f64, pub contact: Option<[Contact; 4]>, pub band_power: Option<BandPower>, pub focus: Option<f64>, pub calm: Option<f64>, pub in_baseline: bool, pub baseline: Option<Baseline>, pub focus_z: Option<f64>, pub calm_z: Option<f64>, pub state: Option<State>, pub links: Option<Links> }` (all derive `Debug, Clone, PartialEq, Serialize`).
- Produces: `pub enum AnalysisError { OutOfOrder { expected: u64, got: u64 } }` (derives `Debug, Clone, PartialEq, Eq`; `Display` and `std::error::Error` written by hand, as `src/error.rs` does; the message is `samples out of order: expected index {expected} or later, got {got}`).
- Produces: `pub struct Analyzer` with `pub fn new(config: Config) -> Analyzer`; `pub fn push(&mut self, first_sample: u64, rows: &[[f64; 4]]) -> Result<Vec<Metrics>, AnalysisError>` (`rows` are consecutive samples starting at index `first_sample`; indices skipped since the last call were lost); `pub fn push_chunk(&mut self, chunk: &Chunk) -> Result<Vec<Metrics>, AnalysisError>`; `pub fn push_recording(&mut self, recording: &Recording) -> Result<Vec<Metrics>, AnalysisError>`.
- Produces (`tests/common/signals.rs`): `pub fn steady(seconds: usize) -> Vec<[f64; 4]>` and `pub fn stepped() -> Vec<[f64; 4]>`, defined in Step 1.

The rules, on the sample-index timeline (indices count lost samples too):

1. Second `n` (from 1) is indices `250(n−1)` up to `250n`. It is complete once every index below `250n` has been given as a sample or skipped as lost. Exactly one `Metrics` per complete second, in order; a trailing part of a second gives none.
2. Each raw channel goes through its own `Chain::eeg(config.mains)`, `reset_to` the first sample at the start and after every gap.
3. Segment `k` (from 0) is indices `250k` up to `250k + 500`, complete at second `k + 2`. A segment holding a lost index is unusable and has no contact. Otherwise: contact per sensor from its raw and filtered channel; the peak is the largest absolute filtered value in the segment over the two `central` and four `average_reference` signals; usable by `segment_usable`. A usable segment keeps the band power of those six signals and, for the links, the coefficients of the four filtered channels as they are (not re-referenced; Task 6's note).
4. At second `n` the window is segments `n−10` to `n−2` that exist. `usable_fraction` is the usable ones divided by 9. With 5 or more: `band_power` is the mean over the usable segments, `focus` and `calm` come from `central_indices`. With fewer, or if `central_indices` gives `None`: all three are `None`.
5. `contact` is segment `n−2`'s, or `None` if that segment does not exist or holds a lost index.
6. Baseline: while it is open, each second's `focus` and `calm` that exist are collected, `in_baseline` is true and `state` is `None`. It closes at the first second `n >= baseline_seconds` at which `baseline_stats` of both collections is `Some`; that second carries `in_baseline: true` and the first `baseline: Some`. From the next second `in_baseline` is false, `focus_z` and `calm_z` are `z` of the indices (or `None`), each index's `Latch` is stepped with its z, and `state` is `state_for(kind, focus.is_some(), focus_latch.on, calm_latch.on)`.
7. Links: at each second `n >= 40` with `n % 5 == 0`, the usable segments among `n−40` to `n−2`, in order, go to `links(n, .., config.link_seed)`; the result, `Some` or `None`, replaces the one held. `Metrics.links` is the one held (before second 40, `None`).
8. `push` with `first_sample` below the next expected index returns `OutOfOrder` and changes nothing. `push_chunk`: `before = chunk.first_sample − next expected index` samples were lost before the chunk; if `chunk.lost > before`, samples were lost inside it at a place the chunk does not record, so the whole span `first_sample .. first_sample + rows + (lost − before)` is skipped as lost; otherwise it is `push(chunk.first_sample, &chunk.data)`. `push_recording` pushes the runs of `recording.data` between its `lost_runs`.

- [ ] **Step 1: Add the two signals, then write the failing tests.** `steady(seconds)`: A2 is a 2 Hz sine of amplitude 10, A1 a 3 Hz sine of amplitude 10 (both outside the bands), C4 is 6, 10 and 20 Hz at amplitudes 10, 10, 20, and C3 the same frequencies at 10, 20, 10. `stepped()`: 160 s; ears as in `steady`; C4 and C3 both 6 Hz at 10, 10 Hz at 20 and 20 Hz at an amplitude that depends on the second index `s = i / 250`: 30 for `60 <= s < 100`, 10 for `s >= 100`, otherwise 9 when `(s / 10)` is even and 11 when odd. `run(config, &rows)` pushes everything in one call.
  - `a_steady_signal_gives_its_known_indices` (`RecordOnly`, `steady(40)`): 40 lines, `second` 1 to 40; `usable_fraction` is `(n − 1) / 9` for n from 1 to 9 and `1.0` after; `focus` is `None` for seconds 1 to 5 and `Some` from 6; for every second from 12: focus `1.099453` and calm `0.416799` (each within 1e-4; these are 1.1 and 0.416667 moved by the filters' gains at 6, 10 and 20 Hz), `band_power.central[1].alpha` `199.970` and `central[0].beta` `199.811` (0.01), contact `[Good; 4]`; `state` and `links` are `None` in every line.
  - `how_the_samples_are_split_changes_nothing`: the same signal pushed 7 rows at a time gives lines equal (`==`) to one push.
  - `states_follow_the_rule` (`Focus`, `stepped()`): 160 lines; `state` is `None` and `in_baseline` true for seconds 1 to 60; `baseline` is `None` before second 60 and `Some` from it, with `focus.median` `0.201736` and `focus.sd` `0.026935` (1e-4); `Some(Neither)` for 61 to 64; `Some(Focused)` for 65 to 113; `Some(Neither)` for 114 to 160. With `Meditation` the states are the same (the calm index falls when beta rises, so only the focus latch is on). With `RecordOnly` every `state` is `None` and `focus_z` at second 70 is above 20.
  - `a_short_gap_costs_the_two_segments_it_touches` (`RecordOnly`, `steady(40)` pushed as `push(0, &x[..5000])` then `push(5010, &x[5010..])`): 40 lines; `usable_fraction` is `8/9` at second 21, `7/9` for 22 to 29, `8/9` at 30, `1.0` at 31; focus at second 22 is `1.099453` (1e-3).
  - `a_long_gap_is_no_reading_and_is_not_filled_in` (`Focus`, `stepped()` with indices 30000 up to 37500 not pushed): 160 lines; seconds 125 to 155 have `focus == None`, `band_power == None` and `state == Some(NoReading)`; seconds 121 to 124 and 156 to 160 have `Some(Neither)`; `contact` is `None` at second 130.
  - `a_late_start_keeps_the_baseline_open` (`Focus`, only `push(13750, &stepped()[13750..])`): 160 lines; seconds 1 to 55 have `usable_fraction == 0.0`; the first `focus` is at second 61; `in_baseline` is true and `state` is `None` through second 80; `baseline` is first `Some` at second 80; second 81 has `in_baseline == false` and `state == Some(Neither)`.
  - `a_dead_channel_gives_no_reading_and_no_nan` (`Focus`, `steady(80)` with C3 set to 0.0 throughout; and again with all four channels 0.0): no line has a `focus`; `contact` from second 2 has `Off` at index 3 (all four in the second case); `state` is `None` throughout (the baseline never closes); every `f64` in the lines, read back through `serde_json::to_value`, is finite.
  - `links_wait_forty_seconds_then_move_every_five` (`RecordOnly`, `link_seed: 7`, `lagged_noise(1, 15000)` with every value multiplied by 5.0): `links` is `None` for seconds 1 to 39; `window_end_s` is 40 for seconds 40 to 44, 45 for 45 to 49, and 60 at second 60; `segments == 39`. At second 40, alpha: value of pair 0 (the lagged pair A2–A1) is `0.702` (0.01) and drawn; value of pair 4 (the other lagged pair, A1–C3) is `0.689` (0.01) and drawn; value of pair 2 (the zero-lag pair A2–C3) is within 0.02 of 0 and not drawn; the alpha threshold is `0.0759` (0.002). At seconds 40 and 60, in every band, `drawn == [true, false, false, false, true, false]`: the two lagged pairs and nothing else, and no pair of the unrelated channel. (These are the raw-signal values, from a numpy and scipy prototype of this exact signal through Task 1's filters: `0.7018`, `0.6887`, `-0.0056`. They pin that the links are not average-referenced: on the average reference pair 0 would be `0.292` and `drawn.alpha` would be `[true, true, false, true, true, true]`; see Task 6's note.)
  - `the_worn_recording_has_no_usable_second_under_the_provisional_thresholds` (`Focus`, `worn()` in one push): 39 lines; no line has a `focus`, a `band_power`, a `state` or `links`; `usable_fraction` is `0.0` in all; `contact` from second 2 has `Off` at index 0 (A2) in every line.
  - `a_real_damaged_stream_goes_through_by_chunks`: `damaged_capture()` through `Chunker::new(25)` (`push` once, then `finish`), each chunk to `push_chunk` with the default thresholds: no error; the lines number `(last chunk's first_sample + its rows) / 250`, rounded down; `second` runs 1, 2, 3, ... with none missing.
  - `samples_must_not_go_backwards`: after `push(0, &x[..500])`, `push(499, &x[..10])` is `Err(OutOfOrder { expected: 500, got: 499 })` and a following `push(500, &x[500..750])` gives the line for second 3.
  - `a_recording_is_pushed_run_by_run`: a `Recording` built from `steady(40)` with rows 5000 to 5009 removed and `lost_runs: vec![(5000, 10)]` (its `meta` from a `RecordingWriter` closed on a `TempDir`, as `tests/replay.rs` makes one) gives lines equal to the short-gap test's.

- [ ] **Step 2: Run them.** `cargo test --features analysis --test analysis_pipeline`. Expected: FAIL.

- [ ] **Step 3: Implement `Analyzer`** by rules 1 to 8. Keep at most the last 39 segments.

- [ ] **Step 4: Run the tests.** Expected: PASS, 12 tests. A wrong second or value here means the code or this plan is wrong; find which and report it.

- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add src/analysis tests/common/signals.rs tests/analysis_pipeline.rs
git commit -m "analysis: per-second analyzer with baseline, state, gaps and links"
```

### Task 8: Independent reference in Python, and the documentation

**This task runs last, after Tasks 9 and 10** (they follow it in this file because nothing is renumbered). Where a line below speaks of Task 7's rules, the indices or the state rule, it means them as Tasks 9 and 10 leave them. The additions those two tasks make to this one are marked "(9)" and "(10)".

**Files:**
- Create: `examples/bin_to_recording.rs`, `scripts/analysis/reference.py`, `tests/fixtures/analysis/worn_cues_40s.json`, `tests/fixtures/analysis/desk_6min.json`, `tests/analysis_reference.rs`, `tests/python/test_analysis_reference.py`, `docs/analysis.md`
- Modify: `pyproject.toml` and `uv.lock` (add `scipy` to the `dev` group; it is installed today only because `mne` needs it), `mkdocs.yml` (nav entry `Analysis: analysis.md`), `tests/fixtures/README.md` (the two new files and how they are made), `README.md` (one factual line), `docs/superpowers/specs/2026-12-17-open-eno-session-app-design.md` (section 13 item 3: add what Task 7's worn-recording test found)

**Interfaces:**
- Consumes: `Analyzer`, `Config`, `Thresholds`, `Metrics`; `open_eno.read_recording` (Python).
- Produces: `cargo run --example bin_to_recording -- <capture.bin> <folder>` writes a recording folder from raw captured bytes with `RecordingWriter` (label `None`, start time `0.0`, bytes written 400 at a time each `0.1` s later); it needs no feature.
- Produces: `uv run python scripts/analysis/reference.py <recording folder> <out.json>` and, for the test, `reference.compute(folder: Path) -> dict`.
- The JSON, per fixture: `{"samples": int, "gated": {"seconds": [...]}, "ungated": {"seconds": [...], "links": [...]}}`. A `gated` second is `{"second", "usable_segments", "contact"}` (`contact` is `null` or four of `"good"`, `"weak"`, `"off"`). An `ungated` second is `{"second", "usable_segments", "focus", "calm"}` and, for the worn recording only, `"central"` (two lists of theta, alpha, beta) and `"average_reference"` (four such lists). A link entry is `{"window_end_s", "segments", "value": {"theta": [6], "alpha": [6], "beta": [6]}, "threshold": {"theta", "alpha", "beta"}}`. "Gated" is the default thresholds; "ungated" is every threshold at infinity and `flat_level_uv` at 0.0, so that the arithmetic is compared on real data that the provisional thresholds would reject. Both use 60 Hz, `RecordOnly`, seed 0.
- (9) Every `gated` second also has `"app"`: `null`, or `{"theta", "alpha", "beta", "gamma", "calm", "focus"}` (`calm` and `focus` may be `null`), and `"app_clean"`. The top level gains `"app_score": {"calm": int or null, "focus": int or null}`.
- (10) Every `ungated` second also has `"muscle"`, `"focus_z"` and `"calm_z"` (`null` where there is none); `"focus"` and `"calm"` are Task 10's. `ungated` gains `"baseline": null or {"second", "focus": {"median", "sd", "n"}, "calm": {...}, "muscle_median"}`. The muscle gate is part of the state rule's numbers, not of `Thresholds`, so it applies in the ungated run too. In the prototype the desk recording's baseline closes at second 86 in the ungated run (at second 60 only 32 of its 55 values pass the gate) and 48 later seconds are gated; the worn recording is 39 s long and has no baseline.

- [ ] **Step 1: Write the example and the reference script.** The script must be independent of the Rust: it reads the folder with `open_eno.read_recording`, designs the filters with `scipy.signal.butter(..., output="sos")` and `scipy.signal.iirnotch`, filters each run between gaps with `scipy.signal.sosfilt` started from `scipy.signal.sosfilt_zi` times the run's first sample, takes spectra with `numpy.fft.rfft` and `scipy.signal.get_window("hann", 500)`, and uses `numpy.median`, `numpy.std(ddof=1)` and `numpy.percentile`. It copies no coefficient and no intermediate value from the Rust. The one thing it restates is `SplitMix64` and the shift rule, which define the surrogates. It follows Task 7's rules 1 to 7 and Task 4's and Task 6's definitions. (9) For the app-style values it designs the filter with `scipy.signal.butter(12, [0.5, 45], "bandpass", fs=250, output="sos")`, applies it with `scipy.signal.sosfilt` from zero state, reverses, applies it again and reverses (not `sosfiltfilt`, which pads the ends), and follows Task 9's `shares` and `second` blocks with `numpy.fft.rfft`; the frequency axis is built by repeated addition as Task 9 says. (10) It follows Task 10's rules 4, 6 and 7 for the indices, the muscle level, the baseline and the z values.

- [ ] **Step 2: Make the two JSON files.** Run the example on `tests/fixtures/worn_cues_40s.bin` and `tests/fixtures/desk_6min.bin` into folders under the system temporary directory, run the script on each, delete the folders. Read the output: the worn file has 39 seconds, no links and, gated, `usable_segments` 0 throughout; the desk file has links from second 40 every 5 s. (9) The worn file has 30 app-style values (seconds 10 to 39), `app_clean` false throughout and `app_score` calm 73, focus 57; the desk file has 365 values (seconds 10 to 374), `app_clean` false throughout and `app_score` calm 99, focus 43. These four scores are the prototype's; a different number here is a finding to report, not a file to edit.

- [ ] **Step 3: Write the failing tests.**
  - `tests/analysis_reference.rs`, one test per fixture (`the_worn_recording_matches_the_python_reference`, `the_desk_recording_matches_the_python_reference`): decode the fixture with `Decoder`, feed samples and losses to `Analyzer::push` by their indices, once with each configuration. Assert the same number of lines as the JSON; `usable_segments == round(usable_fraction * 9)`; contact classes equal; `focus`, `calm` and every band power `null` exactly where the Rust has `None` and otherwise within 1e-6 relative; at seconds 40, 45, ... the link values and thresholds within 1e-6 absolute and `segments` equal. (9) `app` is `null` exactly where the Rust has `None`; its six numbers agree within 1e-3 relative; `app_clean` and the two scores are equal. The wider tolerance is measured, not chosen for convenience: the order-24 filter has poles next to the unit circle, and two correct implementations of it (sections in a different order) differ by up to 1.7e-5 relative on the worn recording. (10) `muscle`, `focus_z`, `calm_z` and the baseline's five numbers agree within 1e-6 relative, `n` and `second` are equal.
  - `tests/python/test_analysis_reference.py`, `test_committed_reference_is_what_the_script_computes` (both fixtures): build the folder in `tmp_path` with `cargo run --quiet --example bin_to_recording`, call `reference.compute`, compare with the committed JSON (numbers within 1e-7 relative or 1e-9 absolute, everything else equal). This keeps the committed files from drifting from the script.

- [ ] **Step 4: Run them.** `cargo test --features analysis --test analysis_reference` and `uv run pytest tests/python/test_analysis_reference.py`. Expected: PASS, 2 and 2. If the Rust and the Python disagree, the JSON is never edited by hand: find the cause, fix the one that departs from this plan, regenerate with the script.

- [ ] **Step 5: Write `docs/analysis.md`.** What the module computes and from what, in the order of Task 7's rules, with every number: the filters, the segments and bands, the two derivations, the two indices with their formulas and the Pope, Bogart and Bartolome reference (<https://doi.org/10.1016/0301-0511(95)05116-3>), usable signal, the contact features and the provisional thresholds table (marked provisional, with the reason), the baseline, the state rule with its numbers and who wrote its body, the links with the Vinck reference, the null, and Task 6's note on the reference: that the links use neither derivation but the filtered channels as delivered, by the owner's decision of 2026-12-17, with the simulated numbers from spec section 8 (said to be simulated, not measured on a headset) and the statement that the reference position is unknown. A section "What has and has not been checked": the known-answer tests, the comparison with numpy and scipy, and the plain statement that under the provisional thresholds the committed worn recording has no usable segment (the per-sensor counts from the gated JSON), so no index from a worn headset has been looked at. Say that the functions are Rust only (feature `analysis`) and are not in the Python package. Say what is computed; do not say that focus or calm was measured. `text` and `bash` fences only. Check both links by opening them.

  The page describes **both measures**, the app-style one first, each as arithmetic on the four signals.

  (9) *The app-style scores*: every step of Task 9's two `text` blocks with its numbers; the two ratios and their levels 1.3 and 0.4; the score as the rounded percentage of seconds at or above the level; the cut points 70 and 40; `app_clean` and why a value is saved but not shown when it is false. State plainly: that the method was checked against the vendor's Android app, and that this crate's implementation was written from that description and from the standard Butterworth design, with no code or constant taken from the app; that no output of this code has been compared with a score the vendor's app showed for the same session; the builder's calls of Task 9 (edge bins with the size of their effect, the 45 Hz edge, n − 1, lost samples); that the levels 1.3 and 0.4 have no derivation known to this project; and what the method gives for signals that are not from a head, with Task 9's numbers: an hour of white noise scores focus 100 and calm 0 whatever its level, and the committed recording of the headset lying on a desk scores calm 99 and focus 43.

  (10) *The baseline-relative measure*: the two formulas, the 13 to 20 Hz band and why, the muscle gate and its floor, the baseline (which seconds enter it, how many are needed), the z values, the state rule with its numbers and Task 10's simulation table, each number marked provisional. Say that the two indices are built from the same three band powers and are therefore not independent: more theta lowers both, more alpha raises calm and lowers focus, more 13 to 20 Hz power raises focus and lowers calm. Give the two worked examples of `src/analysis/index.rs` (theta falling moves both up together; alpha rising moves them apart). (Corrected 2026-12-19: this sentence used to say that they move against each other by arithmetic and that both being on is rare, which is false for a change in theta.) Call the calm index what it is, relative alpha, and say that alpha rises with closed eyes and with stillness.

  *Sources*, each with its DOI, each used only for what is quoted of it in the literature report (the report itself is not committed; cite the papers, not the report):

  |Used for|Source|
  |-|-|
  |beta / (alpha + theta) as an index of engagement|Pope, Bogart and Bartolome 1995, <https://doi.org/10.1016/0301-0511(95)05116-3>|
  |comparison with a baseline level|Freeman, Mikulka, Prinzel and Scerbo 1999, <https://doi.org/10.1016/s0301-0511(99)00002-2>|
  |muscle activity above 20 Hz|Whitham and others 2007, <https://doi.org/10.1016/j.clinph.2007.04.027>|
  |muscle activity in the beta band, also near the vertex|Goncharova, McFarland, Vaughan and Wolpaw 2003, <https://doi.org/10.1016/s1388-2457(03)00093-2>|
  |the logit of a relative power before statistics|Gasser, Bächer and Möcks 1982, <https://doi.org/10.1016/0013-4694(82)90112-2>|
  |alpha level and arousal; eyes open against eyes closed|Barry, Clarke, Johnstone, Magee and Rushby 2007, <https://doi.org/10.1016/j.clinph.2007.07.028>|
  |central alpha and beta fall with movement; thresholds set per person against a baseline|Enriquez-Geppert, Huster and Herrmann 2017, <https://doi.org/10.3389/fnhum.2017.00051>|
  |a dry headphone with sensors at C3, C4, A1 and A2 (another product, referenced to Cz) showed no eyes-closed alpha effect at its central site|Mikhaylov and others 2024, <https://doi.org/10.3390/s24248108>|
  |dwPLI|Vinck and others 2011, <https://doi.org/10.1016/j.neuroimage.2011.01.055>|

  All nine DOIs answered at doi.org with a redirect to the publisher on 2026-12-17 (asked with a generic client name and nothing else). That shows each DOI exists; open each one again when writing the page and check that the page it leads to is the paper named. The quotations in the literature report are from abstracts for all but the two open-access papers (Enriquez-Geppert; Mikhaylov), so the page claims no more of a paper than the row above.

  *Not verified on the headset*, as a list on the page: where the headset's reference is; whether its central sensors show any alpha change between open and closed eyes (the one published test of such a headphone, a different product, found none at the central site); every threshold on the page (contact, amplitude, the muscle factor and floor, the state rule's numbers, the baseline's 45 values); what size of change in a worn recording the state rule responds to (the simulation's numbers are for a sine added to white noise); the app-style edge bins; and that under the provisional thresholds no worn second has been usable, so neither measure has been looked at on a head.

  *Wording shown to users* is not settled here. The page carries, under a heading "Draft wording, not approved", these three sentences and nothing stronger, for the owner to change or approve: "Calm score 73: in 73 % of the seconds, the alpha-to-beta ratio was at or above 1.3." "Focused (rule): the 13 to 20 Hz index has stayed well above this session's first minute." "These are numbers computed from four sensors. They are not a measurement of how calm or focused you were."

- [ ] **Step 6: Update the other documents** listed under Files. In the design, section 13 item 3 gains two sentences with the measured counts; nothing else in the design changes.

- [ ] **Step 7: Run every check in Global Constraints (including `mkdocs build --strict` and the full `uv run pytest`), then commit.**

```bash
git add examples/bin_to_recording.rs scripts/analysis tests/fixtures tests/analysis_reference.rs tests/python/test_analysis_reference.py docs/analysis.md mkdocs.yml pyproject.toml uv.lock README.md docs/superpowers/specs/2026-12-17-open-eno-session-app-design.md
git commit -m "analysis: compared with an independent numpy and scipy reference; documented"
```

- [ ] **Step 8: Report.** List: whether the owner or the builder wrote the state rule's body; every builder's call above; the worn-recording finding with its counts; the links-reference note of Task 6 (raw signals, and what stays unknown); `docs/analysis.md` as a page for the owner to read before it is pushed; any expected value in this plan that turned out wrong, with what the code gives and why. (9, 10) Also: the builder's calls added with Tasks 9 and 10; the three draft sentences of user-facing wording, as waiting for the owner; the list "Not verified on the headset"; and for each DOI, that it was opened and what it led to.

### Task 9: The app-style measure

Runs after Task 7 and before Task 10. The owner's decision of 2026-12-17: the app's default scores are computed by the method of the vendor's app, so that the owner's sessions can be compared with it. The method below is this project's own description of that method; where the description had a gap the choice is in "Builder's calls" and in one constant or one function here. The numbers are ratios of band powers and a count of seconds. The method has no baseline, no smoothing beyond its 10 s window, and no rejection of anything.

**Files:**
- Create: `src/analysis/appstyle.rs`
- Modify: `src/analysis/mod.rs` (`pub mod appstyle;`), `src/analysis/pipeline.rs`, `tests/common/signals.rs`
- Test: `tests/analysis_appstyle.rs`

**Interfaces:**
- Consumes: `Complex`; `State`, `SessionKind`, `state_for`; `Analyzer`, `Config`, `Metrics`; `tone`, `rows`, `gaussian`, `SplitMix64`, `worn`, `fixture`.
- Produces (`analysis::appstyle`): `pub const WINDOW_SAMPLES: usize = 2500; TRIM_SAMPLES: usize = 125; FFT_SAMPLES: usize = 750; FFT_STEP_SAMPLES: usize = 250; SECTIONS: usize = 12;` `pub const PASS_BAND_HZ: (f64, f64) = (0.5, 45.0);` `pub const GAMMA_UPPER_HZ: f64 = 45.0;` `pub const CALM_LEVEL: f64 = 1.3; FOCUS_LEVEL: f64 = 0.4;`
- `pub struct Section { pub gain: f64, pub a1: f64, pub a2: f64 }` (derives `Debug, Clone, Copy, PartialEq`); `pub fn band_pass() -> [Section; 12]`; `pub fn forward_backward(sections: &[Section; 12], x: &[f64]) -> Vec<f64>`; `pub fn band_bins(lo_hz: f64, hi_hz: f64) -> std::ops::Range<usize>`.
- `pub struct Shares { pub theta: f64, pub alpha: f64, pub beta: f64, pub gamma: f64 }` (derives `Debug, Clone, Copy, PartialEq`); `pub struct AppValues { pub theta: f64, pub alpha: f64, pub beta: f64, pub gamma: f64, pub calm: Option<f64>, pub focus: Option<f64> }` (the derives `Metrics` has); `pub struct AppStyle` with `pub fn new() -> AppStyle` (designs the filter and plans the 750-point transform once), `pub fn shares(&self, derivation: &[f64]) -> Option<Shares>`, `pub fn second(&self, window: &[[f64; 4]]) -> Option<AppValues>`.
- `pub fn score(values: &[Option<f64>], level: f64) -> Option<u8>`; `pub enum Zone { Above, In, Below }` (derives `Debug, Clone, Copy, PartialEq, Eq, Serialize`, lower case); `pub fn zone(score: u8) -> Zone` (`Above` from 70, `In` from 40, else `Below`).
- Produces (`pipeline`): `Metrics` gains, after `band_power`: `pub app: Option<AppValues>`, `pub app_clean: bool`, `pub app_state: Option<State>`.
- Produces (`tests/common/signals.rs`): `pub fn white_noise(seed: u64, n: usize) -> Vec<[f64; 4]>` (one `SplitMix64::new(seed)`; row by row, channel by channel, `5.0 * gaussian(&mut rng)`: four independent channels of standard deviation 5 µV); `pub fn app_tones(seconds: usize) -> Vec<[f64; 4]>` (A2: 2 Hz at amplitude 10; A1: 2, 6, 10 Hz at 10, 10, 20; C4: 2, 10, 20 Hz at 10, 10, 20; C3: 2, 6, 20, 35 Hz at 10, 10, 10, 10; phase 0); `pub fn desk() -> Vec<[f64; 4]>` (every sample of `desk_6min.bin` through `Decoder`, as `worn` does: 93620 rows, none lost).

The method:

```text
band_pass():   fs = 250, N = 12, (f1, f2) = PASS_BAND_HZ.  The Butterworth band-pass of order N
               (24 poles, 12 second-order sections) by the bilinear transform with pre-warped edges;
               the same design as scipy.signal.butter(12, [0.5, 45], "bandpass", fs=250, output="sos").
    w1 = 2 fs tan(pi f1 / fs);  w2 = 2 fs tan(pi f2 / fs);  bw = w2 - w1;  w0sq = w1 w2
    for k in 0..6:   p = exp(i pi (2k + N + 1) / (2N))        (the low-pass poles with Im > 0)
        h = bw p / 2;  r = sqrt(h h - w0sq)                    (complex square root)
        for s in [h + r, h - r]:   z = (2 fs + s) / (2 fs - s);   a1 = -2 Re z;   a2 = |z|^2
    the 12 sections in ascending order of the angle of z
    one section:   y[n] = gain (x[n] - x[n-2]) - a1 y[n-1] - a2 y[n-2]
    gain, the same in all 12:  (1 / prod |(1 - e^(-2iw)) / (1 + a1 e^(-iw) + a2 e^(-2iw))|) ^ (1/12)
               at w = 2 atan(sqrt(tan(pi f1 / fs) tan(pi f2 / fs)))   (5.018 Hz, where the design's gain is 1)

forward_backward(x):  the 12 sections over x, every state starting at zero; reverse the result;
               the 12 sections again from zero; reverse.  Same length as x.  No padding.

shares(x), x one derivation, 2500 samples:
    y = forward_backward(x)[125 .. 2375]                       (2250 samples)
    y = (y - mean(y)) / sd(y)       sd divides by n - 1; None unless sd is finite and above 0
    for start in 0, 250, .., 1500 (seven segments of 750):
        s = segment - its own mean;   s[i] *= 0.54 - 0.46 cos(2 pi i / 749)
        P[k] += (2 |FFT(s)[k]| / 750)^2     for k in 0 ..= 375  (transform not normalised)
    P /= 7
    theta = sum of P over band_bins(4, 8); alpha over (8, 13); beta over (13, 30); gamma over (30, GAMMA_UPPER_HZ)
    each share = band / (theta + alpha + beta + gamma); None unless that sum is finite and above 0

band_bins(lo, hi):  f[0] = 0.0;  f[k] = f[k-1] + 250.0 / 750.0   (f64, one addition per bin, not k times the step)
    from the first k with f[k] >= lo up to, not including, the first k with f[k] >= hi

second(window):  None unless there are exactly 2500 rows and every value is finite.
    derivations A1 - A2, C4 - A2, C3 - A2;  None if shares of any of the three is None
    theta, alpha, beta, gamma = the mean of the three derivations' shares
    calm = alpha / beta;  focus = beta / theta;  each None unless finite

score(values, level):  over the values that are Some and finite: round(100 * (count >= level) / count),
    halves upwards; None if there is no such value.
```

Dividing by the standard deviation and the factor `(2/750)^2` do not change a share; they are kept so that `P` is what the description says it is. The mean of the three derivations is taken after the division, per derivation.

The analyzer, rule 9 (after Task 7's rules 1 to 8): it keeps the last 2500 raw rows (not filtered). At second `n`, `app` is `AppStyle::second` of the rows with indices `250(n-10)` up to `250n` when `n >= 10`, every one of those indices was given and none was lost; otherwise `None`. `app_clean` is true when `app` is `Some` and segments `n-10` to `n-2` are all usable (Task 7, rule 3): the same 10 s. `app_state` is `None` in a `RecordOnly` session; otherwise `Some(NoReading)` unless `app_clean`; otherwise `state_for(kind, true, focus >= FOCUS_LEVEL, calm >= CALM_LEVEL)`, a missing ratio counting as below. Nothing else in the line changes.

Two scores can be formed with `score` from a session's lines: over every second's value, which is what the vendor's method counts, and over the seconds with `app_clean` only. Which of them a screen shows belongs to the screens plan. The rule set here (builder's call, in the spec's section 6): a live value or label is shown only from a clean second, and a score over every second is never shown without the number of seconds that were not clean.

- [ ] **Step 1: Add the three signals, then write the failing tests** in `tests/analysis_appstyle.rs`. Tolerances are absolute unless said. Helper: `fn response(sections: &[Section; 12], hz: f64) -> f64`, the magnitude at `w = 2 pi hz / 250` of the product of `gain (1 - e^(-2iw)) / (1 + a1 e^(-iw) + a2 e^(-2iw))`.
  - `the_filter_is_the_butterworth_design`: `band_pass()` has, in order, these `(a1, a2)`, each within 1e-12 (values of `scipy.signal.butter` as above, sections sorted by pole angle), every `gain` is `0.426301740699` (1e-10), and the product of the twelve gains is `3.602510637152e-5` (relative 1e-9):

    ```text
    (-1.9747492317801, 0.9749114742403)   (-1.9765653376425, 0.9767268380748)
    (-1.9800036971737, 0.9801639776847)   (-1.9847408574464, 0.9848998517326)
    (-1.9904050038313, 0.9905630563188)   (-1.9966292674469, 0.9967870277393)
    (-0.4678313524815, 0.0587172328821)   (-0.4812316826220, 0.0945339333938)
    (-0.5102456343749, 0.1705532901248)   (-0.5598082536777, 0.2968704995400)
    (-0.6389214218509, 0.4925357086704)   (-0.7636524003257, 0.7924218680115)
    ```

    `response` is `0.000223176397` at 0.25 Hz, `0.707106781` at 0.5 Hz and at 45 Hz, `1.0` at 10 Hz, `0.999995864` at 30 Hz, `0.008503011` at 60 Hz (each 1e-8).
  - `forward_backward_of_an_impulse`: 2500 zeros with `x[1250] = 1.0`: the result has 2500 values; index 1250 is `0.356241507`, index 125 is `-0.000172477`, index 2374 is `0.000227483` (each 1e-6; a second correct implementation differed from scipy by 7e-8 here).
  - `band_edges_follow_the_added_up_axis`: `band_bins(4.0, 8.0) == 12..25`, `(8.0, 13.0) == 25..39`, `(13.0, 30.0) == 39..91`, `(30.0, GAMMA_UPPER_HZ) == 91..135`, `(30.0, 55.0) == 91..165`.
  - `tones_give_their_shares`: `AppStyle::new().second(&app_tones(10))` is theta `0.177824216`, alpha `0.333333204`, beta `0.377824210`, gamma `0.111018370`, calm `0.882244164`, focus `2.124706182` (1e-6; without the filter the shares would be 8/45, 1/3, 17/45, 1/9). The same six numbers (1e-6) when every value of the rows is multiplied by 1024.0, and when 5000.0 is added to every value. `shares` of the C3 − A2 derivation alone is theta `0.333472`, alpha below `1e-6`, beta `0.333472`, gamma `0.333055` (1e-5).
  - `a_tone_on_an_edge_goes_to_the_lower_band`: A2 all 0.0 and the other three an 8 Hz sine of amplitude 10: theta `0.866532`, alpha `0.133468` (1e-5). With a 30 Hz sine: beta `0.866533`, gamma `0.133467` (1e-5). (With exact half-open edges the two numbers of each pair would be the other way round.)
  - `noise_gives_its_computed_values`: `second(&white_noise(3, 2500))` is theta `0.100417654`, alpha `0.119003836`, beta `0.453748229`, gamma `0.326830280`, calm `0.262268431`, focus `4.518610126` (1e-6); calm and focus are the same (1e-6) for the rows multiplied by 0.01 and by 100.0.
  - `no_value_without_a_whole_finite_window`: `None` for 2499 rows and for 2501; for `white_noise(3, 2500)` with one value set to `f64::NAN`, and with one set to `f64::INFINITY`; with column A1 made equal to column A2; and for 2500 rows of zeros.
  - `the_score_counts_seconds_at_or_above_the_level`: `score(&[Some(1.3), Some(1.29), None, Some(f64::NAN), Some(2.0)], 1.3) == Some(67)`; seven `Some(1.0)` and one `Some(1.3)` give `Some(13)` (12.5 goes up); `score(&[Some(0.4), Some(0.39)], 0.4) == Some(50)`; `&[]` and `&[None, Some(f64::NAN)]` give `None`. `zone(100)` and `zone(70)` are `Above`, `zone(69)` and `zone(40)` are `In`, `zone(39)` and `zone(0)` are `Below`.
  - `the_line_carries_the_app_style_values` (`Focus`, `app_tones(40)`, one push): seconds 1 to 9 have `app == None`, `app_clean == false`, `app_state == Some(NoReading)`; seconds 10 to 40 have the six numbers of `tones_give_their_shares` (1e-6), `app_clean == true` and `app_state == Some(Focused)` (focus is at its level, calm is not). With `RecordOnly` the `app` values are the same and `app_state` is `None` in every line. Pushed 7 rows at a time the lines are equal (`==`).
  - `noise_scores_focus_100_and_calm_0` (`white_noise(5, 15000)`, 60 s): 51 lines have `app` (seconds 10 to 60); at second 10 calm is `0.292488505` and focus `4.291788253`, at second 60 `0.261718583` and `3.981630858` (1e-6); `score` of the 60 `calm` values at `CALM_LEVEL` is `Some(0)` and of the `focus` values at `FOCUS_LEVEL` is `Some(100)`; `app_clean` is true and `app_state == Some(Focused)` in all 51, in a `Focus` and in a `Meditation` session. This pins what the method gives for noise: bands of white noise are in proportion to their widths, so focus sits near 4 and calm near 0.3 at any level. (An hour, `white_noise(1, 900000)`, gave 0 and 100 in the prototype, with calm never above 0.42 and focus never below 2.59; Task 10's hour test asserts it.)
  - `a_gap_costs_ten_seconds_of_app_values` (`white_noise(5, 15000)` as `push(0, &x[..5000])` then `push(5010, &x[5010..])`): `app` is `None` exactly at seconds 1 to 9 and 21 to 30, and `app_clean` is true exactly where `app` is `Some`.
  - `the_worn_recording_is_scored_and_marked_not_clean` (`Focus`, `worn()`): 39 lines; `app` is `Some` exactly for seconds 10 to 39; at seconds 10, 25 and 39 calm is `3.725096`, `2.304573`, `1.604383` and focus `0.387643`, `0.528792`, `0.362053`, and theta at second 10 is `0.352870` (each relative 1e-3); `score` is `Some(73)` for calm (22 of 30) and `Some(57)` for focus (17 of 30); `app_clean == false` and `app_state == Some(NoReading)` in every line.
  - `the_desk_recording_is_scored_and_marked_not_clean` (`Focus`, `desk()`): 374 lines; `app` is `Some` exactly for seconds 10 to 374; at seconds 10, 100 and 374 calm is `0.561717`, `1.672244`, `4.093657` and focus `0.904308`, `0.311423`, `0.563728` (relative 1e-3); `score` is `Some(99)` for calm (363 of 365) and `Some(43)` for focus (157 of 365); `app_clean == false` and `app_state == Some(NoReading)` in every line. (A headset on a desk scores calm 99 by this method. No value of either recording is within 0.6 % of a level, and the widest disagreement between two correct implementations was 1.7e-5 relative, so the counts are not fragile.)

- [ ] **Step 2: Run them.** `cargo test --features analysis --test analysis_appstyle`. Expected: FAIL (no module `appstyle`).

- [ ] **Step 3: Implement `src/analysis/appstyle.rs`** from the block above. `Complex<f64>` (already re-exported by `spectrum`) has `exp`, `sqrt` and `arg`. No coefficient is written as a literal in `src/`: the twelve sections come out of `band_pass()`, and the table in Step 1 lives only in the test. The module's doc comment says in two sentences what the numbers are (ratios of band powers; a count of seconds) and that they are not a measurement of a mental state; it names no vendor.

- [ ] **Step 4: Wire rule 9 into `Analyzer`** and add `app`, `app_clean` and `app_state` to `Metrics`. Existing tests that build or compare whole `Metrics` values keep passing unchanged; `assert_all_finite` in `tests/analysis_pipeline.rs` gains the six `app` numbers.

- [ ] **Step 5: Run the tests.** Expected: PASS, 13 tests in `analysis_appstyle`; every earlier test file still passes. A relative difference above 1e-3 on a recording, or any difference above the stated tolerance on a synthesized signal, means the code or this plan is wrong; find which and report it.

- [ ] **Step 6: Run every check in Global Constraints, then commit.**

```bash
git add src/analysis tests/common/signals.rs tests/analysis_appstyle.rs tests/analysis_pipeline.rs
git commit -m "analysis: app-style calm and focus ratios and scores, saved beside each line"
```

Report with this task: the builder's calls of the table that belong to it; that the scores of the two recordings are of a headset with a sensor off and of a headset on a desk; and what could not be made exact from the description of the vendor's method and was therefore chosen (edge bins, the 45 Hz edge, n − 1, all segments kept, lost samples), plus what was not reproduced at all: the vendor's transform works in single precision and this one in double, and no score from the vendor's app for the same session has been compared.

### Task 10: The baseline-relative measure, revised

Runs after Task 9 and before Task 8. The owner has delegated this rule to the builder (2026-12-17), so `step_latch` and its numbers are the builder's to change here.

**The finding this answers.** With Task 5's rule and Task 3's indices, a reviewer ran one hour of independent white noise (standard deviation 5 µV) through `Analyzer`: Focused 1589 s, Calm 718 s, Neither 1233 s. The rule labelled noise 64 % of the time. The prototype agrees in kind: over 300 simulated hours each of white and of 1/f noise, the old rule had each index on for 21 to 23 % of the seconds on average, and for more than 5 % of the seconds in 88 to 94 % of the sessions. Three causes: +1 SD is exceeded 16 % of the time by chance; successive values of a 10 s window share nine tenths of their data, so five in a row is one event, not five; and a 60 s baseline holds about six independent values of that window, so its median and spread are themselves rough.

**What changes.**

1. The index's beta band is 13 to 20 Hz; 30 to 45 Hz is kept apart as a muscle level (Whitham and others 2007; Goncharova and others 2003). `BandPower` in the line keeps 13 to 30 Hz, for display.
2. Both indices are logarithms, taken per central channel and then averaged: focus `ln(beta_low / (alpha + theta))`, calm `ln(alpha / (theta + beta_low))`, which is the logit of alpha's share of 4 to 20 Hz power (Gasser and others 1982).
3. A muscle gate: a second whose muscle level is above the baseline's median level by more than `ln(muscle_factor)` has no z. Its indices are still in the line.
4. The baseline's median and standard deviation come from the per-second values of the same 10 s window that the rule tests, from seconds that pass the gate, and need 45 of them.
5. The rule's numbers, chosen by simulation, and a limit on how long a latch outlives missing readings.
6. The line no longer repeats the baseline and the links.

Not changed: `baseline_stats` (median, standard deviation with n − 1, at least 20 values, spread above 1e-9), the 10 s window with at least 5 of 9 usable segments, `state_for`.

**The numbers and the evidence (provisional, in `StateNumbers`).** Target: on stationary noise each index is on for less than 5 % of the seconds after the baseline, in every simulated session and not only on average. 300 simulated hours each of white noise and 1/f noise, four independent channels, through the prototype of rules 3, 4 and 6 below; the ranges are over the two kinds of noise and the two indices.

|Enter SD, hold; leave SD, hold|Mean share of seconds on|95th-percentile session|Worst session|Sessions over 5 %|
|-|-|-|-|-|
|1.0, 5 s; 0.5, 5 s (old rule, old indices)|21 to 23 %|51 to 59 %|74 to 89 %|88 to 94 %|
|2.0, 5 s; 1.0, 5 s|4.7 to 6.2 %|17 to 24 %|46 to 62 %|32 to 34 %|
|3.0, 5 s; 2.0, 5 s|0.7 to 1.0 %|3.5 to 4.4 %|19 to 28 %|2.7 to 4.7 %|
|3.0, 10 s; 2.0, 5 s|0.1 to 0.2 %|0.4 to 0.8 %|4.2 to 9.6 %|0 to 0.7 %|
|**3.5, 10 s; 2.0, 5 s (chosen)**|**0.1 % or less**|**0.0 to 0.2 %**|**2.2 to 4.4 %**|**none of 1200**|
|4.0, 10 s; 2.0, 5 s|under 0.1 %|0.0 %|0.8 to 1.9 %|none|

The simulation drew its noise with numpy's generator; the two hours of Step 5 use this project's seeded generator and gave no labelled second at all. With the standard deviation replaced by 1.4826 times the median absolute deviation the worst sessions were worse (2.7 to 6.7 % for the chosen numbers), so the standard deviation stays. The muscle gate fired in no noise second.

What the chosen numbers still detect, in 150 simulated quarter-hours: a sine added to C4 and C3 for 120 s, in white noise of standard deviation 5 µV. Tripling the band's power (16 Hz at amplitude 2.89 µV for focus, 10 Hz at 2.455 µV for calm; z about 10): on within 17 s in all 150, median 12 s. Doubling it (2.04 µV and 1.74 µV; z about 6): on within 20 s in 91 to 93 % of the sessions and within 45 s in 97 to 99 %; in the rest later, or for calm not within the 120 s. After the sine ends the index goes off after a median of 11 to 13 s, at most 36 s. So the stated detection is: **a sustained tripling of the band's power is on within 20 s**. These are statements about sines in white noise. How large a change of a worn headset's signal that corresponds to is not known, because the spread of the indices on a head has not been measured (spec section 13, item 3).

**Files:**
- Modify: `src/analysis/spectrum.rs`, `src/analysis/index.rs`, `src/analysis/state.rs`, `src/analysis/pipeline.rs`, `tests/common/signals.rs`, `tests/analysis_spectrum.rs`, `tests/analysis_index.rs`, `tests/analysis_state.rs`, `tests/analysis_pipeline.rs` (the spec's section 6 already carries this task's numbers, in its amendment of 2026-12-17; if what is built differs from it, report that and do not edit the spec)
- Create: `tests/analysis_noise.rs`

**Interfaces:**
- Produces (`spectrum`): `pub const BETA_LOW: (f64, f64) = (13.0, 20.0); pub const MUSCLE: (f64, f64) = (30.0, 45.0);` `pub fn power_in(coefficients: &[Complex<f64>], band: (f64, f64)) -> f64` (the sum of `bin_power` over `band_bins(band)`).
- Produces (`index`), replacing `focus_index`, `calm_index` and `central_indices`: `pub struct IndexBands { pub theta: f64, pub alpha: f64, pub beta_low: f64, pub muscle: f64 }` (derives `Debug, Clone, Copy, PartialEq`; µV²); `pub fn index_bands(coefficients: &[Complex<f64>]) -> IndexBands`; `pub fn mean_index_bands(segments: &[IndexBands]) -> Option<IndexBands>`; `pub const MUSCLE_FLOOR_UV2: f64 = 0.1;` `pub fn focus_index(b: &IndexBands) -> Option<f64>` (`ln(beta_low / (alpha + theta))`); `pub fn calm_index(b: &IndexBands) -> Option<f64>` (`ln(alpha / (theta + beta_low))`); `pub fn muscle_level(b: &IndexBands) -> Option<f64>` (`ln(max(muscle, MUSCLE_FLOOR_UV2))`); each `None` unless the result is finite. `pub struct Indices { pub focus: f64, pub calm: f64, pub muscle: f64 }`; `pub fn central_indices(c4: &IndexBands, c3: &IndexBands) -> Option<Indices>` (each the mean of the two channels' values; `None` if any of the six is `None`).
- Produces (`state`): `pub struct StateNumbers { pub enter_sd: f64, pub enter_hold_s: u32, pub leave_sd: f64, pub leave_hold_s: u32, pub max_gap_s: u32, pub muscle_factor: f64, pub min_baseline_values: usize }` with `Default` `3.5, 10, 2.0, 5, 30, 2.0, 45`; `pub struct Latch { pub on: bool, pub run_s: u32, pub quiet_s: u32 }`. `step_latch` keeps its signature.
- Produces (`pipeline`): `pub struct Baseline { pub focus: BaselineStats, pub calm: BaselineStats, pub muscle_median: f64 }`; `Metrics` gains `pub muscle: Option<f64>` after `calm`; `baseline` and `links` change meaning (rules 6 and 7 below).
- Produces (`tests/common/signals.rs`): `pub fn planted(seed: u64, hz: f64, amplitude: f64) -> Vec<[f64; 4]>`: `white_noise(seed, 120000)` (480 s) with `amplitude * sin(2 pi hz i / 250)` added to C4 and to C3 for `75000 <= i < 105000` (seconds 301 to 420); `pub fn add_burst(x: &mut [[f64; 4]], from: usize, to: usize)`: adds `20.0 * sin(2 pi 38 i / 250)` to C4 and C3 for `from <= i < to`.

`step_latch`, the whole rule:

```text
z is None:   quiet_s += 1;  if quiet_s > max_gap_s the latch becomes Latch::default();  otherwise nothing else changes
z is Some:   quiet_s = 0;  then as Task 5's body: counting towards on while z >= enter_sd, towards off while
             z < leave_sd, the count restarting at any second that is not counting
```

Its doc comment states the numbers, that they were chosen by simulation on noise and are provisional, and that the builder wrote the body on the owner's delegation, with the date.

The analyzer. These replace parts of Task 7's rules; rules 1, 2, 5 and 8 and Task 9's rule 9 stand.

- Rule 3, added: a usable segment also keeps `index_bands` of each of the two `central` signals, from the coefficients that give its `band_power`.
- Rule 4, replaced in its last part: with 5 or more usable segments, `band_power` is as before, and `focus`, `calm` and `muscle` are `central_indices` of the two channels' `mean_index_bands` over the usable segments. With fewer, or if `central_indices` gives `None`: all four are `None`.
- Rule 6, replaced: while the baseline is open, each second's `(focus, calm, muscle)` that exists is collected, `in_baseline` is true and `state` is `None`. At each second `n >= baseline_seconds`: `m` is the median of the collected muscle values; the kept seconds are those with `muscle <= m + ln(muscle_factor)`; if there are at least `min_baseline_values` of them and `baseline_stats` of their focus values and of their calm values are both `Some`, the baseline closes with those statistics and `muscle_median: m`. That line has `in_baseline: true` and `baseline: Some`; **no other line has `baseline`**. From the next second: a second is gated when it has indices and `muscle > muscle_median + ln(muscle_factor)`; `focus_z` and `calm_z` are `z` of the indices, or `None` when there are none or the second is gated; each latch is stepped with its z; `state` is `state_for(kind, focus_z.is_some(), focus_latch.on, calm_latch.on)`.
- Rule 7, replaced in its last sentence: `Metrics.links` is `Some` only in the line of the second at which links were computed and came out `Some` (`n >= 40`, `n % 5 == 0`); every other line has `None`. Whoever shows the links keeps the last ones.

**Size of the saved lines.** These are estimates, made by writing lines of each layout with full-precision numbers in Python; Step 5 measures the real ones. A line of the old layout comes to about 1590 bytes: 5.7 MB an hour, against the 5.8 MB the reviewer measured. With rules 6 and 7 and Task 9's fields a line is about 1040 bytes, about 1690 with links: **about 4.2 MB an hour** (about 3.7 MB without Task 9's seven numbers). What remains is mostly the 18 band powers. Fewer digits or shorter keys would cut more and are not proposed: the saved numbers are the numbers shown, and the recording beside them is larger.

- [ ] **Step 1: Change the tests of the small functions.** Each change below is a change of specified behaviour, made here on purpose; nothing else in these files changes.
  - `tests/analysis_spectrum.rs`, `bins_are_half_open` gains: `band_bins(BETA_LOW) == 26..40` and `band_bins(MUSCLE) == 60..90`. New `power_in_counts_only_its_band`: for `tone(&[(16.0, 10.0), (20.0, 20.0), (38.0, 4.0)], 0.0, 500)`, `power_in(.., BETA_LOW)` is `83.333333` (50 from the 16 Hz tone and a sixth of the 20 Hz tone's 200, which sits on the upper edge) and `power_in(.., MUSCLE)` is `8.0` (each 1e-6).
  - `tests/analysis_index.rs`. `indices_of_known_powers`: for `IndexBands { theta: 50.0, alpha: 200.0, beta_low: 50.0, muscle: 1.0 }` focus was `0.2` and is `-1.609438`, calm was `0.666667` and is `0.693147`; for `{ 50.0, 50.0, 200.0, 1.0 }` focus was `2.0` and is `0.693147`, calm was `0.166667` and is `-1.609438`; `muscle_level` is `0.0` for both and `-2.302585` for a muscle of `0.01` and of `0.0` (1e-6). Reason: new formulas. `two_channels_are_averaged_after_the_division`: `central_indices` of those two was focus `1.1`, calm `0.416667` and is focus `-0.458145`, calm `-0.458145`, muscle `0.0` (1e-6); and focus is not `-0.336472`, the logarithm of the ratio of the mean powers (differs by more than 0.1). `no_power_gives_no_index`: all-zero `IndexBands` and ones holding `f64::NAN` give `None` from `focus_index`, `calm_index` and `central_indices`; an alpha of `0.0` with the others positive gives `None` from `calm_index`; `mean_index_bands(&[])` is `None`. The four baseline tests do not change.
  - `tests/analysis_state.rs`. Every `Latch { .. }` literal gains `quiet_s: 0`, and the `StateNumbers` literal of `the_numbers_come_from_the_argument` gains `..StateNumbers::default()`; its assertions do not change. `the_starting_numbers`: the default was `1.0, 5, 0.5, 5` and is `3.5, 10, 2.0, 5, 30, 2.0, 45`. `turns_on_at_the_fifth_second_at_or_above_one_sd` becomes `turns_on_at_the_tenth_second_at_or_above_3_5_sd`: nine of `Some(3.5)` leave it off, the tenth turns it on (was four and the fifth of `Some(1.0)`). `a_dip_restarts_the_count`: nine of `Some(3.7)`, one `Some(3.4)`, nine of `Some(3.7)`: off; one more: on (was four of 1.2, 0.9, four of 1.2). `between_the_levels_nothing_changes`: twenty of `Some(2.7)` (was 0.7). `turns_off_at_the_fifth_second_below_half_an_sd` becomes `..._below_two_sd`: four of `Some(1.99)` leave it on, the fifth turns it off (was 0.49). `exactly_half_an_sd_is_not_below` becomes `exactly_the_leave_level_is_not_below`: ten of `Some(2.0)` leave it on (was 0.5). `a_second_with_no_reading_changes_nothing` becomes `a_second_with_no_reading_only_counts_the_quiet`: `Latch { on: false, run_s: 8, quiet_s: 0 }` after `None` is `Latch { on: false, run_s: 8, quiet_s: 1 }`; then two of `Some(3.5)` turn it on with `quiet_s == 0` (was: unchanged after `None`, from `run_s: 3`, then two of `Some(1.0)`). Reason for all: the rule's numbers, and the quiet count.
  - New in `tests/analysis_state.rs`, `a_latch_is_dropped_after_more_than_thirty_quiet_seconds`: from `Latch { on: true, run_s: 0, quiet_s: 0 }`, thirty of `None` give `on == true` and `quiet_s == 30`; one more gives `Latch::default()`. Twenty of `None`, one `Some(3.0)`, twenty of `None`: still on. With `max_gap_s: 2`, three of `None` give `Latch::default()`.

- [ ] **Step 2: Run them.** `cargo test --features analysis --test analysis_spectrum --test analysis_index --test analysis_state`. Expected: FAIL to compile (`BETA_LOW`, `IndexBands`, `quiet_s`).

- [ ] **Step 3: Implement** `power_in`, the new `index.rs` functions and the new `step_latch`. `pipeline.rs` will not compile until Step 6; that is expected within this task.

- [ ] **Step 4: Change the analyzer's existing tests** in `tests/analysis_pipeline.rs`, as that file stood at commit `6778c63`. `steady()` and `stepped()` are not changed (in the new 13 to 20 Hz band their 20 Hz tone sits on the upper edge and a sixth of its power is counted, which is still a known answer). Each line is "test: old, new".
  - `a_steady_signal_gives_its_known_indices`, `a_short_gap_costs_the_two_segments_it_touches`, `a_sample_that_is_not_finite_costs_its_segments_and_nothing_after`: focus `1.099453` becomes `-2.250480`, calm `0.416799` becomes `0.361337`, same tolerances. The first also asserts `muscle` `-2.302585` (1e-6: the floor) from second 12. Reason: new formulas.
  - `states_follow_the_rule`: `baseline.is_some()` was `n >= 60` and is `n == 60`, and the assertion that later lines repeat second 60's baseline is removed (rule 6); `focus.median` `0.201736` becomes `-3.390600`, `focus.sd` `0.026935` becomes `0.136245`, `n` stays 55, and `calm.median` `1.231182`, `calm.sd` `0.019278`, `muscle_median` `-2.302585` are added (1e-4); states were `Neither` 61 to 64, `Focused` 65 to 113 and are `Neither` 61 to 69, `Focused` 70 to 113, `Neither` after; `focus_z` at second 70 of the record-only run was above 20 and is above 10 (16.04).
  - `a_gap_does_not_turn_an_index_off`: the same two ranges become 61 to 69 and 70 to 113; seconds 85 to 95 stay `NoReading` and second 96 is `Focused` at once (11 quiet seconds, under the limit of 30).
  - `a_long_gap_is_no_reading_and_is_not_filled_in`: no assertion changes.
  - `a_late_start_keeps_the_baseline_open`: `in_baseline` was `n <= 80` and is `n <= 105`; `baseline.is_some()` was `n >= 80` and is `n == 105`; `state` is `None` through 105; the `Neither` asserted at second 81 is asserted at second 106. Reason: 45 values are needed, the first is at second 61.
  - `links_wait_forty_seconds_then_move_every_five` and any other assertion that a line between two computations repeats the links: `links` is `Some` exactly at seconds 40, 45, 50, ... with `window_end_s == n`; `at(44).links` was equal to `at(40).links` and is `None`. Values, thresholds and `drawn` do not change.
  - `assert_all_finite` gains `muscle` and `baseline.muscle_median`.
  - Any other assertion of that file on `focus`, `calm`, a z, the baseline or a state second that fails after Step 6 and is not listed here: do not edit it; report the test, the old value and what the code gives.

- [ ] **Step 5: Write the new acceptance tests** in `tests/analysis_noise.rs`. Each hour-long run takes tens of seconds in a debug build; that is the cost of the test and it is not shortened.
  - `an_hour_of_noise_is_labelled_in_under_5_percent_of_its_seconds`: for seeds 1 and 2, `white_noise(seed, 900000)` in one push with `Config::new(SessionKind::Focus)`: 3600 lines; `baseline` is `Some` at second 60 only; among seconds 61 to 3600 at most 177 are `Focused` and at most 177 are `Calm` (5 % of 3540); `focus_z` is `Some` in every one (nothing gated). For seed 1 also with `SessionKind::Meditation`: the same two bounds. For seed 1: `baseline.focus` is median `-0.214660`, sd `0.082826`, n 55; `baseline.calm` median `-0.823916`, sd `0.084539`; `muscle_median` `1.306401` (each 1e-4); at second 100 `focus_z` is `0.5191` and `calm_z` `1.1639` (1e-3); and, Task 9's claim for an hour, `score` of that run's `app` calm values is `Some(0)` and of its focus values `Some(100)`. (Prototype: 0 `Focused` and 0 `Calm` seconds for both seeds and both kinds; the largest `focus_z` was 6.59 and 4.34. The old rule and indices on the same two signals labelled 1368 and 969 seconds.)
  - `a_tripling_of_13_to_20_hz_is_focused_within_20_s` (`Focus`, `planted(1, 16.0, 2.89)`): no second up to 300 is `Focused`; every second from 320 to 420 is `Focused`; every second from 440 is `Neither`; `focus_z` at second 330 is above 8. (Prototype: `Focused` 311 to 432, z 13.30 at second 330, never below 10.3 from 316 to 420; before second 300 never above 3.11.)
  - `a_tripling_of_8_to_13_hz_is_calm_within_20_s` (`Meditation`, `planted(1, 10.0, 2.455)`): no second up to 300 is `Calm`; every second from 320 to 420 is `Calm`; every second from 440 is `Neither`. (Prototype: `Calm` 313 to 433.)
  - `a_burst_above_30_hz_is_gated_and_the_state_is_held` (`Focus`, `planted(1, 16.0, 2.89)` then `add_burst(&mut x, 85000, 90000)`, seconds 341 to 360): seconds 341 to 369 have `focus == Some`, `focus_z == None` and `state == Some(NoReading)`; seconds 340 and 370 are `Focused` (29 quiet seconds, under the limit). No second of the burst is `Focused` because of it: without the gate the 38 Hz sine would not enter the 13 to 20 Hz band either, so what this pins is the gate and the hold.
  - `a_burst_inside_the_baseline_is_left_out_of_it` (`Focus`, `white_noise(1, 120000)` then `add_burst(&mut x, 5000, 7500)`, seconds 21 to 30): `in_baseline` through second 69; `baseline` is `Some` at second 69 only, with `focus.n == 45`; `state` is `None` through 69 and `Neither` in every later line. (At second 60, 36 of the 55 values pass the gate; seconds 21 to 39 do not.)
  - `a_latch_does_not_outlive_a_long_gap` (`Focus`, `planted(1, 16.0, 2.89)`): pushed as `push(0, &x[..85000])` then `push(95000, &x[95000..])` (40 s lost): `NoReading` 345 to 385, `Neither` 386 to 394, `Focused` 395 to 432. Pushed as `push(0, &x[..85000])` then `push(87500, &x[87500..])` (10 s lost): `NoReading` 345 to 355 and `Focused` from 356 to 432. (41 and 11 seconds without a reading; Step 1's unit test pins 30 against 31.)
  - `a_line_is_small` (`Focus`, `white_noise(1, 75000)`, 300 s): no line between two link computations is longer than 1300 bytes as JSON (`serde_json::to_string`), and the mean over the 300 lines is under 1400 bytes (5 MB an hour). The bounds leave room over the estimate of 1040 and 1170; the report gives the measured figures.

- [ ] **Step 6: Implement** rules 3, 4, 6 and 7 in `Analyzer`, with `Baseline.muscle_median` and `Metrics.muscle`. Update the module's and the functions' doc comments to the new rule; they say what is computed and nothing about a mental state.

- [ ] **Step 7: Run the tests.** `cargo test --features analysis`. Expected: PASS; `analysis_noise` has 7 tests, `analysis_state` 11, `analysis_spectrum` one more than before, `analysis_index` as many as before. If an acceptance test fails, the code or this plan is wrong: say which, with the numbers. The bounds of the noise test are the requirement and are not moved.

- [ ] **Step 8: Run every check in Global Constraints, then commit.**

```bash
git add src/analysis tests/common/signals.rs tests/analysis_spectrum.rs tests/analysis_index.rs tests/analysis_state.rs tests/analysis_pipeline.rs tests/analysis_noise.rs
git commit -m "analysis: log indices on 13-20 Hz, muscle gate, state rule chosen on noise, leaner lines"
```

Report with this task: every existing assertion that was changed, as old and new value; the counts of the two noise hours; the first `Focused` and `Calm` seconds of the planted tests; the measured bytes per line; and, plainly, that all of the rule's numbers are provisional, that the two indices are built from the same three band powers and so are not independent (more theta lowers both; alpha and 13 to 20 Hz power move them in opposite directions; corrected 2026-12-19 from "move against each other by arithmetic"), and that nothing here has been tried on a worn headset.
