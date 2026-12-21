# open-eno session app: design

Status: draft for the owner's approval (2026-12-17). Nothing in this document is built yet.
Throwaway prototypes exist outside the repository; they informed the design and are not its code.

Lines marked **(builder's call)** were decided by the writer, not by the owner, and may be changed
by the owner on reading.

## 1. Intent

A Mac app for people who own an enophone. It connects to the headset, checks the fit, runs a
focus, meditation or record-only session with music that follows the brain signal and a live view
of the brain, keeps track of how the time was spent, and saves every session as a recording that
the `open_eno` Python package reads.

Two groups use it, as the owner described them:

- headset owners who want to use the device;
- the owner and others who use the recordings for hobby tinkering and research.

The vendor's app was studied for interoperability. Its design, code, assets, sounds and wording
are not used.

## 2. Goals, non-goals, anti-goals

Goals for the first version:

1. One double-click Mac app, built for Apple silicon and Intel.
2. Connect to a paired headset with no terminal and no `sudo`.
3. A 3D fit check that shows which of the four contacts is poor and where it sits on the head.
4. Sessions of three kinds: Focus, Meditation, Record only. A chosen length or open-ended.
5. Generated music with a range of choices (palette, key, scale, melody, pulse, beat between the
   ears, background bed, how strongly it follows the signal), with saved presets.
6. Live and after-session views: time focused, time calm, the index traces, and the brain view
   of section 8.
7. Work logging: a task label and timer during the session, switchable; totals by task and by
   day; export as CSV.
8. Every session saved (saving is on by default) in the library's recording format, with markers
   for every task switch, and the app's per-second numbers in a file beside it, so that research
   code can reproduce or ignore them.

Non-goals for the first version:

- Windows, Linux, phones. (The parts are chosen so they can follow.)
- Accounts, sync, sharing, any server.
- The ten-lobe view and links between inferred areas (section 8 says why).
- Exposing the app's analysis functions in the Python package. The recording and the per-second
  metrics file are readable from Python; the functions come later.
- Playing the user's own music files, or music from any service.
- Changing anything on the headset.

Anti-goals (it would be a failure even if it worked):

- A number or picture that claims more than four sensors can support.
- A session that plays and looks fine while the signal is unusable, without saying so.
- Recorded data, or anything derived from it, leaving the machine.
- A recording that research code cannot read without the app.

## 3. Constraints

Carried over from the library design and still binding:

- The only byte ever written to the headset is `0xAA`.
- The `CSR GAIA` control service (RFCOMM channel 2) is never opened. No firmware changes.
- On macOS the app uses the native transport only. It never opens `/dev/cu.*` or `/dev/tty.*`.
- No `sudo`, in the app or in its documentation.
- No file in the repository holds a user name, a home-directory path, an email address, a
  headset's Bluetooth address or a phone model.
- No code or asset from the vendor's app or website.

New for the app:

- The app makes no network connection. Fonts, the 3D library, meshes and model weights ship
  inside it. The web view is given a content security policy that allows only the app's own
  files.
- No analytics, crash reporting or update check in the first version.
- No stand-in objects in tests. Tests run the real engine on real recordings, the real page in a
  real web view or browser, and the real headset where marked.

## 4. Approaches

Three ways to build it were put to the owner on 2026-12-17.

|Approach|For|Against|
|-|-|-|
|1. Rust backend with a web-view window (Tauri)|One app to double-click; uses the Rust library directly; Bluetooth permission belongs to the app; the prototypes' 3D and sound code carries over|Packaging and signing work; audio and 3D must be proven in the system web view|
|2. Local Python server and the user's browser|Fastest to build; easiest to modify|Owners need Python and a terminal; Bluetooth permission attaches to the terminal|
|3. Native Swift app|Most at home on a Mac|3D views and sound engine rewritten; nothing carries to other platforms|

The owner chose approach 1.

## 5. Shape of the app

```
app/
  src-tauri/        Rust: window, commands, the session engine thread
  ui/               static page: HTML, CSS, ES modules, no build step (builder's call)
    js/scene3d/     3D stage, head, brain, headset, fit view, areas view
    js/sound/       sound engine (AudioWorklet) and its controls
    js/screens/     Start, Fit, Session, Summary, Network, Log
    assets/         meshes, model weights, fonts
    vendor/three/   three.js, pinned
src/analysis/       Rust, in the library crate behind a feature `analysis` (builder's call)
scripts/model/      Python that builds the head model and writes the weights (development only)
```

The backend owns the headset, the recording and all signal processing. The page draws and makes
sound. They talk through the app framework's commands (page to backend) and events (backend to
page):

- commands: `find_headsets`, `connect`, `start_session`, `switch_task`, `add_marker`,
  `end_session`, `list_sessions`, `read_session`, `export_csv`, `save_settings`, `open_replay`
  (and, added by the session-engine plan, `load_settings` and `reveal`; that plan defines every
  command's arguments and results);
- events: `link` (state and, on failure, the reason in plain words), `contact` (four values, a
  few times a second), `trace` (down-sampled signals for the small traces), `metrics` (once a
  second: band powers, indices, state, area activity, sensor links, how much of the last window
  was usable).

One engine runs both a live headset and a replayed recording, behind the same interface, as the
library's stream and replay already do. Everything the app shows can therefore be developed and
tested from a recording.

Why the analysis lives in the library crate: the owner's second audience wants the numbers the
app showed to be reproducible. Keeping the code beside the decoder, with no app dependencies,
makes a later Python binding a small step.

## 6. Signal processing

Input: four channels at 250 Hz, in microvolts, with the library's gap and marker bookkeeping.

- **Reference.** The hardware reference is unknown, so everything is computed from reference-free
  combinations: the four-channel average reference for the brain view, and C3 and C4 against the
  mean of A1 and A2 for the indices. The one exception is the sensor links, which the owner
  decided on 2026-12-17 to compute on the four signals as the headset delivers them (filtered,
  not re-referenced). Their values therefore depend on where the hardware reference is (section
  8, "Sensor links"; section 13 item 4).
- **Filtering.** High-pass near 1 Hz, low-pass near 45 Hz, a notch at the mains frequency (60 Hz
  by default, 50 Hz as a setting). Causal filters throughout: the Summary shows the numbers the
  session showed, and those are the numbers saved. **(builder's call)**
- **Spectra.** 2 s segments, Hann window, half overlap; band power from the last 10 s, updated
  once a second. Bands: theta 4 to 8 Hz, alpha 8 to 13 Hz, beta 13 to 30 Hz.
- **Usable signal.** A segment is unusable if a contact is poor, a sample exceeds an amplitude
  limit, or samples were lost. A second with too little usable signal gets no index and no state.
  It is counted and shown as "no reading", never filled in.
- **Contact.** Per sensor, one of good, weak or off, from signal features that separate a worn,
  settled contact from an open or noisy one (broadband level, mains level, drift). Off makes the
  signal unusable; weak is used, with a warning. The thresholds have to be found with the headset
  on a head, which has not been done; until then they are provisional.
- **Focus index.** Beta power divided by the sum of alpha and theta power, mean of the two
  central channels (the engagement index of Pope, Bogart and Bartolome 1995,
  <https://doi.org/10.1016/0301-0511(95)05116-3>). **(builder's call)**
- **Calm index.** Alpha power as a share of 4 to 30 Hz power, mean of the two central channels.
  **(builder's call)**
- **Baseline.** Each session starts with a baseline period (60 s by default) during which the
  indices are measured and no state is assigned. States are judged against that session's own
  baseline, because absolute band power changes with fit and from day to day. The owner was told
  this would be the rule on 2026-12-17 and did not object; it is not an explicit choice of
  theirs.
- **State.** Each second is one of focused, calm, neither, no reading. The rule compares the
  smoothed index with the baseline and uses separate enter and leave levels so the state does not
  flicker. The shape of the rule is fixed here; its numbers (how far above baseline, how long it
  must hold) are the owner's to set, in one small, documented function. Starting numbers until
  then: enter at one baseline standard deviation above the baseline median held for 5 s, leave
  below half a standard deviation for 5 s. **(builder's call)** When both indices are above
  their levels, the session's own kind decides: focused in a Focus session, calm in a Meditation
  session; a Record-only session reports both indices and assigns no state. **(builder's call)**

These indices are conventions from the literature applied to four dry sensors. The app's wording
has to say what was computed and not that a mental state was measured. The exact sentences shown
to users are for the owner to approve.

**Amended 2026-12-17 (owner's decisions of that day).** Where this differs from the bullets
above, this holds. The details and the evidence are in the stage 2 plan, Tasks 9 and 10.

- **Two measures, the app-style one first.** The app computes and saves both, every second. Its
  default scores follow the method of the vendor's app, so that the owner's sessions can be
  compared with it: a 10 s window moved by 1 s, A1, C4 and C3 each against A2, a zero-phase
  0.5 to 45 Hz band-pass, relative power in theta, alpha, beta and 30 to 45 Hz averaged over the
  three; calm is alpha over beta counted at or above 1.3, focus is beta over theta counted at or
  above 0.4; the score is the rounded percentage of seconds at or above the level. It has no
  baseline and rejects nothing. The method was checked against the vendor's Android app; it is
  written here in our own words and built from scratch, and no code, asset or text of that app
  is in the repository. The project's own baseline-relative measure is computed and saved beside
  it and can be switched to.
- **Contact and the app-style values.** They are computed whatever the contact and saved with
  the contact classes and a flag saying whether the same 10 s was usable under this app's rule.
  A live value or state is shown only from a window that was. A session score counted over
  every second, as the vendor's method counts, is shown only together with the number of those
  seconds that were not usable. **(builder's call)**
- **The own measure, revised.** Beta for the index is 13 to 20 Hz, because activity above 20 Hz
  at the scalp is mostly muscle; power from 30 to 45 Hz is a muscle level, and a second in which
  it is more than twice its baseline level gets no state and stays out of the baseline. Focus is
  the logarithm of beta over alpha plus theta; calm is the logit of alpha's share of 4 to 20 Hz
  power, and is to be described as relative alpha. The baseline's median and spread come from
  the same 10 s series the rule tests, and need 45 seconds that pass that gate.
  **(builder's call)**
- **State rule.** The owner has delegated it to the builder. The earlier starting numbers
  labelled an hour of white noise as focused or calm 64 % of the time. The numbers are now:
  on after 10 s at or above 3.5 baseline standard deviations, off after 5 s below 2.0, and a
  state does not outlive more than 30 s without a reading. In simulation they label stationary
  noise in under 5 % of the seconds of every session (about 0.1 % on average), and a sustained
  tripling of the band's power is labelled within 20 s. They are provisional and stay in one
  documented place. **(builder's call)**
- **Saved lines.** The baseline is written once, in the line of the second it closes, and the
  sensor links in the lines of the seconds they are computed, not repeated in every line.

**Amended 2026-12-19 (owner's decisions of that day).**

- The default scores are the app-style ones. On the Summary a score reads "Calm score 73" (and
  likewise "Focus score"), with its explanation behind a small "what is this?" link. During a
  session the state is shown as its label alone, "Focused" or "Calm".
- The sentence "These are numbers computed from four sensors. They are not a measurement of how
  calm or focused you were." appears in the documentation and the README only, not on screens.
  (Changed by the owner on 2026-12-20: the sentence was taken out of the README and the
  documentation too. It is on no screen and in no document.)
- The baseline-relative measure is computed and saved alongside and can be switched to in the
  app's settings.
- The fsaverage brain model is accepted. The separate head scan ("Infinite, 3D Head Scan" by Lee
  Perry-Smith, CC BY 3.0) carries its attribution line in the app's About and credits and in the
  documentation.

## 7. Sound

The sound engine is generated, not played from files: a pad or drone, an optional melody, an
optional pulse, an optional beat between the ears (binaural, or isochronic for speakers), and a
background bed, mixed through a limiter.

- Choices: session kind, palette (warm is the default), key, scale, register, chord pace, tone,
  width, reverb, melody on or off with density and register, pulse and tempo, beat mode and
  range, bed and level, overall volume.
- Following the signal: a control value from 0 to 1 comes from the focus index in a Focus session
  and the calm index in a Meditation session, relative to baseline and smoothed. The user sets
  how strongly the sound follows it and which properties follow (brightness, melody density,
  width, beat frequency, bed level). With no reading the control value eases back to the middle
  and holds; the sound never jumps.
- Presets: named sets of all choices, saved as JSON in the app's settings, with a few shipped.
- The engine runs in an AudioWorklet, started by the user's click on Start.

The owner picked the warm palette from three and judged the fuller sound lab "good"
(2026-12-17). Nobody has yet checked the engine in the system web view.

## 8. The brain view

Four sensors, with an unknown reference, give three independent signals. A head model was built
to find out what can be inferred from them: the fsaverage brain with a three-layer head model in
MNE-Python, C3 and C4 at their standard positions, the ear sensors at TP9 and TP10, and two
inverse methods (LCMV beamformer and eLORETA). Measured on planted sources with noise:

- ten lobes collapse into five distinct estimates: left upper, right upper, left lower, right
  lower, middle;
- a source lands in the correct lobe 49 % of the time with the beamformer and 44 % with
  eLORETA; for the outer lobes the side is right 72 % of the time, the upper or lower half 72 %,
  and both together 61 % (beamformer, reading each area against its own baseline);
- links between inferred areas are projections of the same three signals: a true lagged pair is
  the strongest link in about 15 % of trials, and correcting for the overlap the method creates
  does not improve that.

The owner therefore chose, on 2026-12-17: **five merged areas showing activity only, with links
kept between the sensors.**

- **Areas.** Five nodes inside the brain in the glass head, sized and coloured by the chosen
  band's inferred power, with soft shading of each area's cortex. Each area has its own weights,
  computed from the forward model for the merged region. Measured for the five areas with the
  shipped weights (eLORETA), with a noisy source at 40 random places per area (chance is 20 %):
  the correct area is named 43 % of the time (85 of 200; by area left upper 20, right upper 19,
  left lower 13, right lower 16, middle 17 of 40), and 39 % with the sensors moved 15 mm (in the
  prototype; the build script does not repeat that run). Sources directly under C3 or C4 were
  named correctly 20 times of 20. (Amended 2026-12-19: this list first quoted the beamformer's
  45 % and 42 %, an inverse the shipped weights do not use; `docs/analysis.md`, "Area values".)
- **Middle.** It is kept, and marked in the view as the least reliable: with the shipped weights
  only 26 % of the times the model answers "middle" is the source there (31 % by share), and
  sources elsewhere are often named middle. **(builder's call)**
- **Sides.** The library's documentation records that the left and right channel labels have not
  been confirmed on a headset. The view shows sides only once that check has been done (section
  13).
- **Sensor links.** Six links between the four sensors (dwPLI, as in open-cognionics). The owner
  asked on 2026-12-17 that all link lines be drawn inside the brain, so each link runs between
  the area nodes nearest its two sensors (C3 left upper, C4 right upper, A1 left lower, A2 right
  lower); the middle area has none. The labels and caption say the links are measured between
  sensors. Values come from 40 s windows moved
  every 5 s, each needing at least 30 usable 2 s segments, as in open-cognionics; the live view
  shows no links for the first 40 s and says so. A link is drawn only when it stands above a
  null from time-shifted copies.
- **Signals the links are computed on.** The raw signals: each channel as delivered, against
  the headset's own reference, after the filters and with no re-referencing (the owner's
  decision of 2026-12-17; this design first said the four-channel average reference). The two
  were compared by simulation only; nothing below was measured on a headset. Model: the same
  fsaverage head, every cortical source an independent 1/f series, a background alpha rhythm at
  the back of the head, 2 µV of independent noise at every electrode including the reference,
  and two single sources sharing a 10 Hz rhythm a quarter cycle apart, each as strong in the
  alpha band as the background at the site above it. 500 windows of 40 s per case, alpha band,
  the null as built (40 time-shifted copies, 95th percentile of the largest of the six). The
  hardware reference was tried at the left mastoid (M1), at both mastoids linked, at the
  forehead (Fpz) and at the vertex (Cz).
  - With no lagged coupling, a given link is drawn in 1.5 % of windows on either kind of signal,
    and at least one of the six in 7 to 8 % of windows (three bands pooled; the null aims at
    5 %).
  - With one lagged pair of sources under two sensors (mean over the six pairs): on the average
    reference the true link is drawn in 99 % of windows together with 3.1 of the 5 others, and
    it is the only link drawn in 1 % of windows. On the raw signals:

    |Hardware reference at|True link drawn|Other links drawn (of 5)|Only the true link drawn|
    |-|-|-|-|
    |Fpz|99 %|0.8|48 %|
    |Cz|95 %|1.0|42 %|
    |M1|92 %|1.5|30 %|
    |Linked mastoids|98 %|2.1|11 %|

  - With sources a quarter as strong, the true link is drawn in 29 to 43 % of windows on the
    raw signals, depending on the reference site (lowest at the mastoids), and in 39 % on the
    average reference; the other links drawn are 0.15 to 0.36 and 0.47 per window.
  - Where the raw signals are worse: when one of the two sources lies under the reference site
    itself and the other under one sensor, the reference carries that source into all four
    channels. With the reference at Fpz (other source under C3) 3.4 of the 6 links are drawn,
    and at Cz (other source under C4) 3.5; the average reference draws 0.2 and 1.4.
  - Three bipolar derivations (C3−A1, C4−A2, A1−A2) were also tried: with one lagged pair
    under two sensors, 1.9 of their 3 links are drawn. Not adopted.

  So neither kind of signal draws only the real link once the head's own spreading of each
  source is in the model. Averaged over the six pairs, the raw signals draw fewer extra links
  at each of the four reference sites tried (for single pairs from 0.3 to 3.8 of 5; the
  average reference 2.6 to 3.5), unless the reference site carries a lagged source. Which case
  holds for this headset is unknown (section 13 item 4).
- **Weights.** The model is built at development time by a script in `scripts/model/`. The app
  ships only the resulting weight matrix and its provenance (versions, positions, date). MNE is
  not needed to run the app. Inverse method for the shipped weights: eLORETA, which does not
  depend on the data. **(builder's call)**
- **Wording.** A fixed caption: areas are estimated from four sensors through a standard head;
  links are between sensors.

Sensor placement is a best guess (15 mm uncertainty per sensor, a judgement). Moving the sensors
by that much changed the correct-lobe rate from 49 % to 48 %, the upper-or-lower rate from 72 %
to 67 % and the both-right rate from 61 % to 59 % (beamformer). The spacing
between the two pin sockets has not been measured on a headset.

## 9. Screens

Six screens, as in the mockups the owner called "great" (2026-12-17):

1. **Start.** Session kind, length, switches for music, visuals and saving, "Check the fit".
2. **Fit.** The 3D head with the headset on it and four contacts, each good, weak or off, with a
   line of advice for the worst one. Continue is allowed with a weak contact, with a warning.
3. **Session.** Timer, the current task with its own timer and quick switches, the live brain
   view, the index trace with the baseline marked and the time in state so far, music controls,
   "Add a marker", "End session".
4. **Summary.** Time focused, calm, neither and with no reading; longest stretch; the trace with
   the task strip under it; a table by task; the brain view card; the recording's location.
5. **Network.** The after-session brain view: band choice, a scrubber over the session, the six
   sensor links over time, values by task.
6. **Log.** By day and by task label across sessions, the list of sessions, "Export as CSV".

Look: the open-cognionics palette and type (navy ground, cobalt and amber accents, Inter and
Bricolage Grotesque), keyboard reachable, reduced motion respected.

## 10. What is saved

One folder per session, under a sessions folder the user can change (default: an `open-eno`
folder in the user's Documents). **(builder's call)**

- the library's recording, unchanged in format, with markers for session start and end, baseline
  end, each task switch and each marker the user added. Computed states are not markers; they
  are in `metrics.jsonl`. The recording is always in numbered subfolders, from `part-01`; if the
  link was lost and came back, each stretch is its own recording in the next one (`part-02`,
  ...), each readable on its own by the Python package, and `session.json` lists the parts with
  the wall-clock time each began (amended 2026-12-19, the owner's ruling: numbered parts from the
  start, so that no file is moved when the link comes back); **(builder's call)**
- `session.json`: kind, planned and actual length, sound settings, app and model versions, the
  state rule's numbers, the measure shown first, both measures' seconds in each state and the
  app-style scores, the list of tasks with their start and end sample indices;
- `metrics.jsonl`: one line a second with the values the session showed: both measures (the
  app-style values with their flag, and the baseline-relative indices, z values and state),
  band powers, usable fraction, area activity, and the baseline and the sensor links in the line
  of the second they were computed.

With saving switched off nothing is written and the session does not appear in the Log.
**(builder's call)** A recording opened for replay (a menu item, "Open a recording") is shown as
a session but saves nothing new. **(builder's call)**

The Log is built by reading these folders. There is no database. Deleting a folder removes that
session from the Log. CSV export writes one row per task stretch.

## 11. When things go wrong

- **No headset, several headsets, Bluetooth off or not permitted.** The library's errors are
  shown as a sentence that says what to do. No retry loop that hides the reason.
- **Link lost during a session.** The session pauses, the music fades, the recording is closed
  properly, and the app tries to reconnect. On return a new recording part starts in the same
  session folder and the gap is recorded as "no reading". (Amended 2026-12-19.) When the gap is
  known and at most 65 535 samples (262.14 s, the most the headset's 16-bit packet counter can
  express), the analysis goes on across it: the baseline is kept, and the state rule's own limit
  (a state does not outlive more than 30 s without a reading) applies. A longer gap, or one of
  unknown length, starts the new part with a new baseline, and its seconds have no line. A gap
  inside one link that the host clock shows to be longer than the counter can express is treated
  the same way and not shortened. **(builder's call)**
- **A baseline that does not close.** With a sensor off for a long time the baseline may close
  late or not at all. The session says so, with how many seconds with a reading it has of those
  it needs, and no text says "first minute": the screens say when the baseline closed. App-style
  values from a window in which a contact was off are saved and shown marked as not usable.
- **Poor signal.** The session continues, the state shows "no reading", and the fit can be
  checked without ending the session.
- **App quit or crash during a session.** What was recorded up to that point stays readable (the
  library already writes as it goes); the next start offers the session in the Log, marked
  unfinished.

## 12. Testing

- **Analysis.** Known synthetic signals for the filters and spectra (a sine of known amplitude
  gives its known band power), and the committed worn recordings replayed through the whole
  engine, with the per-second output compared to values computed independently in Python.
- **Model.** The build script's checks (rank, planted-source recovery, agreement with MNE's own
  implementations) run when the weights are rebuilt, not in every test run, since they need MNE
  and its data.
- **Engine.** Replay-driven sessions end to end: start, baseline, task switches, markers, a gap
  in the data, end; then read the session folder back with the Python package.
- **Page.** The real page driven in a browser against the real backend on a replay; screenshots
  of every screen read by a person or reviewer; the sound engine rendered offline and measured
  (level, no clipping, the beat between the ears equals the setting, the control value moves
  what it should).
- **Hardware.** Marked tests with a headset: connect, fit check with a contact lifted, a
  ten-minute session, power-off mid-session. A person listens to the sound and looks at the 3D
  views in the built app before the first version is called done.
- **Platforms.** Builds and device-free tests on Apple silicon and Intel in CI.

## 13. Known unknowns

1. The native Mac transport this app depends on has not yet run against a headset. The app can be
   built and tested on replays first; live use waits on that.
2. Whether AudioWorklet and the 3D views behave in the system web view as they do in Chromium.
   Checked on 2026-12-17 with a self-test that runs inside the built app (`docs/app/webview-proof.md`):
   on one Apple silicon Mac an AudioWorklet rendered the tones asked of it, three.js r128 drew
   through WebGL 2.0 at about 60 frames a second, backend events arrived in order, and a request
   to an outside address was blocked by the policy. The real scenes and the real sound engine
   have not been run there, and nobody has listened.
3. Contact thresholds, and whether the indices behave sensibly on a worn headset, need recordings
   longer than the 40 s that exist. Under the provisional thresholds the committed worn
   recording has no usable segment: of its 38 segments, sensor A2 is classed off in all 38, A1
   in 29, C4 in 16 and C3 in 2 (`tests/fixtures/analysis/worn_cues_40s.json`). So no index,
   state or link from a worn headset has been examined.
4. The headset's reference and ground positions, the socket spacing, and which channel is the
   left and which the right. The last is settled by lifting one contact at a time with the
   headset worn. The reference position now matters for the sensor links, which are computed
   on the raw signals (section 8): in simulation the number of links drawn beyond the real one
   ran from 0.8 to 2.1 of 5 across four candidate sites, and a lagged source under the
   reference site itself drew 3.4 to 3.5 links between sensors with none of them real. No
   link value from a worn headset has been examined.
5. Distribution: an app that others can open without warnings needs an Apple Developer signing
   identity and notarisation. That is the owner's account and decision. Until then the app is
   built locally.
6. The two measures (added 2026-12-17). Not verified on the headset: whether its central sensors
   show any alpha change between open and closed eyes (the one published test of a dry headphone
   with these four sites, a different product referenced to Cz, found none at the central site,
   <https://doi.org/10.3390/s24248108>); every number of the state rule and of the muscle gate,
   which were chosen on simulated noise; and what size of change in a worn recording the rule
   responds to. For the app-style scores: the exact band-edge bins and the upper edge of the
   highest band could not be settled and are builder's choices; no score computed here has been
   compared with one the vendor's app showed for the same session; and the method gives a
   headset lying on a desk a calm score of 99 and white noise a focus score of 100, so its
   numbers mean nothing without the contact flag.

## 14. Left to the builder

- Crate and module layout inside the shapes of section 5; event payload fields; file names.
- Filter designs and exact window lengths within section 6.
- How presets and settings are stored; the shipped presets start from the sound-lab
  prototype's six.
- The 3D drawing details, within what the prototypes showed.
- Order of work, except that item 2 of section 13 comes first.
