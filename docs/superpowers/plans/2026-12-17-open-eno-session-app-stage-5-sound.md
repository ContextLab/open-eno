# Session App Stage 5 (Sound Engine) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A generated soundtrack in `app/ui/js/sound/` that plays from an AudioWorklet, offers the design's choices and saved presets, follows a control value taken from the per-second numbers without ever jumping, keeps playing with the window hidden, and can never put out a sample above a fixed ceiling.

**Architecture:** Pure rule modules (notes, settings, the mapping from control value to sound) are shared by the page and the worklet. One worklet processor makes the layers (pad, pedal tone with the beat between the ears, melody, pulse, bed); a second is the limiter with the hard ceiling. A small graph of built-in nodes adds delay and reverb between them. `sound.js` owns the live audio context and is the only thing the screens call. Every measurement is made by a self-test page in the system web view of the built app, on offline renders of the same graph.

**Tech Stack:** Web Audio (AudioWorklet, OfflineAudioContext), plain ES modules with no build step, the stage-1 self-test harness (`app/src-tauri/src/selftest.rs`, `app/ui/js/selftest/run.js`), Rust integration tests. No new dependency of any kind.

**Spec:** `docs/superpowers/specs/2026-12-17-open-eno-session-app-design.md`, sections 3, 5, 7, 11, 12 and 14. What the web view was shown to do: `docs/app/webview-proof.md`. Stage 1's plan (the harness): `docs/superpowers/plans/2026-12-17-open-eno-session-app-stage-1.md`.

The owner heard three renders and chose sound "A", the warm palette, and judged the fuller sound lab "good". Those throwaway prototypes are in `local/prototypes/soundlab/` and `local/prototypes/soundtrack/` (kept out of git). They are the reference for how the engine should sound; read them. None of their code is copied: every module here is written for this plan and has its own tests. The rules they embody are written out in "Sound rules" below, so this plan stands without them.

Not in this plan: the screens that hold the controls (stage 6 mounts the panel this plan builds), and where settings are stored on disk (the session-engine stage's `load_settings` and `save_settings` commands; this plan only produces and checks the JSON).

## Interfaces this plan assumes and offers

Assumed from other stages (to be reconciled with their plans):

- The `metrics` event's payload is the stage-2 `Metrics` struct as JSON. This plan reads only `in_baseline`, `focus_z`, `calm_z` and `state`.
- Session kinds are the strings `focus`, `meditation`, `record_only`.

Offered to stage 6 (defined in Tasks 7 and 8): `createSound()` in `app/ui/js/sound/sound.js`, `createSoundPanel()` in `app/ui/js/sound/panel.js`, `SHIPPED`, `normalise` and `defaultsFor` in `app/ui/js/sound/settings.js` and `presets.js`. Stage 6 creates `app/ui/js/wording.js`; this plan owns only its `WORDS.sound` key and creates the file with that key alone if it does not exist yet.

## Global Constraints

- No mock or stand-in objects in tests. The engine is rendered by the real system web view of the built app; what is measured is the rendered samples. A synthesized signal with a known answer (a sine, a planted step) is a real input.
- Never weaken a test to make it pass. A check that fails is a finding: report it with its numbers. Never move a number, widen a tolerance, skip or delete a check. Where this plan marks a bound as the builder's (not derived), a first run that breaks it for a reason other than a bug is reported with the measured value, and the work stops for a ruling.
- The app makes no network connection. Nothing in `app/ui/js/sound/` fetches anything but the app's own files. The content security policy in `app/src-tauri/tauri.conf.json` is not changed. No analytics, crash reporting or update check. No Tauri plugin is added.
- Nothing from the vendor's app or website is copied: no sound, sample, melody, image or text. The engine plays no audio file at all; every sample is computed. (`local/prototypes/soundtrack/REFERENCE_STUDY.md` holds measurements of the maker's published preview tracks, for orientation. Nothing here imitates a track, and that file stays out of git.)
- No file in the repository holds a user name, a home-directory path, an email address, a headset's Bluetooth address or a phone model.
- **The level limit.** The design asks for a limiter and names no number, so this is the builder's call: no sample leaving the engine is above 0.7079 of full scale (−3.0 dBFS), at any setting, and the volume control only ever lowers that. The number sits in one place (`CEILING` in `app/ui/js/sound/limits.js`). It is a limit on the digital signal. The app cannot know how loud that is in a given pair of headphones, and no text may suggest that it can.
- Wording: text says what was computed, never that a mental state was measured. Every string a user reads from this plan is in `WORDS.sound` in `app/ui/js/wording.js`, marked as a draft; the exact wording about "focused" and "calm" is the owner's to approve, and the report lists every string for them.
- Nothing in `app/ui/js/sound/` uses `requestAnimationFrame`: a hidden or covered window gets no animation frames, while events, timers and audio carry on (`docs/app/webview-proof.md`).
- These keep passing. In `app/src-tauri/`: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test -- --test-threads=1`. At the repository root: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test --all-features`, `uv run pytest`, `uv run ruff check .`, `uv run ruff format --check .`, `uv run --group docs mkdocs build --strict`. If a fix changes anything, run all of them again.
- Documentation is updated when behaviour it describes changes. Pages under `docs/` (outside `docs/superpowers/`) and both READMEs use only `bash`, `python` or `text` code fences. Markdown tables use the minimum separator `|-|-|`.

## Builder's calls

The design leaves these open (section 14) or is silent. Each was decided by the writer and may be changed by the owner.

|Choice|Decision|Reason|
|-|-|-|
|Hard output limit|0.7079 (−3.0 dBFS) before the volume control; a look-ahead limiter, then a clamp at the same value|The design names none. The prototype's renders peaked between −2.7 and −5.8 dBFS; −3 leaves room for what a headphone amplifier adds between samples|
|Limiter|Written in this repository as a worklet processor, not the built-in compressor node|The built-in node's curve is the browser's own and is not a ceiling; a limiter we wrote gives the same samples everywhere and can be tested to the sample|
|Mix level|The sum before the limiter has gain 1.0 (the prototype used 1.6 into a compressor)|So that the limiter rarely acts; it is a guard, not part of the sound|
|Volume|A slider 0 to 1, gain `v^1.5`, default 0.4, kept in settings and never in a preset|Loading a preset must not be able to raise the volume|
|Start and stop|Sound fades in over 3 s at Start, out over 1.5 s at the end, and out over 2 s when the link is lost|Design section 11 says the music fades; no lengths are given|
|Control value|`0.5 + z / 6`, held to 0 to 1, where z is `focus_z` in a Focus session and `calm_z` in a Meditation session|"Relative to baseline and smoothed" (design section 7). Three baseline standard deviations either way span the range, so ordinary variation moves the sound a little and a large change moves it fully|
|Smoothing|Time constant 2 s toward a new value; 6 s back to the middle when there is no reading; the sound's own properties then ease over 1.5 s|The stage-2 numbers are already a 10 s window moved by 1 s|
|No reading, baseline|The control value goes to 0.5 and stays there|Design section 7|
|Direction|Focus: a higher value is brighter, denser, wider, with a faster beat and a quieter bed. Meditation: the reverse, except width, which widens with the value in both|As in the prototype the owner heard|
|Record only|No sound; `createSound().start` refuses that kind|The approved Start mockup says "No music or visuals" for it|
|Presets and kind|A preset carries the kind it is for. The prototype's sixth preset was for a "sleep" kind the design does not have; it ships as a Meditation preset|Design sections 2 and 14|
|Seed|One number per session, drawn by the page at Start and kept with the sound settings; tests fix it|So that a session's sound can be rendered again from `session.json`|
|Worklet files|The processors import the rule modules with ordinary `import`. If Task 1 finds that the web view refuses imports inside a worklet, the loader joins the same files into one Blob module instead (stage 1 showed a Blob worklet loads)|Small files with one job each; the fallback is already proven|
|Sample rate|Whatever the context has; tests render at 48000 Hz and once at 44100 Hz|The live context on the test Mac ran at 48000 Hz; another output device may not|
|Bed change|Changing the kind of bed crosses from the old to the new over 1.5 s; the prototype switched at once|A jump between two noises is a click|
|Too many notes|More than 24 sounding melody notes: the oldest fades over 10 ms; the prototype cut it|The same|

## Review Focus

1. A saved preset or settings file that is damaged (a missing key, a string where a number belongs, `NaN`, a value far out of range): the engine plays with the nearest valid settings and never puts a non-finite sample out. Tasks 2 and 5.
2. Every level at its highest together (all layers, reverb, volume 1, control value 1): no sample above the ceiling. Task 5.
3. A slider dragged quickly (60 settings messages a second for several seconds): no click, and the engine ends at the last value sent. Task 6.
4. A long session: after 20 minutes of rendered sound the number of sounding voices is bounded and the level is where it was in the first minute. Task 7.
5. The audio context stops being `running` while a session is on (headphones unplugged, the output device changed): `status()` says so, the screens can show it, and `resume()` brings the sound back without a jump in level. Task 7.

## Sound rules

Names in `code` are settings keys (Task 2). MIDI note m sounds at `440 × 2^((m − 69) / 12)` Hz.

**Notes.** Scales, in semitones above the key: ionian 0 2 4 5 7 9 11; lydian 0 2 4 6 7 9 11; mixolydian 0 2 4 5 7 9 10; dorian 0 2 3 5 7 9 10; aeolian 0 2 3 5 7 8 10; majpent 0 2 4 7 9; minpent 0 3 5 7 10. Chords come from the seven-note parent (majpent's is ionian, minpent's is aeolian); the melody uses the scale itself. Chord order, as scale degrees from 0: ionian 0 5 3 1; lydian 0 1 5 2; mixolydian 0 6 3 4; dorian 0 3 6 2; aeolian 0 5 2 6, repeating.

**Pedal.** `pedal_midi = 36 + key`, raised by 12 if below 43 (so between 98 and 185 Hz).

**Chord on degree d.** Scale steps d, d+2, d+4, d+6 and d+8 of the parent scale, each step past the seventh an octave up; d+8 is left out unless it lies a whole tone above the chord's root. The root is the lowest note of its pitch class at or above `pedal_midi + (7, 12, 19)[pad_register + 1]`; the others stack above it.

**Pad.** Each chord note is `voices` oscillators spread `detune` cents apart (plus up to ±0.8 cents at random), read from one of 8 wavetables by brightness b (0 to 1): partial n of 20 has the palette's weight times `exp(−(n − 1)(0.95 − 0.8 b))`, each table scaled to RMS 0.5; the two nearest tables are mixed. Each voice has a slow pitch wobble (0.07 to 0.2 Hz, depth 0.06 %) and a slow swell (period 9 to 17 s, depth 18 %). A new chord every `chord_seconds`, crossing over `min(0.45 × chord_seconds, 14)` s with equal power; the first fades in over 3 s; a change of key, scale, register, palette or kind starts a new chord at once with a 4 s cross.

|Palette|Pad partial weights|Detune (cents)|Voices|Tremolo|Pad level|Melody voice|Melody level|
|-|-|-|-|-|-|-|-|
|warm|1/n|7|3|0|1.0|soft|1.0|
|glass|0.06/n, with n = 1, 2, 3, 4, 8, 12 at 1, 0.45, 0.12, 0.3, 0.18, 0.08|4|3|0|0.9|bell|0.85|
|organ|only n = 1, 2, 3, 4, 6, 8 at 1, 0.75, 0.45, 0.35, 0.18, 0.12|2.5|2|0.05|0.85|piano|0.9|
|bowls|1, 0.22, 0.07, then 0.01/n|3|2|0|0.55|bowl|0.55|
|pulse|1/n for odd n, 0.45/n for even|9|3|0|0.8|muted|1.0|

**Melody voices** (decaying partials: frequency, level, decay in seconds, for a note at f):

|Voice|Partials|
|-|-|
|soft|k = 1 to 6: f k, 1/k^1.6, 2.2/k^0.8|
|bell|f × 1, 2, 2.76, 4.07, 5.43, 6.8; levels 1, 0.35, 0.4, 0.22, 0.14, 0.08; decays 5, 3, 2.2, 1.4, 1, 0.7|
|piano|k = 1 to 6: f k √(1 + 0.0004 k²), 1/k^1.2, 3.5/(1 + 0.6(k − 1)); each with a twin 0.4 Hz higher at 0.6 of its level|
|bowl|f × 1, 2.71, 5.15, 8.17; levels 1, 0.5, 0.28, 0.12; decays 16, 9, 5, 2.5; each with a twin 0.5 to 2.5 Hz higher|
|muted|k = 1 to 5: f k, 1/k^1.3, 0.45/√k|

**Melody.** A grid of 0.25 s (focus) or 0.5 s (meditation), or `30 / tempo` s when the pulse is on. At each grid step a note starts with probability `(0.04 + density) × step`, times 1.5 on every fourth step. The note is drawn from the scale within 7 semitones of the last one, weighted toward the last note, toward a centre of `pedal_midi + (22, 29, 36)[melody_register + 1]` plus the register shift, and 2.5 times toward notes of the sounding chord. Notes go to the delay (two taps of three grid steps, feedback 0.42, each repeat darker) and the reverb.

**Pedal tone and the beat between the ears.** A sine at the pedal with a quarter-level second harmonic, in both ears. Binaural: the right ear's tone is higher by the beat frequency. Isochronic: both ears carry the same frequency and the tone's level dips by 85 % at the beat frequency. Off: the plain tone. Moving between modes takes 0.6 s.

**Pulse.** When `pulse` is `soft`: on each beat a thump at half the pedal frequency, falling in pitch over 30 ms and in level over 180 ms; between beats a short brush of noise.

**Bed.** none, white, pink, brown, rain (pink noise with random droplets), ocean (filtered noise swelling every 7 to 12 s). Gain `10^((−46 + 34 × bed_level) / 20)`.

**From control value to sound.** With c the smoothed control value, `e = (c − 0.5) × follow`, `dir` +1 for focus and −1 for meditation, each line applying only when its target is ticked in `follow_targets` (otherwise the plain setting):

|Property|Value|Target|
|-|-|-|
|brightness|`tone + dir × e × 0.9`, held to 0 to 1|brightness|
|melody register shift (semitones)|`dir × e × 8`|brightness|
|melody density|`melody_density × (1 + dir × e × 1.6)`, held to 0 to 1|density|
|width|`width + e × 0.9`, held to 0 to 1|width|
|beat frequency|`beat_hz × (1 + dir × e × 0.25)`, held to 0.5 to 50|beat|
|bed gain|the bed's gain × `(1 − dir × e × 1.2)`, the factor held to 0.1 to 2|bed|

**Graph.** Layers worklet (three stereo outputs: everything dry; melody alone; pad alone) → delay on the melody → reverb (a convolution with a decaying-noise response of 4.5 s made from a fixed seed, fed by the melody, the delay and 0.3 of the pad; return gain `0.9 × reverb`) → sum → high-pass at 35 Hz → limiter worklet → volume → output.

---

### Task 1: Sound self-test page and the measuring functions

**Files:**
- Create: `app/ui/selftest-sound.html`, `app/ui/js/selftest/main-sound.js`, `app/ui/js/selftest/measure.js`, `app/ui/js/selftest/checks-measure.js`, `app/ui/js/selftest/import-probe-worklet.js`, `app/ui/js/selftest/import-probe-part.js`, `app/src-tauri/tests/common/mod.rs`, `app/src-tauri/tests/sound.rs`
- Modify: `app/src-tauri/src/selftest.rs` (`PAGES` gains `selftest-sound.html`), `app/ui/js/selftest/run.js`, `app/src-tauri/tests/webview.rs`

**Interfaces:**
- Consumes: the stage-1 harness as it stands: `register`, `expect`, `invoke`, `listen`, `sleep` from `run.js`; `OPEN_ENO_APP_SELFTEST`, `_PAGE`, `_TIMEOUT_S`, `_WINDOW`.
- Produces (`run.js`): `register(name, fn, limitMs = 20000)`; a check may now ask for a longer limit.
- Produces (Rust, `tests/common/mod.rs`): `fresh_dir`, `read_json`, `run_app(tag, env) -> Run` and `Run` with `result`, `assert_passed`, `assert_quiet_console`, `done`, moved unchanged out of `webview.rs`, which now uses them. (Stage 6 uses the same module; whichever plan runs first makes the move.)
- Produces (Rust, `tests/sound.rs`): `fn front() -> &'static Run` and `fn hidden() -> &'static Run`, each one run of `selftest-sound.html` with `OPEN_ENO_APP_SELFTEST_TIMEOUT_S=300`, started once (`OnceLock`) and shared by the tests in the file; the run's folder is under `CARGO_TARGET_TMPDIR`.
- Produces (`measure.js`), all on a `Float32Array` x at sample rate sr: `stats(x) -> { peak, rms }`; `db(v) -> number`; `peakHz(x, sr, lo, hi) -> hz` (largest Hann-windowed DFT magnitude, searched every 0.1 Hz then every 0.005 Hz around the best); `bandDb(x, sr, lo, hi) -> dB` (power between two frequencies, from Hann-windowed 16384-point transforms at half overlap); `centroidHz(x, sr) -> hz`; `shareAbove(x, sr, hz) -> 0..1`; `envelopeDb(x, sr, hz) -> dB` (the level of the envelope's modulation at `hz` over the mean at `hz` ± 1.5, 2.2 and 3; envelope = mean absolute value in 2 ms bins); `beatLagS(x, sr, lo_s, hi_s) -> seconds` (the lag of the largest autocorrelation of that envelope after a 90 Hz low-pass); `clickRatio(x, sr, at_s) -> number`.

**How a click is measured.** `e[i] = x[i] − 2 x[i−1] + x[i−2]` (the second difference: near zero for the smooth, low sound this engine makes, large at a step). With `N = round(at_s × sr)`: `A` is the largest `|e|` from `N − 2` to `N + 130` (changes take effect at a 128-sample block edge, and every test puts `at_s` on one); `B` is the larger of the largest `|e|` in the half second ending 3 samples before `N` and in the half second starting 50 ms after it. `clickRatio = A / max(B, 1e-9)`. A change passes at 2.0 or less: the moment of the change is no rougher than twice the sound around it.

- [ ] **Step 1: Write the failing tests** in `tests/sound.rs`:

```rust
#[test]
fn the_measuring_functions_give_known_answers() {
    let m = &front().result("measure_known_signals")["info"];
    assert!((m["sine_hz"].as_f64().unwrap() - 220.0).abs() < 0.02);
    assert!((m["sine_rms"].as_f64().unwrap() - 0.17678).abs() < 1e-4);
    assert!((m["two_tone_centroid_hz"].as_f64().unwrap() - 400.0).abs() < 5.0);
    assert!(m["tremolo_10hz_db"].as_f64().unwrap() > 15.0);
    assert!(m["tremolo_at_7hz_db"].as_f64().unwrap() < 6.0);
    assert!((m["pulses_lag_s"].as_f64().unwrap() - 0.714).abs() < 0.004);
    assert!(m["planted_step_click_ratio"].as_f64().unwrap() > 50.0);
    assert!(m["faded_step_click_ratio"].as_f64().unwrap() <= 2.0);
}

#[test]
fn a_worklet_can_import_a_module() {
    let w = front().result("worklet_import");
    assert_eq!(w["pass"], true, "{w}");
    assert_eq!(w["info"]["value_from_imported_module"], 42);
}
```

  The signals of `measure_known_signals`, all 4 s at 48000 Hz: a 220 Hz sine of amplitude 0.25; equal sines at 200 and 600 Hz; a 300 Hz sine whose level dips by half at 10 Hz; 20 ms bursts of a 60 Hz sine every 0.714 s; a 220 Hz cosine of amplitude 0.25 cut to zero at 2.0 s exactly (the planted step); the same cosine faded to zero over 50 ms from 2.0 s.

- [ ] **Step 2: Run them.** `cd app/src-tauri && cargo test --test sound -- --test-threads=1`. Expected: FAIL (`selftest-sound.html` is not a self-test page).

- [ ] **Step 3: Add the page, move the test helpers, add the limit argument.** `main-sound.js` loads its check modules as `main.js` does. `cargo test --test webview -- --test-threads=1` must still pass with the helpers moved.

- [ ] **Step 4: Implement `measure.js` and the two checks.** `worklet_import`: `import-probe-worklet.js` imports `VALUE` (42) from `import-probe-part.js` and outputs it as a constant signal for one block; the check renders it offline and reads the value back. If it fails, that is the finding the "Worklet files" call anticipates: report it, and build the loader of Task 3 the Blob way.

- [ ] **Step 5: Run the tests.** Expected: PASS, 2 tests, and the 8 tests of `webview.rs` still pass.

- [ ] **Step 6: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: sound self-test page; measuring functions checked on known signals"
```

### Task 2: Notes, settings and the mapping

**Files:**
- Create: `app/ui/js/sound/theory.js`, `app/ui/js/sound/rng.js`, `app/ui/js/sound/settings.js`, `app/ui/js/sound/limits.js`, `app/ui/js/selftest/checks-sound-rules.js`
- Modify: `app/ui/js/selftest/main-sound.js`
- Test: `app/src-tauri/tests/sound.rs`

**Interfaces:**
- Produces (`theory.js`): `SCALES`, `PROGRESSIONS`, `mtof(m)`, `pedalMidi(key)`, `chordNotes(settings, degree) -> number[]`, `melodyPitches(settings) -> number[]` (MIDI 40 to 99 in the scale).
- Produces (`rng.js`): `rng(seed) -> () => number` in 0 to 1 (mulberry32; the same seed gives the same sequence in the page and in the worklet).
- Produces (`limits.js`): `CEILING = 0.7079`, `LOOKAHEAD_S = 0.005`, `RELEASE_S = 0.25`, `volumeGain(v) = v^1.5`, `FADE_IN_S = 3`, `FADE_OUT_S = 1.5`, `FADE_LOST_S = 2`.
- Produces (`settings.js`): `defaultsFor(kind) -> Settings`; `normalise(anything, kind) -> Settings`; `targets(settings, c) -> { bright, density, reg_shift, width, beat, bed_gain, pedal_gain, pulse_gain, f0, iso, bin }`; `RANGES` (for the panel). `Settings` keys and ranges: `kind` (`focus`, `meditation`), `palette` (`warm`, `glass`, `organ`, `bowls`, `pulse`), `key` 0 to 11, `scale` (the seven names), `pad_register` −1, 0, 1, `chord_seconds` 8 to 60, `tone` 0 to 1, `width` 0 to 1, `reverb` 0 to 1, `melody_on`, `melody_density` 0 to 1, `melody_register` −1, 0, 1, `pulse` (`off`, `soft`), `tempo` 50 to 120, `pulse_level` 0 to 1, `beat_mode` (`off`, `binaural`, `isochronic`), `beat_hz` 1 to 45, `beat_level` 0 to 1, `bed` (`none`, `white`, `pink`, `brown`, `rain`, `ocean`), `bed_level` 0 to 1, `follow` 0 to 1, `follow_targets` (`brightness`, `density`, `width`, `beat`, `bed`, each true or false).
- Defaults. Focus: warm, key 2, lydian, register 0, 24 s, tone 0.6, width 0.6, reverb 0.45, melody on at 0.45 in register 0, pulse off, tempo 72, pulse level 0.4, binaural 16 Hz at 0.5, pink bed at 0.25, follow 0.7, every target on. Meditation: warm, key 9, dorian, register −1, 32 s, tone 0.35, width 0.8, reverb 0.65, melody on at 0.25 in register −1, pulse off, tempo 60, pulse level 0.35, binaural 8 Hz at 0.5, ocean bed at 0.3, follow 0.6, every target on.

- [ ] **Step 1: Write the failing test:**

```rust
#[test]
fn the_rules_give_the_known_notes_and_targets() {
    let r = &front().result("sound_rules")["info"];
    assert_eq!(r["focus_pedal_midi"], 50);
    assert_eq!(r["meditation_pedal_midi"], 45);
    assert_eq!(r["focus_first_chord"], serde_json::json!([62, 66, 69, 73, 76]));
    assert_eq!(r["meditation_first_chord"], serde_json::json!([57, 60, 64, 67, 71]));
    let near = |name: &str, want: f64| {
        let got = r[name].as_f64().unwrap();
        assert!((got - want).abs() < 1e-9, "{name}: {got}");
    };
    near("focus_beat_at_c08", 16.84);
    near("focus_beat_at_c02", 15.16);
    near("focus_bright_at_c08", 0.789);
    near("meditation_bright_at_c08", 0.188);
    near("focus_beat_follow_0_at_c08", 16.0);
    near("focus_beat_target_off_at_c08", 16.0);
    near("focus_density_at_c08", 0.6012);
    assert_eq!(r["same_seed_same_numbers"], true);
    assert_eq!(r["damaged_settings_normalised"], true);
    assert_eq!(r["normalise_keeps_valid_settings"], true);
}
```

  `damaged_settings_normalised` is true when each of these comes back from `normalise` equal to the kind's defaults in the damaged keys and untouched elsewhere, with every number finite: `null`; `{}`; `{ tone: NaN }`; `{ tone: "bright" }`; `{ beat_hz: 4000 }` (comes back 45); `{ beat_hz: -1 }` (comes back 1); `{ palette: "trumpet" }`; `{ follow_targets: "all" }`; `{ key: 2.5 }` (comes back 2); an object with an extra key (the key is dropped).

- [ ] **Step 2: Run it.** Expected: FAIL (no result named `sound_rules`).
- [ ] **Step 3: Implement the four modules** from "Sound rules" and the Interfaces above.
- [ ] **Step 4: Run the tests.** Expected: PASS. A wrong note or number means the code or this plan is wrong; find which and report it.
- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: sound rules (notes, settings, control mapping) with known answers"
```

### Task 3: The layers worklet: pad, pedal tone and the beat between the ears

**Files:**
- Create: `app/ui/js/sound/worklet/layers.js`, `app/ui/js/sound/worklet/pad.js`, `app/ui/js/sound/worklet/pedal.js`, `app/ui/js/sound/loader.js`, `app/ui/js/selftest/render.js`, `app/ui/js/selftest/checks-sound-layers.js`
- Modify: `app/ui/js/selftest/main-sound.js`
- Test: `app/src-tauri/tests/sound.rs`

**Interfaces:**
- Consumes: Task 2's modules; `measure.js`.
- Produces (`loader.js`): `loadWorklets(ctx) -> Promise<void>` (adds every processor of this plan to a live or offline context; the one place that knows whether they load by file or by Blob).
- Produces: processor `eno-layers`, no inputs, three stereo outputs (dry, melody, pad); `processorOptions` `{ settings, control, seed, script }` where `script` is `[{ at_s, settings?, control? }]`, each entry applied at the first block starting at or after `at_s`; messages in: `{ type: "settings", settings }`, `{ type: "control", value }`; message out four times a second: `{ type: "state", t, control, bright, density, width, beat, f0, chords, notes_sounding, notes_started }`.
- Produces (`render.js`, for the checks): `renderLayers({ settings, control, seed, seconds, script, sampleRate = 48000 }) -> { left, right, state }` (the worklet's dry output alone, straight to an offline destination).

- [ ] **Step 1: Write the failing test.** Every render here: 10 s, seed 7, melody off, pulse off, bed none, measured from 5 to 9 s.

```rust
#[test]
fn the_pad_and_the_pedal_tone_have_the_asked_frequencies() {
    let r = &front().result("layers_pad_pedal")["info"];
    let f = |path: &str| r.pointer(path).unwrap_or_else(|| panic!("{path}")).as_f64().unwrap();
    // Focus defaults: pedal D3; right ear higher by the beat.
    assert!((f("/focus_follow0/left_hz") - 146.83).abs() < 0.05);
    assert!((f("/focus_follow0/right_hz") - 162.83).abs() < 0.05);
    assert!((f("/focus_c08/right_hz") - f("/focus_c08/left_hz") - 16.84).abs() < 0.1);
    assert!((f("/focus_c02/right_hz") - f("/focus_c02/left_hz") - 15.16).abs() < 0.1);
    for hz in ["2.5", "40"] {
        let d = f(&format!("/beat_{hz}/right_hz")) - f(&format!("/beat_{hz}/left_hz"));
        assert!((d - hz.parse::<f64>().unwrap()).abs() < 0.1, "{hz}: {d}");
    }
    // Meditation defaults: pedal A2, 8 Hz.
    assert!((f("/meditation_follow0/left_hz") - 110.0).abs() < 0.05);
    assert!((f("/meditation_follow0/right_hz") - 118.0).abs() < 0.05);
    // Isochronic: one frequency in both ears, the level beating at 10 Hz.
    assert!((f("/isochronic10/right_hz") - f("/isochronic10/left_hz")).abs() < 0.05);
    assert!(f("/isochronic10/envelope_db_at_10hz") > 15.0);
    assert!(f("/binaural10/envelope_db_at_10hz") < 6.0);
    // Beat off: one frequency, no beating.
    assert!((f("/beat_off/right_hz") - f("/beat_off/left_hz")).abs() < 0.05);
    // The first chord's five notes stand out of what lies between them.
    for (i, hz) in [293.66, 369.99, 440.00, 554.37, 659.26].iter().enumerate() {
        assert!(f(&format!("/focus_follow0/chord_db/{i}")) > 10.0, "{hz}");
    }
    // The control value moves the brightness, and only when following is on.
    assert!(f("/focus_c08/centroid_hz") > 1.15 * f("/focus_c02/centroid_hz"));
    assert!((f("/focus_follow0/centroid_hz") - f("/focus_follow0_c02/centroid_hz")).abs() < 2.0);
    assert!(f("/meditation_c08/centroid_hz") < f("/meditation_c02/centroid_hz"));
    // The same notes at another sample rate.
    assert!((f("/focus_follow0_44100/left_hz") - 146.83).abs() < 0.05);
    assert!((f("/focus_follow0_44100/right_hz") - 162.83).abs() < 0.05);
}
```

  `left_hz` and `right_hz` are `peakHz` between the pedal minus 3 Hz and the pedal plus 1.3 times the beat plus 3 Hz. `chord_db[i]` is `bandDb` within 9 cents of note i minus the mean of `bandDb` in the two bands from 40 to 80 cents either side. The 10 dB, 15 dB, 6 dB and 1.15 bounds are the builder's (the prototype measured 22 dB for the isochronic envelope and 436 against 574 Hz for the centroid).

- [ ] **Step 2: Run it.** Expected: FAIL.
- [ ] **Step 3: Implement `eno-layers` with the pad and pedal layers**, the smoothing of the control value and of the targets as in Builder's calls, and `loadWorklets`. The melody, pulse and bed outputs stay silent until Task 4.
- [ ] **Step 4: Run the tests.** Expected: PASS.
- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: pad, pedal tone and beat between the ears, measured from offline renders"
```

### Task 4: Melody, pulse and bed

**Files:**
- Create: `app/ui/js/sound/worklet/melody.js`, `app/ui/js/sound/worklet/pulse.js`, `app/ui/js/sound/worklet/bed.js`, `app/ui/js/selftest/checks-sound-more-layers.js`
- Modify: `app/ui/js/sound/worklet/layers.js`, `app/ui/js/selftest/main-sound.js`
- Test: `app/src-tauri/tests/sound.rs`

**Interfaces:**
- Consumes: Task 3's processor and `renderLayers`.
- Produces: the three layers inside `eno-layers`; `notes_started` in the state message counts melody notes since the start; two test aids in `processorOptions`, `keep_notes` and `solo`, both off unless a check sets them.

- [ ] **Step 1: Write the failing test:**

```rust
#[test]
fn melody_pulse_and_bed_do_what_their_settings_say() {
    let r = &front().result("layers_melody_pulse_bed")["info"];
    let f = |path: &str| r.pointer(path).unwrap_or_else(|| panic!("{path}")).as_f64().unwrap();
    // 120 s, Focus defaults, follow 0: about 0.55 notes a second (66 expected, ±3 SD).
    assert!((42.0..=90.0).contains(&f("/melody/notes_follow0")));
    assert_eq!(f("/melody/notes_melody_off"), 0.0);
    assert!(f("/melody/notes_c08") > 1.3 * f("/melody/notes_c02"));
    assert_eq!(r["melody"]["every_note_in_the_scale"], true);
    assert!(f("/melody/largest_step_semitones") <= 7.0);
    assert!(f("/melody/most_sounding_at_density_1") <= 24.0);
    // Pulse at 84 beats a minute: a thump every 0.714 s; none when off.
    assert!((f("/pulse/lag_s_at_84") - 0.714).abs() < 0.01);
    assert!((f("/pulse/lag_s_at_60") - 1.0).abs() < 0.01);
    assert!(f("/pulse/low_band_db_on") - f("/pulse/low_band_db_off") > 6.0);
    // Beds: each adds what it should above 4 kHz; level follows the setting.
    assert!(f("/bed/share_above_4k/none") < 0.002);
    assert!(f("/bed/share_above_4k/white") > f("/bed/share_above_4k/pink"));
    assert!(f("/bed/share_above_4k/pink") > f("/bed/share_above_4k/brown"));
    assert!((f("/bed/alone_db/pink_level_1") - f("/bed/alone_db/pink_level_0")) - 34.0 < 1.0);
    assert!((f("/bed/alone_db/pink_level_1") - f("/bed/alone_db/pink_level_0")) - 34.0 > -1.0);
    assert!(f("/bed/ocean_swell_period_s") >= 7.0 && f("/bed/ocean_swell_period_s") <= 12.0);
}
```

  `every_note_in_the_scale` and `largest_step_semitones` come from a list of started notes that the processor keeps only when `processorOptions.keep_notes` is true (a test aid, off in the app). `low_band_db` is `bandDb` from 30 to 90 Hz with the pedal level at 0. `alone_db` is the RMS in dB of a render with `processorOptions.solo` set to `"bed"` (a second test aid: only that layer sounds; off in the app). The note counts expect 0.55 and, at control values 0.8 and 0.2, 0.64 and 0.34 notes a second; the 1.3 is the builder's bound.

- [ ] **Step 2: Run it.** Expected: FAIL.
- [ ] **Step 3: Implement the three layers** from "Sound rules", with the bed cross of 1.5 s and the 10 ms fade of a note that is dropped (Builder's calls).
- [ ] **Step 4: Run the tests.** Expected: PASS.
- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: melody, pulse and background bed, measured from offline renders"
```

### Task 5: The graph, the limiter and the ceiling

**Files:**
- Create: `app/ui/js/sound/worklet/limiter.js`, `app/ui/js/sound/engine.js`, `app/ui/js/sound/reverb.js`, `app/ui/js/sound/presets.js`, `app/ui/js/selftest/checks-sound-levels.js`
- Modify: `app/ui/js/sound/loader.js`, `app/ui/js/selftest/render.js`, `app/ui/js/selftest/main-sound.js`
- Test: `app/src-tauri/tests/sound.rs`

**Interfaces:**
- Produces: processor `eno-limiter`, one stereo input and output. It delays the signal by `LOOKAHEAD_S`, lowers the gain ahead of any sample that would pass `CEILING` (both channels share one gain; release `RELEASE_S`), then clamps to ±`CEILING`, and turns a sample that is not finite into 0. Message out four times a second: `{ type: "level", peak, rms, reduction_db, clamped, not_finite }` (`clamped` and `not_finite` count samples since the start; `peak` and `rms` are of its output).
- Produces (`reverb.js`): `impulse(ctx, seconds, seed) -> AudioBuffer`.
- Produces (`engine.js`): `createEngine(ctx, { settings, control = 0.5, seed = 1, volume = 0.4, script = [] }) -> Promise<Engine>`. `Engine`: `apply(settings)`, `setControl(value)`, `setVolume(v)`, `setMuted(on)` (a 50 ms ramp), `fadeTo(level, seconds)` (a session-level gain from 0 to 1, apart from the volume), `state()` and `level()` (the last messages), `dispose()`. It starts silent and fades in over `FADE_IN_S`. A `script` entry may also carry `volume`, `muted` or `fade: [level, seconds]`; those are scheduled on the gains at `at_s`.
- Produces (`presets.js`): `SHIPPED`: six `{ id, name, kind, settings }`, each the kind's defaults with these changes. `deep_work` (focus): none. `glass_study` (focus): glass, key 4, majpent, tone 0.7, beat 18 Hz, bed none, melody 0.55 in register 1. `light_pulse` (focus): pulse palette, key 7, mixolydian, pulse soft at 84, isochronic 12 Hz, rain bed at 0.2, melody 0.5. `organ_morning` (meditation): organ, key 5, ionian, beat 10 Hz, bed none, tone 0.45, register 0. `singing_bowls` (meditation): bowls, key 9, minpent, beat 6 Hz, brown bed at 0.25, melody 0.3 in register 0, chords every 40 s. `night_rain` (meditation): key 0, aeolian, register −1, chords every 50 s, tone 0.15, width 0.85, reverb 0.75, melody 0.1, beat 3 Hz at 0.4, rain bed at 0.4, follow 0.4. Their names are `WORDS.sound.presets` (drafts: Deep work, Glass study, Light pulse, Organ morning, Singing bowls, Night rain).
- Produces (`render.js`): `renderEngine({ settings, control, seed, volume = 1, seconds, script, sampleRate = 48000 }) -> { left, right, state, level }`.

- [ ] **Step 1: Write the failing tests:**

```rust
const CEILING: f64 = 0.7079;

#[test]
fn no_sample_passes_the_ceiling() {
    let r = &front().result("levels")["info"];
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 11); // 6 presets, 2 defaults, worst case, 2 damaged
    for c in cases {
        let name = c["name"].as_str().unwrap();
        assert!(c["peak"].as_f64().unwrap() <= CEILING + 1e-4, "{name}: {c}");
        assert_eq!(c["not_finite"], 0, "{name}");
        if name != "worst_case" {
            assert_eq!(c["clamped"], 0, "{name}");
            assert!(c["reduction_db"].as_f64().unwrap() <= 3.0, "{name}: {c}");
            let rms = c["rms_dbfs_5_to_9s"].as_f64().unwrap();
            assert!((-30.0..=-12.0).contains(&rms), "{name}: {rms}");
        }
    }
    // A square wave of amplitude 4 straight into the limiter comes out at the ceiling.
    assert!(r["limiter_alone"]["peak"].as_f64().unwrap() <= CEILING + 1e-6);
    assert!(r["limiter_alone"]["peak"].as_f64().unwrap() > CEILING - 0.01);
    assert_eq!(r["limiter_alone"]["nan_in_gives_zero_out"], true);
    // The volume only lowers: at 0.4 the peak is under 0.4^1.5 of the ceiling.
    assert!(r["volume_04"]["peak"].as_f64().unwrap() <= CEILING * 0.253 + 1e-4);
    assert!(r["volume_0"]["peak"].as_f64().unwrap() < 1e-6);
    // It starts from silence.
    assert!(r["fade_in"]["rms_first_200ms"].as_f64().unwrap()
        < 0.1 * r["fade_in"]["rms_4_to_5s"].as_f64().unwrap());
}

#[test]
fn the_same_seed_gives_the_same_sound() {
    let r = &front().result("determinism")["info"];
    assert_eq!(r["layers_largest_difference"], 0.0);
    assert!(r["engine_largest_difference"].as_f64().unwrap() <= 1e-6);
    assert!(r["other_seed_largest_difference"].as_f64().unwrap() > 0.01);
}
```

  The `levels` cases are 10 s at volume 1, control 0.5, seed 7. `worst_case` is 20 s: pulse palette, pad register 1, tone 1, width 1, reverb 1, melody density 1 in register 1, pulse soft at 120 with level 1, beat level 1, white bed at level 1, follow 1, control 1. The two damaged cases pass `{ tone: NaN, beat_hz: 1e9 }` and `null` as settings straight to `createEngine` (it normalises). `determinism` renders 10 s of Focus defaults twice with seed 7 and once with seed 8, through `renderLayers` and through `renderEngine`. The −30 to −12 dBFS range and the 3 dB of reduction are the builder's bounds.

- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement the limiter, the graph and the presets.** The limiter's gain is the smallest of `CEILING / |x|` over the look-ahead window, smoothed so that it reaches that value by the time the sample leaves the delay.
- [ ] **Step 4: Run the tests.** Expected: PASS. If `engine_largest_difference` is not within its bound, the built-in nodes differ from run to run in this web view: report the number and stop.
- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: sound graph with a limiter and a hard ceiling; levels and repeatability measured"
```

### Task 6: Changes without clicks

**Files:**
- Create: `app/ui/js/selftest/checks-sound-changes.js`
- Modify: `app/ui/js/selftest/main-sound.js`, and whichever of `app/ui/js/sound/` a failing case points at
- Test: `app/src-tauri/tests/sound.rs`

**Interfaces:**
- Consumes: `renderEngine` with `script`, `clickRatio`.

- [ ] **Step 1: Write the failing test.** Each case renders 10 s of Focus defaults (seed 7, volume 1, melody off and bed none unless the case is about them) with one scripted change at 5.0 s, and reports the larger `clickRatio` of the two channels at 5.0 s.

```rust
#[test]
fn a_change_of_any_setting_makes_no_click() {
    let r = &front().result("changes")["info"];
    let cases = r["cases"].as_object().unwrap();
    for name in [
        "palette_warm_to_glass", "key_2_to_7", "scale_lydian_to_dorian", "pad_register_0_to_1",
        "tone_0_to_1", "width_0_to_1", "reverb_0_to_1", "chord_seconds_24_to_8",
        "melody_on_to_off", "melody_off_to_on", "pulse_off_to_soft", "pulse_soft_to_off",
        "beat_binaural_to_isochronic", "beat_binaural_to_off", "beat_hz_16_to_40",
        "beat_level_0_to_1", "bed_none_to_pink", "bed_pink_to_ocean", "bed_pink_to_none",
        "bed_level_0_to_1", "follow_0_to_1_at_c1", "control_0_to_1", "control_1_to_0",
        "kind_focus_to_meditation", "preset_deep_work_to_singing_bowls",
        "volume_1_to_0", "volume_0_to_1", "mute", "unmute", "fade_to_0_in_2s",
    ] {
        let ratio = cases[name]["click_ratio"].as_f64().unwrap();
        assert!(ratio <= 2.0, "{name}: {ratio}");
    }
    assert_eq!(cases.len(), 30);
    // The measure does see a change made at once: the same render cut to zero at 5.0 s.
    assert!(r["hard_cut_click_ratio"].as_f64().unwrap() > 10.0);
    // After a mute the output is silent; after the unmute it is back.
    assert!(r["mute_rms_300ms_after"].as_f64().unwrap() < 1e-4);
    assert!(r["unmute_rms_ratio"].as_f64().unwrap() > 0.8);
    // A slider dragged fast: tone sent 60 times a second from 0 to 1 over 3 s.
    assert!(r["drag"]["largest_click_ratio"].as_f64().unwrap() <= 2.0);
    assert!((r["drag"]["bright_at_end"].as_f64().unwrap() - 1.0).abs() < 0.02);
    // The control value with no reading: sent null at 5 s after 1.0, it settles at 0.5 and stays.
    assert!((r["no_reading"]["control_at_30s"].as_f64().unwrap() - 0.5).abs() < 0.01);
    assert!(r["no_reading"]["control_at_6s"].as_f64().unwrap() > 0.8);
    assert!(r["no_reading"]["largest_click_ratio"].as_f64().unwrap() <= 2.0);
}
```

  `drag.largest_click_ratio` is the largest over the 180 change times; `bright_at_end` is from the state message 6 s after the last change, with follow 0. `{ type: "control", value: null }` means no reading.

- [ ] **Step 2: Run it.** Expected: FAIL (no result named `changes`); once the check exists, any case above 2.0 is a click in the engine.
- [ ] **Step 3: Implement the check, then fix the engine for every case that fails.** Fix the cause (a gain or a table changed at once, a voice cut) in the layer that owns it. The limit of 2.0 does not move.
- [ ] **Step 4: Run the tests.** Expected: PASS.
- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: every sound setting changes without a click, measured at the change"
```

### Task 7: The live engine: following the numbers, hidden windows, long sessions

**Files:**
- Create: `app/ui/js/sound/control.js`, `app/ui/js/sound/sound.js`, `app/ui/js/selftest/checks-sound-live.js`
- Modify: `app/ui/js/selftest/main-sound.js`, `.github/workflows/ci.yml`
- Test: `app/src-tauri/tests/sound.rs`

**Interfaces:**
- Consumes: `createEngine`; the `metrics` payload (Interfaces at the top); the harness's `selftest_burst` and `selftest-tick`.
- Produces (`control.js`): `controlFromMetrics(metrics, kind) -> number | null`: `null` when `metrics.in_baseline` is true, when the kind's z (`focus_z` for `focus`, `calm_z` for `meditation`) is `null` or missing or not finite, or when `metrics.state` is `no_reading`; otherwise `0.5 + z / 6` held to 0 to 1.
- Produces (`sound.js`): `createSound() -> Sound`. `start({ kind, settings, volume, muted, seed }) -> Promise<void>` (makes the audio context; called from the click on Start; throws for `record_only`); `onMetrics(metrics)`; `apply(settings)`; `setVolume(v)`; `setMuted(on)`; `pause()` (fades over `FADE_LOST_S`, then suspends the context); `resume() -> Promise<void>`; `stop() -> Promise<void>` (fades over `FADE_OUT_S`, then closes the context); `status() -> "off" | "running" | "paused" | "blocked"` (`blocked`: the context is not `running` though the sound was not paused); `onStatus(fn)`; `level()` and `state()` as the engine's. With no `metrics` for 5 s while running, the control value is treated as no reading (a timer, not an animation frame).

- [ ] **Step 1: Write the failing tests:**

```rust
fn no_audio_device_expected() -> bool {
    std::env::var("OPEN_ENO_TEST_EXPECT_NO_AUDIO_DEVICE").is_ok_and(|v| v == "1")
}

#[test]
fn the_control_value_comes_from_the_per_second_numbers() {
    let r = &front().result("control_from_metrics")["info"];
    let near = |name: &str, want: f64| {
        assert!((r[name].as_f64().unwrap() - want).abs() < 1e-9, "{name}");
    };
    near("focus_z_0", 0.5);
    near("focus_z_1_5", 0.75);
    near("focus_z_minus_9", 0.0);
    near("focus_z_25", 1.0);
    near("meditation_uses_calm_z_3", 1.0);
    for name in ["in_baseline", "z_null", "state_no_reading", "z_nan", "empty_object", "record_only"] {
        assert!(r[name].is_null(), "{name}");
    }
}

#[test]
fn sound_carries_on_with_the_window_hidden() {
    for run in [front(), hidden()] {
        let live = &run.result("live_sound")["info"];
        if no_audio_device_expected() {
            assert_eq!(live["no_audio_device"], true, "{live}");
            continue;
        }
        assert_eq!(live["status_after_start"], "running");
        // 8 s by the clock: the audio clock kept up and the level never dropped out.
        assert!(live["audio_seconds_in_8s"].as_f64().unwrap() > 7.5);
        assert!(live["quietest_quarter_second_rms"].as_f64().unwrap() > 1e-4);
        // Events sent by the backend moved the control value while it played.
        assert_eq!(live["ticks_received"], 40);
        assert!(live["control_after_high_ticks"].as_f64().unwrap() > 0.8);
        assert!(live["peak"].as_f64().unwrap() <= 0.7080);
        // Pause and resume, then a context suspended behind its back.
        assert_eq!(live["status_after_pause"], "paused");
        assert_eq!(live["status_after_resume"], "running");
        assert_eq!(live["status_after_outside_suspend"], "blocked");
        assert_eq!(live["status_after_second_resume"], "running");
        assert_eq!(live["status_after_stop"], "off");
        assert_eq!(live["record_only_refused"], true);
    }
    assert_eq!(hidden().result("live_sound")["info"]["page"]["before"]["visibility"], "hidden");
}

#[test]
fn twenty_minutes_of_sound_stay_bounded() {
    let r = &front().result("long_render")["info"];
    assert_eq!(r["seconds"], 1200);
    assert!(r["most_chords_sounding"].as_u64().unwrap() <= 2);
    assert!(r["most_notes_sounding"].as_u64().unwrap() <= 24);
    assert!((r["rms_db_last_minute"].as_f64().unwrap() - r["rms_db_first_minute"].as_f64().unwrap()).abs() < 3.0);
    assert!(r["peak"].as_f64().unwrap() <= 0.7080);
    assert_eq!(r["not_finite"], 0);
}

#[test]
fn nothing_in_the_sound_code_waits_for_an_animation_frame() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/js/sound");
    let mut files = 0;
    for path in walk(&dir) {
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("requestAnimationFrame"), "{}", path.display());
        assert!(!text.contains("http://") && !text.contains("https://"), "{}", path.display());
        files += 1;
    }
    assert!(files >= 12);
}
```

  `live_sound` starts the real `createSound()` on a live context with volume 0 (nothing is heard on the machine running the tests; `level()` is read before the volume), Focus defaults, seed 7. It calls `selftest_burst(40, 5)` and feeds each tick to `onMetrics` as `{ in_baseline: false, state: "neither", focus_z: 3, calm_z: 0 }`. It waits with `setTimeout`, never an animation frame. `audio_seconds_in_8s` is the change in the worklet's reported time over 8 s of `performance.now()`. If the context does not reach `running` within 3 s of `start`, the check reports `no_audio_device: true` and ends. `long_render` is `renderLayers` plus the limiter for 1200 s with Focus defaults, melody density 1, registered with a limit of 240 s. `walk` lists the `.js` files under a folder.

- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement `control.js` and `sound.js`.**
- [ ] **Step 4: Run the tests.** Expected: PASS, in the front run and the hidden run.
- [ ] **Step 5: CI.** The `app` job's test step already runs every test file. Push and read both runners. If a runner has no audio output and `live_sound` cannot reach `running`, set `OPEN_ENO_TEST_EXPECT_NO_AUDIO_DEVICE=1` for that runner only, as stage 1 did for WebGL, and record it in `docs/app/sound.md`. Every offline check must pass on both runners; one that does not is a finding.
- [ ] **Step 6: Run every check in Global Constraints, then commit.**

```bash
git add app .github/workflows/ci.yml
git commit -m "app: live sound follows the per-second numbers and carries on with the window hidden"
```

### Task 8: Presets, the sound panel, documents, and a person listens

**Files:**
- Create: `app/ui/js/sound/panel.js`, `app/ui/css/sound-panel.css`, `app/ui/js/selftest/checks-sound-panel.js`, `docs/app/sound.md`
- Create or modify: `app/ui/js/wording.js` (the `WORDS.sound` key only)
- Modify: `app/ui/js/sound/presets.js`, `app/ui/selftest-sound.html`, `app/ui/js/selftest/main-sound.js`, `mkdocs.yml`, `app/README.md`
- Test: `app/src-tauri/tests/sound.rs`

**Interfaces:**
- Produces (`presets.js`): `listPresets(saved, kind) -> Preset[]` (the shipped ones for that kind, then the user's); `savePreset(saved, name, settings) -> saved` (a new array; a name already used by the user is replaced; a shipped name is refused with an `Error` whose message is `WORDS.sound.shipped_name_taken`; a name is 1 to 40 characters after trimming); `deletePreset(saved, id) -> saved`; `parseSaved(json_text) -> saved` (anything unreadable gives `[]`; every preset's settings go through `normalise`). `saved` is what the settings file holds under `sound_presets`; this module never touches a file.
- Produces (`panel.js`): `createSoundPanel(container, { kind, settings, volume, muted, saved, onSettings(settings), onVolume(v), onMuted(on), onSaved(saved) }) -> { set({ settings, volume, muted, saved }), dispose() }`. One control per choice of design section 7, grouped as the prototype was: presets; sound (palette, key, scale, pad register, chord pace, tone, width, reverb); melody and pulse; beat between the ears (mode, frequency, level, with one line under it saying binaural needs headphones and isochronic works on speakers); background bed; following (how strongly, and five tick boxes); volume and mute. Every control is a native form element with a visible label. Every string comes from `WORDS.sound`.

- [ ] **Step 1: Write the failing test:**

```rust
#[test]
fn the_panel_and_presets_work_by_keyboard_and_survive_bad_files() {
    let p = &front().result("sound_panel")["info"];
    assert_eq!(p["controls_without_a_label"], 0);
    assert_eq!(p["controls_not_reachable_by_tab"], 0);
    assert_eq!(p["choices_of_design_section_7_missing"], serde_json::json!([]));
    assert_eq!(p["arrow_key_on_tone_changed_engine_bright"], true);
    assert_eq!(p["choosing_glass_study_set_palette"], "glass");
    assert_eq!(p["preset_did_not_change_volume"], true);
    assert_eq!(p["saved_then_parsed_equals_saved"], true);
    assert_eq!(p["shipped_name_refused"], true);
    assert_eq!(p["empty_name_refused"], true);
    assert_eq!(p["parse_of_garbage"], serde_json::json!([]));
    assert_eq!(p["parse_of_damaged_preset_is_playable"], true);
    assert_eq!(p["words_all_from_wording_file"], true);
}
```

  The check mounts the real panel on the self-test page, connected to a real engine on an offline context, and drives it with real keyboard and change events on the real elements. `choices_of_design_section_7_missing` compares the settings keys the panel can change with the list in `RANGES` plus `volume`.

- [ ] **Step 2: Run it.** Expected: FAIL.
- [ ] **Step 3: Implement the preset functions and the panel.**
- [ ] **Step 4: Run the tests.** `cargo test -- --test-threads=1`. Expected: PASS, all of `sound.rs` and `webview.rs`.
- [ ] **Step 5: Write `docs/app/sound.md` and add it to `mkdocs.yml`.** What the engine makes and from what (nothing recorded, nothing from the maker); the choices; how the control value is computed and what it does, in the terms of Global Constraints (a number computed from the signal moves the sound; nothing is claimed about a mental state); the ceiling, its number and that it is a limit on the digital signal only; how each property was measured and the values from this Mac's run; what was not shown (nobody has listened yet at the time of writing, other Macs, other output devices). Update `app/README.md` with one paragraph and the command that runs these tests.
- [ ] **Step 6: A person listens** (design section 12). Build the app (`cargo tauri build --debug`), and with a temporary page or stage 6's screens if they exist, play each shipped preset for a minute through headphones at the default volume, move every control, mute, hide the window for a minute. Write down, in the report and in `docs/app/sound.md`, who listened in general terms (no names), what was heard, and anything that clicked, jumped or was unpleasantly loud. A fault heard is fixed in the engine and gets a measured check where one can be made. If no person is available, say so in the report and leave the page's "not shown" list saying nobody has listened; do not claim it.
- [ ] **Step 7: List the wording.** Put every string of `WORDS.sound` in the report for the owner, marked as draft.
- [ ] **Step 8: Run every check in Global Constraints (including `mkdocs build --strict`), then commit.**

```bash
git add app docs/app/sound.md mkdocs.yml
git commit -m "app: sound presets and panel; sound engine documented with its measurements"
```
