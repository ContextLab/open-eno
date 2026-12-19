# Sound engine

The Mac app (`app/`) makes its soundtrack itself, in the system web view, while a session runs.
This page says what the engine makes, what can be chosen, how the per-second numbers move the
sound, what limits the level, and what was measured. The code is in `app/ui/js/sound/`.

The screens that hold the controls and the file that stores the settings belong to later
stages. This stage made the engine, the panel of controls and the presets, and checked them.

## What it makes, and from what

Everything is computed: sine waves, tables of added sine partials, and noise from a seeded
random-number generator. Nothing is recorded, no sample or file is loaded, and nothing comes
from the headset maker's app or website. The app makes no network connection.

Two AudioWorklet processors do the work. `eno-layers` makes the layers; `eno-limiter` is the
last stage that can change a sample's size before the fade, mute and volume gains.

|Layer|What it is|
|-|-|
|Pad|Chords from a progression in the chosen key and scale. Each note is several slightly detuned voices read from a wavetable; a new chord crosses in with equal power|
|Pedal tone|One low sine tone, with an optional beat (see below)|
|Melody|Single notes from the scale, started at random times; at most 24 sound at once|
|Pulse|A soft low thump and a brush of noise at the chosen tempo|
|Background|White, pink or brown noise, rain or ocean, all made from seeded noise|

A change of key moves the pedal tone's pitch to the new note as a glide: its frequency is eased
like every other property, with a time constant of 1.5 s, while the pad crosses to a new chord.

Nothing the engine does in the audio callback makes an array, a typed array, an object, a
closure or a string once the processors exist:

- Every wavetable (5 palettes, 8 partial limits, 16 brightnesses: 640) is built when the module
  is loaded.
- The pad has a pool of 8 chords, each with room for 5 notes of 3 voices. Two sound while one
  crosses into the next; more only while the harmony is changed again and again inside the 4 s
  a change takes. When all 8 are in use, a new chord waits until one has faded out. Nothing is
  cut short.
- The melody has a pool of 32 notes, each with room for 12 partials. At most 24 sound; a 25th
  makes the oldest fade over 10 ms and waits those 10 ms. The other places hold the waiting
  note and the ones fading. Were the pool ever empty, the new note would be left out and
  counted; with one note at most on each step of the grid it does not happen.
- The pulse has a pool of 16 hits (about 5 sound at the fastest tempo); were it full, a hit
  would be left out.
- The choice of a note, the chord's notes and the targets are computed into arrays and objects
  made at the start. A scripted change of settings is repaired at the start, not when applied.
- The state and level messages, posted four times a second, each reuse one object.

What is left: a settings message from the page is copied by the runtime when it arrives and
repaired (`normalise`) in the message handler, which runs on the audio thread between blocks,
once for each change a person makes. Posting a message makes the runtime copy it.

The layers pass through a delay and a generated reverb, a 35 Hz high-pass filter, the limiter,
then the fade, mute and volume gains.

## What can be chosen

`RANGES` in `settings.js` lists every choice and its range. The panel (`panel.js`) offers one
native form control for each, with a visible label.

|Group|Choices|
|-|-|
|Head|Session kind (focus or meditation)|
|Desk, always in view|A preset, a "Save as…" button that shows a name field, deleting one of your own (asked twice); volume (0 to 1, gain `v^1.5`, default 0.4) with its caution under it, and mute on a row of its own|
|Tone|Palette (warm, glass, organ, bowls, and `pulse`, shown as Reed), tone, reverb; behind the button: key, scale (seven), pad register, time between chords (8 to 60 s), width|
|Melody|Melody on or off, density; behind the button: register|
|Pulse|Off or soft, tempo (50 to 120); behind the button: level|
|Beat between the ears|Off, binaural or isochronic; frequency (1 to 45 Hz); behind the button: level|
|Background|None, white, pink, brown, rain, ocean; level|
|Following|How strongly the sound follows (0 to 1), a meter of the number being followed; behind the button: five tick boxes (brightness, melody density, width, beat frequency, background level)|

Each group shows its main controls; a button named for the group ("More tone settings",
then "Fewer tone settings") opens the rest. A control that does nothing at the moment is
disabled and dimmed: the melody's density and register with the melody off, tempo and level
with the pulse off, frequency and level with the beat off, the level with no background, the
five boxes with following at zero.

One rule for sliders: one with a physical unit shows its value (seconds, beats a minute, Hz,
and per cent for the volume); one without names its two ends (darker and brighter, dry and
spacious) and says them to a screen reader in its value text ("60 % from Darker to Brighter").
No slider has both, and none has neither.

Saving is a second step. "Save as…" shows the name field with a hint; Save is disabled, and
not drawn as the main button, until a name is typed; Cancel puts the field away. When the
settings are no preset's, the list reads "Your own settings, not saved".

The meter of the number being followed is read, not moved: a flat bar with a mark in the
middle for the baseline, filled in amber from that mark to the value, with `role="meter"` and
the words "Below baseline", "At baseline" or "Above baseline" as its value text. Before the
panel is given a control value (`set({ control })`) it reads "Not running. It shows while a
session plays."; with a value of `null`, "No reading yet".

In high-contrast mode (`forced-colors`) the switches, the sliders and the meter are drawn with
the system's colours.

A binaural beat gives each ear a slightly different tone and needs headphones. An isochronic
beat makes the level of one tone rise and fall and also works on speakers.

Six presets ship (`presets.js`): Deep work, Glass study and Light pulse for focus; Organ
morning, Singing bowls and Night rain for meditation. A preset carries its session kind and
never the volume, so choosing one cannot make the sound louder. The user's own presets are a
list under `sound_presets` in the settings file; `parseSaved` reads it, gives an empty list for
anything unreadable, and repairs every preset so that it can be played. A shipped preset's name
cannot be reused, and a name has 1 to 40 characters.

Settings from anywhere go through `normalise` first: a missing or wrong-typed key takes the
kind's default, a number out of range is held to the range, a fraction where a whole number
belongs is rounded down, and an unknown key is dropped.

The record-only session kind has no sound: `createSound().start` refuses it.

## How the per-second numbers move the sound

Once a second the session engine computes numbers from the signal. `controlFromMetrics` turns
one of them into a control value: the z-score against the session's baseline (`focus_z` for a
focus session, `calm_z` for a meditation session) becomes `0.5 + z / 6`, held to 0 to 1. During
the baseline, with no reading, or when the number is missing, there is no control value.

The control value moves the sound; nothing here says anything about a state of mind. The index
is a number computed from the signal, and the sound follows that number.

- The engine eases toward a new control value with a time constant of 2 s, and toward 0.5 with
  a time constant of 6 s when there is no value. With no numbers for 5 s the engine treats the
  value as missing.
- With `e = (control − 0.5) × follow`, a focus session adds `0.9 e` to the tone, multiplies the
  melody density by `1 + 1.6 e`, the beat frequency by `1 + 0.25 e` and the background level by
  `1 − 1.2 e`, and adds `0.9 e` to the width. A meditation session reverses the sign of all but
  the width. Each of the five can be switched off, and `follow` 0 switches all of them off.
- Every property is eased over 1.5 s (the beat mode over 0.6 s), so no setting jumps.

## The limit on the level

No sample leaves the limiter above 0.7079 of full scale (−3 dBFS). The limiter looks 5 ms
ahead, lowers its gain in time for a peak, releases over 0.25 s, clamps anything that would
still pass, and puts out zero for a sample that is not a finite number.

After it come three gains, each at most 1 by construction, so none can raise the level:

- the fade and the mute move through one function (`line` in `engine.js`) that holds every
  target to 0 to 1 and ignores one that is not a number, whoever asks;
- the volume is only ever set from `volumeGain`, which is `v^1.5` of a position held to 0 to 1.

A volume that is not a finite number (null, missing, NaN, text, as a damaged settings file
could hold) becomes the default, 0.4; a number out of range is held to the range
(`repairVolume` in `limits.js`). If a start fails after its audio context was made, the context
is closed before the error is passed on. A stop fades to silence before it closes the context,
also when it comes in the middle of a pause's fade: from a partly faded level the fade takes
that share of 1.5 s.

This is a limit on the digital signal. The app cannot know how loud that signal is in a pair of
headphones or speakers; that depends on the output device and the system volume.

## How it was checked

From `app/src-tauri/`:

```bash
cargo test --test sound -- --test-threads=1
```

The tests start the app three times with the page `app/ui/selftest-sound.html` (window in
front, then hidden) and `app/ui/selftest-listen.html`. The pages render the real processors and
the real graph in an `OfflineAudioContext`, measure the samples (`js/selftest/measure.js`), and
report. One check plays through the real output for 8 s. No stand-in objects are used.

The values below are from one Mac with an Apple silicon chip, macOS 27.2.1, between 2026-12-17
and 2026-12-19, at 48 kHz unless said otherwise.

### The measuring functions

Known signals first: a 220 Hz sine read 220.0000 Hz and RMS 0.176777; two tones read a centroid
of 400.00 Hz; a 10 Hz tremolo stood 79.9 dB above its surroundings at 10 Hz and −93.3 dB at
7 Hz; pulses 0.714 s apart read 0.71400 s; a planted step read a click measure of 1206.8 and a
faded one 1.502. The click measure is the largest second difference around a moment over the
largest elsewhere; a change passes at 2.0 or less.

### Frequencies and beats

|Property|Measured|
|-|-|
|Pedal tone, focus defaults, left and right|146.832 Hz and 162.832 Hz (a 16 Hz difference)|
|Beat with control 0.8 and 0.2|16.840 Hz and 15.160 Hz|
|Pedal tone, meditation defaults|110.000 Hz and 118.000 Hz|
|Isochronic beat at 10 Hz, envelope at 10 Hz|25.3 dB|
|Binaural beat at 10 Hz, envelope at 10 Hz in each ear|4.5 dB left, −2.2 dB right (bound: under 6)|
|Beat off, envelope at 2.5, 5, 10, 20 and 40 Hz|at most 4.5 dB in either ear (bound: under 6)|
|Chord notes above their surroundings|39.1 to 64.4 dB|
|Centroid, control 0.8 over control 0.2, focus, melody off|508.0 Hz over 410.2 Hz, a ratio of 1.239|
|Centroid, meditation, control 0.8 and 0.2|298.0 Hz and 311.5 Hz|

### Melody, pulse and background

|Property|Measured|
|-|-|
|Notes started in 120 s: follow 0, melody off, control 0.8, control 0.2|81, 0, 94, 50|
|Notes outside the scale|0|
|Largest step between two notes|7 semitones|
|Most notes sounding at once|24 (bowls palette, density 1)|
|Pulse period at 84 and 60 beats a minute|0.7142 s and 1.0000 s|
|Low band with the pulse on and off|−34.9 dB and −146.8 dB|
|Share of power above 4 kHz: none, white, pink, brown|0.00002, 0.00174, 0.00038, 0.00007|
|Pink noise, level 1 against level 0|34.000 dB|
|Ocean swell period|9.14 s|

### Levels

Ten seconds of each case at volume 1, control 0.5, seed 7.

|Case|Peak|RMS from 5 to 9 s, dBFS|
|-|-|-|
|Deep work|0.372|−21.5|
|Glass study|0.430|−19.6|
|Light pulse|0.287|−23.9|
|Organ morning|0.355|−20.5|
|Singing bowls|0.211|−26.4|
|Night rain|0.205|−26.2|
|Focus defaults|0.372|−21.5|
|Meditation defaults|0.313|−22.5|
|Every level at its highest (20 s)|0.556|−19.2|
|Two damaged settings objects|0.372|−21.5|

In all of these the limiter did not have to lower its gain, clamped nothing and met no
non-finite sample. Given a square wave of size 4 by itself, it put out a peak of 0.70783 after
15.0 dB of reduction; given 9600 non-finite samples it counted them and put out zeros. At volume
0.4 the peak was 0.0940 (bound 0.1791); at volume 0 it was 0. The fade in: RMS 0.00101 in the
first 200 ms against 0.0675 from 4 to 5 s.

The same seed gave the same samples, in the layers and through the whole engine (largest
difference 0); another seed differed by up to 0.282 in the layers and 0.471 through the engine.

Scripts that ask for what no caller should (a fade to 3, to −2, to NaN, over a negative time,
a volume of 9 or NaN) gave a largest peak of 0.258. Volumes of null, undefined, NaN, text and
an object each rendered the same samples as 0.4; −0.5 rendered silence and 7 the same as 1. A
render with five changes of palette, register and key built 0 tables inside the callback.

Allocation was measured from inside the audio worklet's scope. A counter loaded by the
self-test wraps the constructors of arrays, typed arrays, array buffers, sets and maps, the
array methods that make or may grow an array (`filter`, `map`, `slice`, `concat`, `splice`,
`flat`, `flatMap`, `push`, `unshift`), the typed-array methods `subarray`, `slice`, `map` and
`filter`, and `Object.keys`, `values`, `entries`, `fromEntries`, `assign` and `create`. Before
the pools existed, two minutes of the whole engine with 86 scripted changes of settings made
6138 counted calls after the first block. Now it makes 0 (117 notes started, the pad's pool
filled, 4 chords waited). With the pad's pool filled by a change of key every 0.4 s, the
largest click measure anywhere in 24 s was 1.021. The level with no script, 0.258, is above a
third of the ceiling, so a fade gain of 3 that was not held would pass the ceiling.

The counter cannot see array and object literals, closures, strings, or what the JavaScript
runtime allocates for itself (boxed numbers, the copies of posted messages, compiled code). A
second test reads the source of `process` and of the 24 other methods and functions it
reaches and finds none of those ways of writing; it is a scan of text, not a measurement.

### Changes without a click

Thirty changes of a setting, the kind, the preset or the control value were made in the middle
of a render. The largest click measure was 1.080 (the control value from 1 to 0), where a render
with no change at all read 0.996 and a hard cut read 33.4. A drag of 180 small changes read at
most 0.944. Mute left an RMS of 0 after 300 ms. After the last number arrives, the control value was 0.922 at 6 s and 0.5077 at 30 s.

### Live sound, and the window hidden

|Property|Window in front|Window hidden|
|-|-|-|
|Audio clock after 8 s|8.021 s|8.272 s|
|Quietest quarter-second, RMS|0.0262|0.0262|
|Peak|0.337|0.334|
|Ticks received of 40|40|40|
|Control value at the end|0.992|0.995|

In both, the status went running, paused, running, blocked (the context was suspended behind
the engine's back), running, off. Nothing in the sound code waits for an animation frame; a
test reads the source for that. Offline renders ran about five times slower with the window
hidden.

Twenty minutes rendered in about 15 s: at most 2 chords and 10 notes sounding at once, RMS
−22.88 dB in the first minute and −22.95 dB in the last, peak 0.430, no non-finite sample.

### The panel and the presets

The real panel was mounted on the page with a real engine behind it. With everything switched
on and every group open it has 36 controls in view (22 as it opens; the name field, Save and
Cancel show only after "Save as…").
None lacked a visible label, none had a tab order of its own, none overlapped another or left
the panel. The Tab key, pressed 36 times, visited the 36 controls in their order on the page,
and Shift-Tab went back one. Each of the 20 settings, the five follow boxes, the session kind,
the volume and the mute switch reported a new value when its control was moved. The right-arrow
key on the tone slider gave a rendered brightness of 0.60982 against 0.6 untouched. Choosing
Glass study set the palette to glass, left the volume at 0.4 and called the volume callback 0
times. A saved preset read back equal; a shipped name and an empty name were refused; seven
kinds of unreadable file gave an empty list; three damaged presets rendered finite, with peaks
of 0.150 to 0.202. All 125 texts shown were strings of `WORDS.sound`, numbers with one of its
units, or the name typed. Of the 12 sliders, 4 show a value and 8 name their ends, and each
of the 8 says its ends in its value text. The unfilled track of a slider (`--slider-track`) has
a contrast of 5.91 against `--navy` and 4.94 against `--navy-2`.

With every parent off, all 12 dependent controls were disabled, marked `aria-disabled` and
dimmed; switched on through their own controls, none was. The delete button only opened a
question; "Keep it" kept the preset and "Delete it" deleted it. The edge of a field (the token
`--field-edge`, #6876a0) has a contrast of 3.96 against `--navy` and 3.31 against `--navy-2`,
computed from the tokens, and all 12 fields in view used it. At window sizes of 900 by 600 and
1400 by 900, as the panel opens and with everything open, no control overlapped another, left
the panel or had no size, and the panel was no wider than the window.

The web view's own pictures of the panel (`selftest_snapshot`) were taken at both sizes and
looked at by the builder while the layout was made.

The keys are real ones: a self-test command (`selftest_key`) has AppKit make the key events and
hands them to the app's own window, so the web view treats them as typing. A key event made by
a script in the page moved nothing, which the check also records. The test needs the window to
be the key window, so typing elsewhere while it runs can make it fail.

### Stopping and failed starts

On the live output, recorded just before the volume control: a stop half a second into a
pause's fade found the level at an RMS of 0.054 (0.068 before the pause), took 1247 ms, and
ended with the last 20 ms at exactly 0 and a click measure of 0. A start whose settings
could not be read was rejected and left its audio context closed.

## Listening files

`selftest-listen.html` writes 30 s of each shipped preset as a 16-bit stereo WAV at the default
volume (0.4), with the control value left alone for 10 s, then 1, then 0 from 20 s. Run it with:

```bash
OPEN_ENO_APP_SELFTEST=/path/to/a/folder OPEN_ENO_APP_SELFTEST_PAGE=selftest-listen.html \
  OPEN_ENO_APP_SELFTEST_TIMEOUT_S=300 ./target/debug/open-eno-app
```

The peaks of those files were between 0.074 and 0.109.

## Where the build differs from the plan

- Pad voices are spread by a fixed number of hertz (0.01 Hz for each unit of a palette's
  detune) and not by cents. With cents, the voices of high notes beat against each other fast
  enough to show at 10 Hz with the beat switched off (7.37 dB where the bound is 6).
- The pedal tone's second harmonic is the same in both ears. It used to differ, which put a
  20.1 dB beat at 10 Hz into one ear alone.
- The brightness rule is `exp(−(n − 1) r)` with `r = 0.95 − 0.8 b` up to `b = 0.6` and
  `0.47 exp(−6.5 (b − 0.6))` above it, read from 16 tables, so that the control value moves the
  centroid by the ratio above.
- High notes use tables with fewer partials, so that none passes half the sample rate.
- The pedal tone has a slow breath (12 %, 13 s); the thump and the brush have 50 ms tapers; the
  ocean's swell falls to zero.
- `normalise` rounds a fraction down, and the kind it is given wins over the object's.
- The palettes are in a file of their own (`palettes.js`).
- The panel offers the session kind. `lockKind: true` disables that control, for a running
  session.
- The tests keep each run's results in a folder under Cargo's target folder (`run_app_in`,
  `fresh_target_dir` in `tests/common/mod.rs`).
- An offline context delivers a message to a processor before the render starts, not during
  it. Renders that change something on the way hand the processor a timed script.

## Not shown

- Nobody has listened yet. Every statement here comes from measured samples, not from an ear.
- The `forced-colors` rules were written and counted, not seen: the mode could not be switched
  on in the test's web view. No screen reader was run; the names and value texts were read from
  the page.
- The owner has not seen the redesigned panel; its pictures were looked at by the builder
  only. The panel was not tried with a screen reader.
- Other Macs, Intel Macs, other macOS versions and other output devices (sample rates other
  than 48 kHz and 44.1 kHz, Bluetooth headphones) were not tried.
- The tests were run once as an Intel build under Rosetta on an Apple-silicon Mac
  (`cargo test --target x86_64-apple-darwin -- --test-threads=1`): all 22 sound tests passed,
  the real key presses and the web view's pictures among them. Three web-view tests failed
  there: the page's 3D check did not load its module (`Unexpected token '<'`); the cause was
  not found. No Mac with an Intel processor was used.
- Allocations by the JavaScript runtime itself in the audio callback cannot be counted from
  script and were not measured; no profiler was attached. Only the scripted path of a settings
  change was counted, not a live message.
- A melody or pulse pool that is full was not produced in a test (the code leaves the note or
  hit out); the pad's full pool was.
- The tests were not run on a hosted runner, and the page is not yet in the site's navigation
  (`mkdocs.yml`).
- How loud the sound is in the ear was not measured and cannot be by the app.
- Whether a binaural or isochronic beat, or the sound following the index, has any effect on a
  listener was not tested and is not claimed.
- The words of the panel (`WORDS.sound` in `app/ui/js/wording.js`) are drafts.
