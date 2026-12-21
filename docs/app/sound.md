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

What is left is the message port. A message is handled on the audio thread between blocks,
and the runtime builds the object it hands over; that copy is made by the web view and cannot
be avoided while the page speaks to the processor through its port (memory shared between the
two would need a cross-origin-isolated page, which this app's pages are not).

- A control message carries one number. A session sends one a second. Its handling makes no
  counted allocation.
- A settings message carries the 20 settings. The panel sends one for each `input` event of a
  control, so a slider being dragged sends several a second and a still panel sends none. The
  handler repairs the settings again (`normalise`), which makes 5 counted calls
  (`Object.entries` once, `map` and `Object.fromEntries` twice each) and the new settings
  object.
- Posting the state and level messages makes the runtime copy them, four times a second each.

The layers pass through a delay and a generated reverb, a 35 Hz high-pass filter, the limiter,
then the fade, mute and volume gains.

## What can be chosen

`RANGES` in `settings.js` lists every choice and its range. The panel (`panel.js`) offers one
native form control for each, with a visible label.

|Group|Choices|
|-|-|
|Desk, always in view|Session kind (focus or meditation); a preset, a "Save as…" button that shows a name field, deleting one of your own (asked twice); volume (0 to 1, gain `v^1.5`, default 0.4) with its caution under it, and mute on a row of its own|
|Tone|Palette (warm, glass, organ, bowls, and `pulse`, shown as Reed), tone, reverb; behind the button: key, scale (seven), pad register, time between chords (8 to 60 s), width|
|Melody|Melody on or off, density; behind the button: register|
|Pulse|Off or soft, tempo (50 to 120); behind the button: level|
|Beat between the ears|Off, binaural or isochronic; frequency (1 to 45 Hz); behind the button: level|
|Background|None, white, pink, brown, rain, ocean; level|
|Following|How strongly the sound follows (0 to 1), a meter of the number being followed; behind the button: five tick boxes (brightness, melody density, width, beat frequency, background level)|

The six groups are six tabs under the desk (a tab list: the arrow keys move between them),
so the panel never scrolls. Each tab shows its group's main controls in two columns; a button named for the group ("More tone settings",
then "Fewer tone settings") opens the rest beside them, in a third column kept for it.
While the name field of "Save as…" is open, the desk's heading "Preset" reads "Save these
settings as". A control that does nothing at the moment is
disabled and dimmed: the melody's density and register with the melody off, tempo and level
with the pulse off, frequency and level with the beat off, the level with no background, the
five boxes with following at zero.

One rule for sliders: one with a physical unit shows its value (seconds, beats a minute, Hz,
and per cent for the volume); one without names its two ends (darker and brighter, dry and
spacious) and says them to a screen reader in its value text ("60% from Darker to Brighter").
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
is a number computed from the signal, not a reading of your state of mind, and the sound
follows that number. (The panel's note under "Following the
signal" says what the number does to the sound; this sentence about what the number is not is
written here and not on the screen.)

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
that share of 1.5 s. The fade is counted by the audio clock. On a machine that holds that clock
for a while the fade ends later than the time it should take, so after that time a stop (and
the suspension that follows a pause) looks at the level every 20 ms until it is zero, for 3 s
at most (`HELD_CLOCK_WAIT_MS` in `sound.js`); past 3 s it goes on whatever the level is, so
that a clock that never moves cannot keep a session from ending. Found on GitHub's Apple
silicon Mac, where a context was once closed with the fade half done.

### Muted is not digital zero

Beside those three gains, in a session a copy of the limiter's output always reaches the output
at a gain of one millionth (`FLOOR_GAIN` in `limits.js`, 120 dB down), past the fade, the mute
and the volume. The engine has no floor unless it is asked for one (the session asks; the
offline renders of the checks do not, so that a render at volume 0 is exactly zero), it holds
what is asked to that constant, and the volume is scaled by one less a millionth to leave room,
so the gains together still never pass 1. So in a session with the sound muted, or the volume
at 0, the samples sent to the output are not zeros: they are the sound at one millionth, with a peak at most 0.7079 millionths of full scale
(−123 dBFS; −130.4 dBFS was measured). That is less than one step of a 16-bit output (about
−96 dBFS) and at or under the noise of a 24-bit converter (about −120 dBFS at best). In sound
pressure: headphones that give 110 dB SPL at full scale, which is loud for headphones, would
give peaks of −13 dB SPL from it, under the threshold of hearing; a pair that gave 130 dB SPL
at full scale would give peaks of 7 dB SPL, about the threshold of hearing in a silent room and
well under the noise of any ordinary room. No sound that can be heard is expected from it.
This is arithmetic; nobody has listened for it.

The reason is in "A hidden window on a busy Mac" below: the web view was seen to hold back a
hidden page whose output was exactly zero. With the floor, a muted session's engine is given
the same treatment as a sounding one.

This is a limit on the digital signal. The app cannot know how loud that signal is in a pair of
headphones or speakers; that depends on the output device and the system volume.

## How it was checked

From `app/src-tauri/`:

```bash
cargo test --test sound -- --test-threads=1
```

The tests start the app three times with the page `app/ui/selftest-sound.html` (window in
front, then hidden) and `app/ui/selftest-listen.html`. The run with the window hidden makes
only the three checks the tests read from it (`determinism_repeated`, `live_sound` and
`muted_session`), and begins them once the window is hidden; why is in "The hidden run and a
busy Mac" below. The pages render the real processors and
the real graph in an `OfflineAudioContext`, measure the samples (`js/selftest/measure.js`), and
report. One check plays through the real output for 8 s, at a gain of one millionth, and one
runs a muted session. No stand-in objects are used. A fourth page,
`app/ui/selftest-live.html`, holds the live checks alone, for running them many times over; a
test starts it with the window hidden.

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

#### A render that began one block late

On 2026-12-19, with the Mac busy (load average 29), two renders of the layers with one seed
differed by 0.355. The cause was found by rendering the same thing 30 times, six at a time, and
having the processor report the context's frame at its first block:

- An `AudioWorkletNode` exists as soon as it is made, but its processor is made a little later,
  on the audio thread. Until then the node puts out silence. A render started in that gap began
  with one block (128 samples) of zeros and the same music one block late.
- It was seen in 1 of 180 renders of the layers alone (6 runs, load average 34 to 60), where
  the render was started straight after the node was made, and in none of 180 renders of the
  whole engine, where more is set up in between. The settings and the seed were not the cause:
  they are given to the processor when it is made, not sent afterwards.

Now every processor posts `ready` from its constructor, and `processorReady` in `loader.js`
waits for it: the engine waits for both of its processors before it joins the graph and begins
the fade in, live or offline, and every render of the self-test waits likewise. A render whose
processor still began after frame 0 would fail its check by name. After the change: 600 renders
of the layers and 600 of the engine in 20 runs at load average 18 to 63, all the same sample for
sample, every processor begun at frame 0.

Two checks of the panel sent a setting to the processor and waited 200 ms before rendering.
They now wait for the processor's answer to a ping sent after the setting (`settled` in
`engine.js`), which shows the setting has been applied.

For a live session the gap meant only that the music could begin a few milliseconds into the
3 s fade in rather than with it; no setting depended on the order in which messages arrived.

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

The pools of the melody and the pulse cannot be filled by any settings, so a processor of the
self-test (`pool-driver-worklet.js`) drives the engine's own classes harder. Melody: a bowl
note of 18 s every quarter second for 12 s, and 12 more in one block at 9 s. 60 were asked for,
55 started, 5 were left out with all 32 places in use. Where the oldest faded for a new one the
largest click measure was 0.899, against 0.841 where a note starts and none is taken, and 0.294
at the block of 12. Pulse: a hit every 12.5 ms (2400 beats a minute; the settings stop at 120)
for 4 s: 301 asked for, 78 started, 223 left out, never more than 16 in use. Every sample of
both was finite and neither made a counted allocation after start-up.

The two-minute render itself took 4.4 s with the window in front: 0.10 ms for a block of 128
samples, 3.7 % of the 2.67 ms a block lasts (a test requires less than half).

Beside a live engine, where messages do arrive while it runs: 2.7 s with no message made 0
counted calls, 40 control messages made 0, and 20 settings messages made 100 (5 each).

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
|Audio seconds in 8 s of wall clock, by the context's clock|7.999 s|8.001 s|
|Context clock behind the wall clock at any step|−1 to 2 ms|−3 to 0 ms|
|Quietest quarter-second, RMS|0.0262|0.0182|
|Peak|0.337|0.318|
|Ticks received of 40|40|40|
|Control value at the end|0.992|1.000|

In both, the status went running, paused, running, blocked (the context was suspended behind
the engine's back), running, off. Nothing in the sound code waits for an animation frame; a
test reads the source for that. Offline renders ran about five times slower with the window
hidden.

#### A hidden window on a busy Mac

On 2026-12-19 the hidden run failed once: the audio clock had advanced 7.27 s in 8 s while the
Mac was busy (load average 10 to 14). The check now reads the context's own clock beside the
wall clock at every step, and the loss was real, not a fault of the measuring.

|Window|Output|Load average|Runs|Context clock behind the wall clock after 8 s|
|-|-|-|-|-|
|In front|silent (volume 0)|35 to 57|3|0, 0 and 12 ms|
|Hidden|silent (volume 0)|16 to 51|10|2 and 110 ms in 2; 1.0 to 13.5 s in 8|
|Hidden, the live check alone|silent (volume 0)|24 to 52|4|−1 to 1 ms|
|Hidden|one millionth (volume 1e-4)|29 to 46|5|−1 to 2 ms|
|Hidden, the live check alone|one millionth (volume 1e-4)|23 to 65|10|−1 to 10 ms|

- The cost of the engine is not the cause. With the load average at 35, two minutes of the
  engine at its busiest rendered in 5.5 s: 0.12 ms for a block that lasts 2.67 ms.
- A hidden page's timers come about once a second. When the loss came, the page and its audio
  stopped together (in one run for 13 s): the web view holds back the whole process of a hidden
  page when the Mac is busy.
- It does not do so, in these runs, to a hidden page whose output is not exactly silent: with
  the volume at 1e-4 (a gain of one millionth, 120 dB down) the context clock stayed within
  10 ms of the wall clock in every run.
- Tauri's `backgroundThrottling: disabled` (the web view's inactive scheduling policy) was
  tried and made no difference (2.3 s behind in 8 s); it was taken out again.

So the live check now plays at volume 1e-4 instead of 0, because a session sounds, and reports
the audio seconds by the context's clock (the state messages it used before are each up to a
quarter of a second old when read). Its bound is unchanged. Before the change the hidden run
passed in 6 of 14 runs made under load; after it, in 10 of 10.

#### A machine whose audio clock runs slow

On 2026-12-20 GitHub's Intel runner failed the muted check with the window in front: 7.14 s of
audio in 8 s, and the audio clock 304, 468, 538, 640, 730, 739, 838 and 865 ms behind the wall
clock at the end of each second. That is a clock that runs slow throughout, not one hold. It is
not known why; the runner's sound device is not a real one.

The muted check now runs a second audio context beside the engine's, which the engine has no
part in and which sounds at the same floor, and reads both clocks over the same 8 s. The test
requires more than 7.5 s from the engine's context, or, where the machine's own clock loses
more than that, no less than the second context made (within 0.1 s), and more than 4 s in any
case. On this Mac both read 8.00 s.

The live check with the window hidden is read the same way since the same day: on GitHub's
Apple silicon runner the audio clock of the hidden page stood still for 0.69 s between the
third and the fifth second and then kept pace (7.32 s in 8 s), in two separate runs. Whether a
Mac in ordinary use can do this to a hidden session is not known; it is on the list of checks
by hand.

#### The hidden run and a busy Mac

Until 2026-12-20 the hidden run made every check of the page. In two of four runs of the whole
app suite it gave no report within its 300 s and the three tests that read it failed. What
was measured then (12 cores; "busy loops" are shell loops that do nothing but count):

|Run|Other load|Runs|Outcome|
|-|-|-|-|
|Hidden, every check|none (load average 5 to 8)|3|204 to 207 s, passed|
|In front, every check|none|1|about 90 s of checks|
|In front, every check|12 busy loops (load 28)|1|114 s, passed|
|Hidden, every check|12 busy loops|2|no report after 300 s, stopped in `determinism_repeated`|
|Hidden, every check|6 busy loops (load 17)|1|no report after 300 s, stopped in `engine_guards`|
|Hidden, the three checks|none|2|37 and 42 s, passed|
|Hidden, the three checks|6 busy loops|3|51 to 62 s, passed|
|Hidden, the three checks|12 busy loops|3|126 to 161 s; `determinism_repeated` took 92 and 107 s and once more than its own 120 s|

- A render in an `OfflineAudioContext` is several times slower in a hidden page than in one in
  front (`layers_melody_pulse_bed`: 3.8 s in front, 17.8 s hidden), and many times slower
  again when other programs want the processor (43 s with 6 busy loops, 84 s with 12). The
  same load slows the page in front by a quarter. The system gives a hidden page's process
  little of a busy processor.
- So the hidden run used two thirds of its time on a quiet Mac, and anything else at work on
  the Mac took it past the limit. Sixteen of its nineteen checks were read by no test.
- The app itself renders nothing offline; a session's sound is live, and the two live checks
  kept their times under every load above (14.6 to 19.2 s for `live_sound`, 17.5 to 19.3 s
  for `muted_session`).
- With every core taken by other work the 60 hidden renders of `determinism_repeated` can
  still run past that check's own 120 s (once in three runs with 12 busy loops). Neither
  limit was raised.

#### A muted session

What followed for a session: hidden, on a very busy Mac, a session muted or at volume 0 could
have had its sound engine held back for seconds. The engine therefore keeps a floor (see "Muted
is not digital zero"): muted, it puts out the sound at one millionth, as the live check above
does at volume 1e-4. The check `muted_session` starts a muted session and reads the context's
clock beside the wall clock for 8 s.

|Window|Muted output|Load average|Runs|Audio seconds in 8 s|Context clock most behind|
|-|-|-|-|-|-|
|Hidden, after the page's renders|the floor (peak −130.4 dBFS)|16 to 29|10|7.996 to 8.002|5 ms|
|Hidden, the live checks alone|the floor|19 to 39|10|7.998 to 8.002|3 ms|
|Hidden, after the page's renders|zero (no floor)|12 to 63|11|7.992 to 8.002|9 ms|

With the floor the clock kept in step in 20 of 20 hidden runs under load. The last row is the
comparison, and it must be read with care: with the floor taken out, the muted clock also kept
in step in 11 of 11 runs that day. So these runs do not show that the floor is what keeps the
clock in step; the hold-back of a silent page seen earlier (8 of 10 runs at volume 0, table
above) could not be produced again on 2026-12-19, and its conditions are not understood. The
floor rests on the earlier series, in which no run at one millionth was held back (15 of 15).

Two other checks play at volume 0 or muted (`live_guards` and `live_message_allocations`).
Their output is now the floor as well, not zero, so they are in the same case as the rows with
the floor above.

The engine also has to go on cleanly when it has been stopped and starts again, whatever
stopped it. The same check stops the context for 3 s (the engine's callback is then not called,
which is what a stall is to the engine), starts it again and takes the mute off. The music's
own time is a count of the samples the processor has made, so time that was missed is not made
up and the notes that were due in it are never played.

|Property after a 3 s stop|In front|Hidden (38 runs under load)|
|-|-|-|
|Running again after|205 ms|3 to 1033 ms (bound 3 s)|
|Music time gained less context time gained|0 s|0 s (read in the last 5 of the runs)|
|Notes started in the next 2 s (most the grid allows)|2 (10)|2 to 5 (at most 11)|
|Click measure where the sound stops and goes on|0.60|0.51 to 1.02 (bound 2)|
|Non-finite samples|none|none|

The stop here is made by the check; it stands for a stall, it is not one. Before the 3 s the
check asks the backend to show the window 3.5 s later (`selftest_window`) and hides it again
afterwards, so that a page held back while hidden would be let go by the window's return. In
these runs the page was never held during the 3 s (its timer came back after 3000 to 3003 ms),
also in 3 runs in which the window was only to be shown after 45 s.

One series is not explained. The first 6 hidden runs of this check, made while another session
was running the app's tests on the same Mac, did not end: each stopped reporting inside
`muted_session` and the run's 5 minutes ran out, without the check's own limit of 90 s being
reported, which means the page's timers were not running. It happened with the floor and
without. It has not happened since in 43 hidden runs, with the Mac loaded as heavily, with
another copy of the app running in front (2 runs), and with the code of the check the same but
for the request to show the window. Where in the check the page stopped, and why, is not known.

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
- No Mac with an Intel processor was used. The Intel build was run under Rosetta on an
  Apple-silicon Mac; see `webview-proof.md` for that run and for the fault it found.
- Allocations by the JavaScript runtime itself in the audio callback cannot be counted from
  script and were not measured; no profiler was attached.
- A full pool of the melody or the pulse was produced only by the self-test's own processor,
  not by the engine as a session runs it, where it cannot happen.
- The tests were not run on a hosted runner.
- Nothing else in the app may depend on this page's audio clock or timers to keep time. A
  hidden page's timers and audio can be held back by the system: for seconds, as measured, and
  in one series of 6 runs the page did not come back within 5 minutes. The session engine,
  which keeps the time of a session, runs in the Rust process.
- Why a hidden page with exactly silent output was held back in one series of runs and not in a
  later one is not known, and the floor was not shown to be the cause of the difference. Why 6
  hidden runs of the muted check never ended is not known either; it could not be produced
  again. That a page held back while hidden is let go when its window is shown was therefore
  not seen.
- Nobody has listened for the floor with the sound muted and the system volume at its highest.
- Offline renders in a hidden window on a busy Mac ran ten times slower (53 s for a check that
  takes 5 s). A hidden self-test run can then use up its 300 s before it reports; that is what
  happened to one run on 2026-12-19, which had passed the live check and was in `engine_guards`.
  The app itself never renders offline.
- How loud the sound is in the ear was not measured and cannot be by the app.
- Whether a binaural or isochronic beat, or the sound following the index, has any effect on a
  listener was not tested and is not claimed.
- The words of the panel (`WORDS.sound` in `app/ui/js/wording.js`) are drafts.
