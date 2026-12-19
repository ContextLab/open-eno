# Session App Stage 6 (Screens) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The six screens of the design (Start, Fit, Session, Summary, Network, Log), with a settings dialog, an About and credits dialog and the sound panel of stage 5, in the app's page, wired to the backend's commands and events, with the 3D fit view and brain view, every state of design section 11 shown in words, full keyboard use, reduced motion respected; each screen reviewed for its design from real pictures; a first build the owner can try on saved recordings; real screenshots in both READMEs and a user guide in the documentation.

**Architecture:** One page with no build step. `backend.js` is the only module that touches the framework; `app.js` holds the shared state and switches screens; each screen is one module that draws from that state and calls commands. Numbers shown are the backend's: totals and scores come from its summaries and sessions, and the per-second lines are added up by one pure module only to show a session while it runs, checked against the backend. The 3D views draw only in animation frames and are never the only carrier of a fact: every value in a 3D view is also in a list beside it. A self-test page mounts the same app, drives the real controls against the real backend on replayed recordings, and takes the web view's own pictures (`selftest_snapshot`).

**Tech Stack:** Plain ES modules and CSS, three.js r128 (the pinned copy in `app/ui/vendor/three/`), 2D canvas for charts, Tauri 2.13.1 commands and events, the self-test harness of stages 1 and 5 (`selftest_snapshot`, `selftest_resize`, `selftest_key`, `run_app_in`, `fresh_target_dir`), Rust integration tests; as a dev-dependency `png` 0.18.1 (already in `app/src-tauri/Cargo.lock` as a dependency of Tauri, read from the lock file on 2026-12-17), to decode the pictures in tests. Nothing new is downloaded.

**Spec:** `docs/superpowers/specs/2026-12-17-open-eno-session-app-design.md`, sections 2, 3, 5, 6 (with its amendments), 8, 9, 10, 11, 12 and 13. Also `docs/app/webview-proof.md` (what the web view does when hidden), `docs/app/sound.md` (the sound engine and panel as built), `docs/analysis.md` (what each number is), the stage-1 plan (the harness), the session-engine plan (`docs/superpowers/plans/2026-12-17-open-eno-session-app-stage-4-session-engine.md`, called Plan B below) and the stage-5 plan (sound).

The owner called the mockups of these six screens "great" and saw the 3D prototypes. The mockups' sources are not in the repository; the prototypes are in `local/prototypes/fit-view/` and `local/prototypes/network-view/` (kept out of git). Read them for layout, look and behaviour. None of their code is copied: what this plan needs from them is written in the tasks.

This plan needs Plan B, the head-model stage and stage 5 to be done, with branch `session-app-sound` merged into `session-app`. It is the last stage before live headset use.

**Amended 2026-12-19.** The commands and events are now Plan B's, name by name and field by field. The owner's decisions of 2026-12-19 are built in: the app-style scores are the default ("Calm score 73", with the explanation behind a small "what is this?" link); during a session the state is the label alone; the caution sentence is in the documentation and README only; the baseline-relative measure is saved beside and chosen in settings; the head scan's CC BY line is in the app's credits and the docs; the sound panel as refined on the sound branch is reused, and every screen gets the same design review from real pictures. The first build the owner tries runs on saved recordings. Expected numbers that came from the old analysis were re-derived or are marked to be measured.

## How the owner runs this build

The owner builds the app on their own Mac, from `app/src-tauri/`, after installing the Tauri command-line tool once (`cargo install tauri-cli --version 2.13.1 --locked`, as `app/README.md` says today):

```bash
cargo tauri dev            # builds a debug copy and opens its window
cargo tauri build --debug  # makes target/debug/bundle/macos/open-eno.app
cargo tauri build          # makes target/release/bundle/macos/open-eno.app
```

`tauri.conf.json` has no `devUrl`, so `cargo tauri dev` serves `../ui` as it is; Task 12 confirms that it does before `app/README.md` says so, and keeps the README's instructions the ones that were run. No headset is needed: on Start, "Open a recording" takes a recording folder (or a saved session's `part-01`), and "Start the session" runs a whole session from it at the chosen speed. Nothing is saved for a recording opened this way (design section 10).

## Interfaces from Plan B

Plan B is the authority. Argument names are as the page writes them. A command that fails rejects with one sentence a user can read; the page shows it in the frame's alert line. All field names below are Plan B's serde names (snake case).

**Commands**

|Command|Arguments|Returns|Plan B task|
|-|-|-|-|
|`load_settings`|none|`Settings`|Task 1 (type), Task 6 (command)|
|`save_settings`|`{ settings: Settings }`|`Settings` as stored|Task 1, Task 6|
|`open_replay`|`{ path: string or null, speed?: number }` (`null` shows the folder chooser)|`ReplayInfo` or `null` (cancelled)|Task 6|
|`start_session`|`{ args: { kind, planned_s, task, save, sound } }`|`SessionStarted`|Task 3 (`StartArgs`), Task 6|
|`switch_task`|`{ label: string or null }`|`TaskStretch`|Task 3, Task 6|
|`add_marker`|`{ text: string }`|`MarkerPlaced`|Task 3, Task 6|
|`end_session`|none|`SessionSummary`|Task 3, Task 6|
|`list_sessions`|none|`SessionList` (`{ sessions: [SessionEntry], skipped: [{ folder, reason }] }`)|Task 5, Task 6|
|`read_session`|`{ id: string }`|`SessionDetail` (`{ entry, session, metrics, longest_s, tasks, markers }`)|Task 5, Task 6|
|`export_csv`|`{ path?: string }`|`CsvWritten` (`{ path, file_name, rows }`; the page shows `file_name` only)|Task 5, Task 6|
|`reveal`|`{ id: string or null }`|`null`|Task 6|
|`find_headsets`, `connect`|not registered in this version|the live plan|none|

Types the page reads: `Settings { sessions_dir, mains_hz, baseline_s, save_sessions, measure, ui }` (`measure` `"app"` or `"own"`; `ui` is the page's own object, holding `kind`, `planned_s`, `music`, `brain_view`, `volume`, `muted`, `sound: { focus, meditation }`, `sound_presets`, `task_labels`, `replay_speed`; the page never shows `sessions_dir` whole, only its last folder name). `ReplayInfo { name, seconds, samples, lost, finished, markers, speed }`. `SessionStarted { id, saved, folder_name, baseline_s, measure, model, numbers }`. `SessionSummary { id, saved, folder_name, save_error, actual_s, ended_by, measure, baseline, baseline_end_s, seconds, scores, longest_s, parts, tasks }`. `Seconds { app: StateSeconds, own: StateSeconds, gap_without_lines }`, `StateSeconds { baseline, focused, calm, neither, no_reading, unassigned, no_index }`. `Scores { calm, focus, counted_s, not_clean_s }`. `BaselineProgress { setting_s, readings_s, needed, closed_at_s }`. `SessionEntry { id, kind, started_unix, planned_s, actual_s, finished, ended_by, parts, model, measure, seconds, scores, samples, lost, tasks, stretches }`, each stretch `{ label, start_s, end_s, state: Seconds }`. `TaskTotals { label, stretches, seconds, state, scores }`.

**Events**

|Event|Payload|Plan B task|
|-|-|-|
|`link`|`{ source: "replay" or "headset", state, reason, part }`; `state` is `connected`, `lost`, `reconnecting` or `ended`; `part` 0 in a preview|Task 3, Task 4, Task 6 (preview)|
|`contact`|`{ second, contact }`; `contact` is `null` or four of `good`, `weak`, `off`, in the order A2, A1, C4, C3; sent during a session and during the preview of an opened source|Task 3, Task 6|
|`trace`|`{ first_sample, samples_per_point, points }`, `points` of four microvolt values in the same order, every 0.5 s|Task 3|
|`metrics`|the `Metrics` line, once a second during a session (below)|Task 3|
|`session`|`{ id, phase, second, task, task_s, baseline, seconds, saved, save_error, ended_by }`; `phase` is `baseline`, `baseline_waiting`, `running`, `reconnecting` or `ended`|Task 3, Task 4|

The `metrics` line (`src/analysis/pipeline.rs`, `Metrics`): `second`, `usable_fraction`, `contact`, `band_power`, `areas`, `app` (`{ theta, alpha, beta, gamma, calm, focus }` or `null`), `app_clean`, `app_state`, `focus`, `calm`, `muscle`, `in_baseline`, `baseline` (in the line where the baseline closed only), `focus_z`, `calm_z`, `state`, `links` (in the lines where links were computed only, every fifth second from 40; the page keeps the last seen). `areas` is `null` or five bare rows `[theta, alpha, beta, total]` in µV², in the order of the weights file (`left_upper`, `right_upper`, `left_lower`, `right_lower`, `middle`), each number rounded to 4 significant figures. Those ids are internal and never shown (see Sides below). `links` is `{ window_end_s, segments, value: { theta, alpha, beta }, threshold: { theta, alpha, beta }, drawn: { theta, alpha, beta } }`, each `value` and `drawn` six entries in the order A2–A1, A2–C4, A2–C3, A1–C4, A1–C3, C4–C3.

**From the head-model stage:** only `metrics.areas`. That stage ships the weights inside the library and nothing for drawing, so where each area's node sits and which part of the brain surface is shaded for it are this plan's (Task 5, `app/ui/assets/areas-display.json`).

**From stage 5 (as built on the sound branch):** `createSound()` (`start`, `onMetrics`, `apply`, `setVolume`, `setMuted`, `pause`, `resume`, `stop`, `status`, `onStatus`) in `app/ui/js/sound/sound.js`; `createSoundPanel(container, { kind, lockKind, settings, volume, muted, saved, control, onSettings, onVolume, onMuted, onSaved })` returning `{ set, dispose }` in `panel.js`; `controlFromMetrics` in `control.js`; `defaultsFor`, `normalise` in `settings.js`; `listPresets`, `parseSaved` in `presets.js`; `WORDS.sound` in `app/ui/js/wording.js`; `app/ui/css/sound-panel.css` and the tokens in `app/ui/css/tokens.css` (navy grounds, cobalt, amber, `--field-edge`, `--slider-track`, `--space-1` to `--space-6`, `--radius-1`, `--radius-2`, the two fonts); the self-test commands `selftest_snapshot { name, region }` (a PNG of the visible part of the web view, with its pixel size and colour counts), `selftest_resize { width, height }`, `selftest_key { key, count }`, `selftest_save_png`; `register(name, fn, limitMs)`; `app/src-tauri/tests/common/mod.rs` (`run_app`, `run_app_in`, `fresh_target_dir`, `Run`).

## Amendment (2026-12-20): the engine as built

Plan B is built (through commit `584d03d`). Where this section and any line elsewhere in this plan disagree, this section holds. `docs/app/sessions.md` ("What the page can ask for") is the reference for the commands.

- **The page never supplies a place on the disk.** `open_replay({ speed? })` takes no path: the backend shows the folder chooser and returns `ReplayInfo` or `null`. `export_csv()` takes nothing: the backend shows the save panel and returns `CsvWritten` or `null`. Every line of this plan that passes `path` to either is replaced by this.
- **The sessions folder** is changed only by `choose_sessions_folder()` (returns `Settings` or `null`) and `use_default_sessions_folder()` (returns `Settings`). `save_settings` refuses settings whose `sessions_dir` differs from the stored one. Settings shows the folder's name and these two buttons, never a text field for a path.
- **Self-test commands** (registered only in a self-test run): `selftest_scenario()`, `selftest_source()`, `selftest_open_replay()`, `selftest_export_csv({ name })`, `selftest_switch_task_at({ label, second })`, `selftest_quit({ how })`. There is no `selftest_paths`: Task 1 does not add it. The checks of this plan open several recordings in one run, so Task 1 extends `selftest_open_replay` to take `{ which }`, a key (`"demo"`, `"demo_late"`, `"desk"`) looked up in the scenario's `recordings` object; a key that is not there is refused; the page still passes no path. Task 1's test names the three folders in the scenario file.
- **More fields.** The `session` event, `SessionSummary` and `session.json` carry `save_error` (a sentence, or null) and `note` (a sentence, or null); `ended_by` is one of `user`, `planned_length`, `source_ended`, `limit`, `quit`; a part may have `recorded: false` and `jumps`. The Session screen shows `save_error` as soon as it arrives (Task 11 covers it with the removed-folder case); Summary and Log show `note` and mark a part with no recording.
- **The page can miss events.** A hidden page under load was measured frozen whole, timers included, for minutes (`docs/app/webview-proof.md`). No screen may assume it saw every event. Task 2 adds a command `current_state() -> { source: ReplayInfo | null, link, contact, session: <the last session event's payload> | null }` (Rust, in `commands.rs`, read under the hub lock, no path in it) and the shell calls it on load and on every `visibilitychange` to visible, then renders from it; charts that draw history ask `read_session`-style data from the backend, or keep what they have and mark the gap, and never extrapolate. Task 11 gains a check: hide the window during a session at speed 16 for 20 s of session time, show it, and within 1 s the clock, state label, score and task timer equal `current_state()`.
- **Sound.** The sound engine is in `app/ui/js/sound/` with its panel (`panel.js`). The Session screen starts it with the session and feeds it the baseline z of the shown measure; the panel's caution sentences are not on screen (owner, 2026-12-19): they are in `docs/app/sound.md`. When the page was frozen and returns, the sound's control value is set from `current_state()`, not replayed.
- **Sentences the engine can show** are listed in the scratchpad file the controller names in the dispatch; the page shows them as given and adds none of its own about saving.

## Global Constraints

- No mock or stand-in objects in tests. Every check runs the real page in the system web view of the built app against the real backend, with a replayed recording as the source. A recording synthesized from signals with known content and written by the library's own writer is a real input; so is a sequence of values a check builds to drive a pure function whose answer it computes independently.
- Never weaken a test to make it pass. A failing check is a finding: report it with its numbers; never move a number, widen a tolerance, skip or delete a check. Bounds this plan marks as the builder's are reported and ruled on if a first run breaks them for a reason other than a bug. A value marked "to be measured" is measured, reported, and asserted only against an independent computation, never as a guessed constant.
- The app makes no network connection. Fonts, the 3D library, meshes and weights ship inside it. The content security policy is not changed. No analytics, crash reporting or update check. No Tauri plugin is added.
- Nothing from the vendor's app or website is copied: no asset, sound, image or text. The headset in the fit view is drawn in code; it carries no wordmark and no logo.
- The only byte ever written to a headset is `0xAA`; a replay writes nothing to anything. This plan opens no headset.
- No `sudo`, in the app, the READMEs or the documentation.
- No file in the repository holds a user name, a home-directory path, an email address, a headset's Bluetooth address or a phone model. This covers the screenshots: no screen shows a full path (a session is named by its folder's name, the sessions folder by its last folder name), and replay runs show no headset name.
- **Wording.** Text says what was computed, never that a mental state was measured. Every string a user reads is in `app/ui/js/wording.js`, in one object `WORDS`, under a comment saying it is a draft awaiting the owner. The sentences about "focused" and "calm" are the owner's to approve; the report lists all of `WORDS` for them. No screen module holds a sentence of its own. The owner's rulings of 2026-12-19 bind: the summary's score reads "Calm score 73" (or "Focus score 57") with the explanation behind a small "what is this?" link; during a session the state is just its label ("Focused", "Calm"); the sentence "These are numbers computed from four sensors. They are not a measurement of how calm or focused you were." appears in the documentation and the README and on no screen.
- **Baseline wording.** No text says "first minute" or otherwise assumes the baseline closed at its setting. The baseline is described by when it closed (`baseline.closed_at_s`), or, while it waits, by how many seconds with a reading it has of the 45 it needs (`baseline.readings_s`, `baseline.needed`).
- **Not trustworthy values.** An app-style value or label from a second whose `app_clean` is false is shown marked as not usable (dimmed, with `WORDS.measure.not_clean`); a score is shown with the number of its seconds that were not clean (`scores.not_clean_s` of `scores.counted_s`), as design section 6 (amended) requires.
- **Sides.** Which sensor is on the left and which on the right has not been confirmed on a headset (design section 13 item 4). Until `SIDES_CONFIRMED` in `app/ui/js/wording.js` is true (it ships false and nothing in the app changes it), no text says left or right: areas are named by their sensor, advice names the sensor, and the brain view carries a fixed line saying the sides are not confirmed.
- **Fixed caption** on every brain view (design section 8): areas are estimated from four sensors through a standard head; links are measured between sensors. The middle area is marked least reliable.
- **Credits.** The head scan is "Infinite, 3D Head Scan" by Lee Perry-Smith, CC BY 3.0; its attribution line is in the app's About dialog and in `docs/app/credits.md`, beside the fsaverage surface (FreeSurfer), three.js and the two fonts.
- A hidden or covered window gets no animation frames, while events and timers carry on. Nothing but 3D drawing may depend on animation frames; counts and timers come from the `metrics` lines, never from the page's clock.
- Without WebGL (one CI runner hands over a lost context) every screen still works: the 3D panel shows one sentence, and the lists beside it carry the same facts.
- Keyboard: every action is reachable and usable with the keyboard alone, with a visible focus ring. Reduced motion: when the system asks for it, nothing moves on its own and values change at once.
- **Design conventions** (the sound panel's, as refined on the sound branch, `docs/app/sound.md`): what is used most is first and always in view; further settings wait behind a button named for their group; a control that does nothing at the moment is disabled, dimmed and marked `aria-disabled`; a slider without a unit a person knows names its two ends in plain words; a read-only value is a meter, not a control; spacing and radii come from the tokens; a control's edge has a contrast of at least 3:1 and text at least 4.5:1 against what it sits on. The sound panel is reused as it is, not rebuilt.
- These keep passing. In `app/src-tauri/`: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test -- --test-threads=1`. At the repository root: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test --all-features`, `uv run pytest`, `uv run ruff check .`, `uv run ruff format --check .`, `uv run --group docs mkdocs build --strict`. If a fix changes anything, run all of them again.
- Documentation is updated when behaviour it describes changes. Pages under `docs/` (outside `docs/superpowers/`) and both READMEs use only `bash`, `python` or `text` code fences. Markdown tables use the minimum separator `|-|-|`.

## Design review of each screen

Every screen task (and the dialogs: settings, About, sound) has two design-review steps, done as written here:

1. **Before building:** invoke the `frontend-design:frontend-design` skill with the screen's purpose, its content (from this plan), the tokens and the sound panel's conventions above, and the mockup and prototype it follows; write down the layout it settles on (hierarchy, grouping, what is first) in the task's report.
2. **After building:** with the screen in a fixed state from a demo recording, take real pictures with `selftest_snapshot` at two window sizes, 1024 by 700 (the smallest the app allows) and 1440 by 900 (`selftest_resize`). A screen taller than the window is pictured by scrolling, one picture per window height (`<name>-1`, `<name>-2`, ...), because the snapshot holds only the visible part of the web view. **Read every picture** (open the PNG and look at it). List its weaknesses under these headings: hierarchy (is the most important thing the most prominent?), grouping, density, alignment, contrast (measured from the tokens and the computed styles: at least 3:1 for control edges and focus rings, at least 4.5:1 for text, by the formula of WCAG 2.2), and the empty, disabled and error states (each pictured once). Fix what is listed, take the pictures again, and read them again. The report gives, for each screen, the list, what was changed, and the names of the final pictures. The pictures stay under the run's folder; only Task 12's chosen ones are committed.

A check `contrast` (Task 2) computes the contrast of every text node and every control edge on the screen showing, from computed styles, and lists those below the limits; each screen task requires that list to be empty.

## Builder's calls

|Choice|Decision|Reason|
|-|-|-|
|Window pictures|`selftest_snapshot` from the sound branch (WKWebView's own snapshot of the visible web view); its pixel size is the window's inner size times `devicePixelRatio`|It exists, is tested, and includes WebGL; a screen grab from outside needs a permission the tests cannot have|
|Area names|`Upper · C3`, `Upper · C4`, `Lower · A1`, `Lower · A2`, `Middle` until the sides are confirmed|The Sides constraint|
|Area values shown|The share of the chosen band in each area's row: the band's power divided by the larger of the row's total and the sum of its three bands, as the crate's `AreaValues::share` computes it|The line holds bare rows; the share does not depend on the weights' scale|
|Bands|Theta, alpha, beta. The Network mockup also showed gamma|The analysis computes three bands for the areas and the links|
|Measure shown (amended 2026-12-19)|`Settings.measure`: `app` (the default) shows the app-style label and scores first; `own` the baseline-relative label and seconds. Both are saved; the Summary shows the other in a second row|The owner's decision|
|State during a session (amended 2026-12-19)|The label alone: "Focused", "Calm", "Neither", "No reading"; "Baseline" only for the own measure while its baseline is open|The owner's decision|
|Scores (amended 2026-12-19)|Summary: "Calm score 73" and "Focus score 57", the session kind's first; a small "what is this?" link opens the explanation and the count of not-clean seconds is beside the score|The owner's decision; design section 6 (amended)|
|Link display hold (amended 2026-12-19)|A link drawn in a window is shown until 10 s have passed with no later window drawing it: at second `t` a link is shown when a window ending in `t − 10` to `t` drew it. The Network strip shows each window as computed, without the hold|Links come every 5 s and the null threshold moves; without a hold a link at the edge flickers on and off. Two windows is the shortest hold that bridges one miss|
|Timers|The session clock and every total count `metrics` lines|The page's timers are not reliable evidence of recorded time, and the saved numbers are these lines|
|Totals|During a session `tally.js` adds up the lines for both measures; the `session` event carries the backend's own counts and a check requires the two to agree. After a session the Summary, Network and Log use the backend's `seconds`, `scores` and `stretches`|"The Summary shows the numbers the session showed"|
|Starting with a contact off|Allowed, with a sentence that seconds without that contact will show "no reading"|Design section 11: with poor signal the session continues and says so|
|Record only|No sound, no brain view, no state; the Session screen shows the clock, the task, the contacts and the share of usable signal|The approved Start mockup; design section 6|
|Recording location|The session folder's name and a "Show in Finder" button (`reveal`); never the path|The privacy rule|
|Labels (amended 2026-12-19)|A task has a label only, at most 60 characters (the field's `maxlength`; Plan B refuses longer ones). Notes are left out: Plan B has no field for them. "Edit labels" edits the quick-switch list in `Settings.ui.task_labels`|Plan B is the authority; no command changes a saved session|
|Dates|English, the computer's time zone; a stretch belongs to the day it began|Design is silent|
|Display meshes|`meshes.json` (glass head and brain) and `fit.json` (ear rings, band, contact sites) are taken as data from the prototypes, with their sources, licences and SHA-256 recorded|Design section 14: "The 3D drawing details, within what the prototypes showed". If the head-model stage ships its own, use those|
|Open a recording (amended 2026-12-19)|A button on Start, "Open a recording", calls `open_replay { path: null }` (the backend's folder chooser). Then Start shows the recording's name and length and a speed choice (1, 4 or 16 times real time, default 1), "Check the fit" and "Start the session"|With no headset in this version, a saved recording is the only source; the owner's first build runs on one|
|Settings and About|A "Settings" dialog and an "About" dialog, both opened from Start and from the Log|`measure` must be chosen somewhere; the credits must be in the app|
|Charts|2D canvas, each with a text summary beside it|No dependency; the facts must not live in a picture alone|
|Screenshot runs|Replay at 20 times real time; task switches land within about 2 s of their planned second|Reproducible in content, not to the pixel|

## Review Focus

1. A task label with commas, quotes, a line break, markup characters, or 300 characters: shown as plain text, held to 60 characters by the field, a refused one said in the alert, and read back unchanged from the exported CSV. Tasks 7 and 10.
2. A long session and a full Log (eight hours of lines, about 38 MB of `metrics.jsonl` at the analysis review's 4.7 MB an hour, read whole by `read_session`; two hundred sessions): the screens stay quick and correct; the time `read_session` takes for eight hours is measured and reported. Tasks 8 and 10.
3. The window at its smallest size (1024 by 700) with the longest strings: nothing is cut off or covers anything, and "End session" is in view. Every task's design review, and Task 12.
4. A second press before the first has answered (Start, End session, Export, Open a recording), and events that arrive for a screen that is not showing or after the session has ended: one command is sent, nothing breaks, nothing is counted twice. Task 7.
5. A session that crosses midnight or the end of a week: each stretch is counted on the day it began, and day totals add up to the session. Task 10.
6. A baseline that closes late or never, and app-style values from windows with a contact off: the screens say so in words and never say "first minute". Tasks 7 and 8.

## The demo recordings

Three session sources are made by tests, never committed, under the run's folder:

- **demo.** 300 s synthesized by `tests/common/demo.rs` from the stage-2 test signals (included with `#[path]` from the library's `tests/common/signals.rs`): every channel is `lagged_noise(1, 75000)` times 5.0; C4 and C3 also carry 6 Hz at amplitude 10, 10 Hz at 20 and 20 Hz at an amplitude by second s: 30 for 90 ≤ s < 150, otherwise 9 or 11 as `(s / 10)` is even or odd; from 200 ≤ s < 240 the 10 Hz amplitude is 60. Samples 62500 up to 70000 (seconds 251 to 280) are left out, as lost. Encoded as device packets by `encode(rows, lost) -> Vec<u8>` (the inverse of `parse_packet`), written by `RecordingWriter` with start time 1797242700.0 (Monday 14 December 2026, 10:05 UTC).
- **demo-late.** The same samples with start time 1797811080.0 (Sunday 20 December 2026, 23:58 UTC).
- **desk.** The committed `tests/fixtures/desk_6min.bin` (a real headset lying on a desk, 375 s) written the same way: the real poor-signal case.

What the analysis gives for **demo** was derived for the old pipeline and is **to be measured by the implementer and reported, not guessed**: the second the baseline closes, the seconds labelled focused and calm by each measure, the links drawn. Derived from the library's tests of the same gap shape (`a_long_gap_is_no_reading_and_is_not_filled_in`, `a_gap_costs_ten_seconds_of_app_values`): the own measure has no index from second 255 to 285 (and so no reading there once its baseline has closed), and `app` is `null` from second 251 to 289. The demo exists to make the screens show each state; if a measurement shows that it gives no focused or no calm second under either measure, that is a finding: change the demo signal (not a bound), say why in the report, and run again. The app is started with `TZ=UTC` in these tests.

---

### Task 1: Screens self-test page, pictures, demo recordings

**Files:**
- Create: `app/ui/selftest-screens.html`, `app/ui/js/selftest/main-screens.js`, `app/ui/js/selftest/drive.js`, `app/ui/js/selftest/checks-screens-harness.js`, `app/ui/js/main.js`, `app/ui/js/app.js`, `app/src-tauri/tests/common/demo.rs`, `app/src-tauri/tests/screens.rs`
- Modify: `app/ui/index.html`, `app/src-tauri/src/selftest.rs` (`PAGES` gains `selftest-screens.html`; `selftest_paths`, `selftest_checks`), `app/src-tauri/Cargo.toml` (dev-dependency `png`), `app/src-tauri/tests/common/mod.rs`

**Interfaces:**
- Consumes: the harness of stages 1 and 5 (`selftest_snapshot`, `selftest_resize`, `selftest_key`, `register(name, fn, limitMs)`, `run_app_in`, `fresh_target_dir`); Plan B's commands, registered in every run.
- Produces (Rust): command `selftest_paths() -> { demo, demo_late, desk }`, the folders named by `OPEN_ENO_APP_SELFTEST_RECORDINGS`; command `selftest_checks() -> String` (`OPEN_ENO_APP_SELFTEST_CHECKS`, which group of checks to run; default all but Task 11's two).
- Produces (Rust tests): `demo::rows() -> Vec<[f64; 4]>`, `demo::encode`, `demo::write_all(dir) -> Recordings`; in `screens.rs`: `fn front() -> &'static Run` (one shared run of `selftest-screens.html`, `TZ=UTC`, a fresh run folder from `fresh_target_dir`, whose `sessions` folder Plan B's self-test `Places` uses, limit 900 s); `Run::dir()` and `Run::sessions_dir()` (added to `tests/common/mod.rs`); `picture(name) -> (u32, u32, Vec<u8>)` (a saved PNG decoded to RGBA); `close(a: [u8; 3], b: [u8; 3], within: u8) -> bool`; `distinct_colours(rgba) -> usize`; `decode_all(decoder, bytes) -> Vec<Sample>`; `no_webgl_expected()` as in `webview.rs`. Task 11 adds `hidden()` (the same with `OPEN_ENO_APP_SELFTEST_WINDOW=hidden`), `fresh_sessions_dir(tag)`, `start_app(tag, sessions, env) -> Child`, `run_app_with(tag, sessions, env) -> Run`, `wait_for_progress(child, name)` (polls the run's `progress.json` until a check of that name has ended) and `kill(child)`; Task 10 adds `newest_csv(dir)` and `csv_rows(path) -> Vec<Vec<String>>`.
- Produces (JS): `mountApp(root, { still = false }) -> App` in `app.js` (`App`: `go(screen)`, `screen()`, `state`, `dispose()`); `index.html` and `selftest-screens.html` both hold only `<div id="app"></div>` and one module, and both call `mountApp`. `drive.js`: `el(role)` (the one element with `data-role="<role>"`, failing if none or several), `text(role)`, `click(role)`, `press(key, role)` (through `selftest_key`, real key events), `type(role, text)`, `until(fn, ms)`, `snap(name, region)` (`selftest_snapshot`, returning its answer and `devicePixelRatio`), `size(width, height)` (`selftest_resize`, then two animation frames or 500 ms). Every element a check needs carries a `data-role`.

- [ ] **Step 1: Write the failing tests** in `tests/screens.rs`:

```rust
#[test]
fn encoded_packets_decode_to_the_rows_given() {
    let rows = demo::rows();
    let bytes = demo::encode(&rows, 62500..70000);
    let mut d = open_eno::packet::Decoder::new();
    let samples = decode_all(&mut d, &bytes);
    assert_eq!(samples.len(), 75000 - 7500);
    assert_eq!(d.lost(), 7500);
    assert_eq!(samples[62500].index, 70000);
    for s in samples.iter().step_by(997) {
        for ch in 0..4 {
            assert!((s.microvolts[ch] - rows[s.index as usize][ch]).abs() < 0.06);
        }
    }
}

#[test]
fn a_snapshot_of_the_window_holds_css_and_webgl() {
    let run = front();
    let c = run.result("capture_probe");
    assert_eq!(c["pass"], true, "{c}");
    let ratio = c["info"]["device_pixel_ratio"].as_f64().unwrap();
    let (w, h, rgba) = picture("capture_probe");
    assert_eq!(w as f64, (1280.0 * ratio).round());
    assert_eq!(h as f64, (800.0 * ratio).round());
    // An amber square drawn by CSS at 100,100 to 200,200 (CSS pixels) and, when WebGL exists, stage 1's lit sphere.
    let at = |x: f64, y: f64| {
        let (x, y) = ((x * ratio) as u32, (y * ratio) as u32);
        let i = ((y * w + x) * 4) as usize;
        [rgba[i], rgba[i + 1], rgba[i + 2]]
    };
    assert!(close(at(150.0, 150.0), [0xf2, 0xb3, 0x3d], 8));
    assert!(close(at(20.0, 20.0), [0x12, 0x18, 0x26], 8));
    if !no_webgl_expected() {
        assert!(c["info"]["canvas_region_colours"].as_u64().unwrap() > 500);
    }
}

#[test]
fn both_pages_mount_the_same_app() {
    let ui = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui");
    let body = |name: &str| {
        let t = std::fs::read_to_string(ui.join(name)).unwrap();
        t[t.find("<body>").unwrap()..].replace("js/selftest/main-screens.js", "js/main.js")
    };
    assert_eq!(body("index.html"), body("selftest-screens.html"));
    assert_eq!(front().result("app_mounts")["info"]["screen"], "start");
}
```

  `capture_probe` sets the window to 1280 by 800, adds the square and a WebGL canvas to the page, calls `snap` with the canvas's rectangle as `region`, and removes them; `canvas_region_colours` is the snapshot's `region_colours`.

- [ ] **Step 2: Run them.** `cd app/src-tauri && cargo test --test screens -- --test-threads=1`. Expected: FAIL.
- [ ] **Step 3: Implement the demo recordings and the page shell.** `mountApp` shows an empty Start screen for now.
- [ ] **Step 4: Run the tests.** Expected: PASS, 3 tests. If the picture lacks the WebGL canvas, that is a finding about this web view: report what the picture shows and stop; Tasks 3 to 12 depend on it.
- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: screens self-test page; demo recordings; pictures of the window from the snapshot command"
```

### Task 2: Shell: state, screens, wording, keyboard, contrast

**Files:**
- Create: `app/ui/js/backend.js`, `app/ui/js/format.js`, `app/ui/js/model/tally.js`, `app/ui/js/model/areas.js`, `app/ui/js/screens/frame.js`, `app/ui/css/app.css`, `app/ui/js/selftest/checks-screens-shell.js`
- Modify: `app/ui/js/app.js`, `app/ui/js/wording.js` (extend: `WORDS.sound` stays as the sound branch left it), `app/ui/css/tokens.css` (extend), `app/ui/js/selftest/main-screens.js`, `app/src-tauri/tests/build.rs`
- Test: `app/src-tauri/tests/screens.rs`

**Interfaces:**
- Produces (`backend.js`): `call(command, args) -> Promise` and `on(event, fn) -> unlisten`; no other module names `window.__TAURI__`.
- Produces (`app.js`): `state` with `settings`, `source` (`null` or `ReplayInfo`), `link` (the last `link` event), `contact` (the last `contact` event), `session` (`null` or `{ id, kind, planned_s, measure, numbers, lines, stretches, phase, baseline, seconds, ended_summary }`), and `subscribe(fn)`; `go(screen, params)` for `start`, `fit`, `session`, `summary`, `network`, `log`; `open(dialog)` for `settings`, `about`, `sound`. `metrics` lines are appended to `state.session.lines` whichever screen is showing; `session` events replace `phase`, `baseline` and `seconds`.
- Produces (`frame.js`): the frame every screen sits in: a heading that takes focus when the screen changes, a `role="alert"` line for the link's `reason` and for a rejected command's sentence, and a `role="status"` line.
- Produces (`tally.js`): `tally(lines, measure) -> { focused, calm, neither, no_reading, baseline, unassigned, no_index, longest_focused, longest_calm }` (seconds; for `own` as Plan B's `summary::count` (`in_baseline` gives baseline, else `state`, `null` unassigned, `no_index` lines without `focus`); for `app` by `app_state`, `no_index` lines without `app`); `byStretch(lines, stretches, measure) -> [{ label, seconds, ...tally }]` (the line of second `n` belongs to the stretch holding session time `n − 1`); `trace(lines, kind, measure) -> [{ second, value | null, clean }]` (own: the kind's z; app: the kind's ratio, `clean` from `app_clean`).
- Produces (`model/areas.js`): `AREA_ORDER` (`left_upper`, `right_upper`, `left_lower`, `right_lower`, `middle`); `areaShares(areas, band) -> [5] | null` (`band` `theta`, `alpha` or `beta`; each row's band divided by the larger of its total and the sum of its three bands, 0 when that is not above 0; `null` when `areas` is).
- Produces (`format.js`): `clock(seconds)` (`12:48`, `1:22:10`), `span(seconds)` (`9 min 40 s`, `2 h 35 min`), `day(unix)`, `time(unix)`, `share(part, whole)` (`78%`, or a dash when whole is 0), `lastFolder(path)` (the last component, for the sessions folder).
- Produces (`tokens.css`, added to the sound branch's): `--good #3ed6c8`, `--weak` (the amber), `--off #ff6b6b`, `--focus-ring`, `--not-clean` (a dim of `--text-3`). State is never shown by colour alone: good is a circle, weak a square, off a triangle, each with its word.
- Produces (`wording.js`): `WORDS`, `SIDES_CONFIRMED = false`, `areaName(id)`. Draft sentences this plan fixes, for the owner:
  - Kinds: "Focus: music that follows the focus index while you work." "Meditation: slower music that follows the calm index." "Record only: no music or brain view. Just save the signal."
  - States: "Focused", "Calm", "Neither", "No reading", "Baseline".
  - Scores (Summary): "Calm score {n}", "Focus score {n}", the link "what is this?", and behind it: "Calm score: in {n} % of the seconds with a value, the alpha-to-beta ratio was at or above 1.3." "Focus score: in {n} % of the seconds with a value, the beta-to-theta ratio was at or above 0.4." "{k} of these {m} seconds came from a window in which a contact was off or the signal was not usable." "This score follows the method of the headset maker's app, written here in this project's own words."
  - Own measure (Summary, Settings, behind "what is this?"): "Focused: the focus index (13 to 20 Hz against 4 to 13 Hz, at the two central sensors) stayed well above this session's baseline. Calm: the share of alpha stayed well above it." "The baseline closed at {clock}." "The baseline did not close: it had {k} of the {needed} seconds with a reading it needs."
  - Baseline progress (Session): "Baseline {clock} of {clock}" while it runs to its setting; "The baseline is still collecting: {k} of {needed} seconds with a reading." once it waits; "Baseline closed at {clock}." after.
  - Not clean: "Not usable: a contact was off or the signal was unusable in this window."
  - Settings: "Measure shown first", "App-style scores (as the headset maker's app counts)", "Baseline-relative (this project's)", "Mains frequency", "Baseline length", "Save sessions", "Sessions folder", "Show in Finder".
  - Brain view: "Areas are estimated from four sensors through a standard head. Links are measured between sensors." "Middle is the least reliable area." "Which sensor sits on which side of the head has not been confirmed for this headset." "Links appear after 40 seconds of usable signal."
  - About: "open-eno, an open app for the enophone. Version {v}." and the credits: "Head model: \"Infinite, 3D Head Scan\" by Lee Perry-Smith, licensed under CC BY 3.0." "Brain surface: FreeSurfer fsaverage." "3D drawing: three.js, MIT licence." "Fonts: Inter and Bricolage Grotesque, SIL Open Font License 1.1."
  - "Recordings stay on this computer. Nothing is uploaded."
  - The sentence "These are numbers computed from four sensors. They are not a measurement of how calm or focused you were." is **not** in `WORDS` (documentation and README only).

- [ ] **Step 1: Write the failing tests:**

```rust
#[test]
fn every_screen_is_reached_and_used_by_keyboard() {
    let s = &front().result("shell")["info"];
    assert_eq!(s["screens_reached_by_keyboard"], serde_json::json!(
        ["start", "fit", "session", "summary", "network", "log"]));
    assert_eq!(s["dialogs_reached_by_keyboard"], serde_json::json!(["settings", "about", "sound"]));
    assert_eq!(s["focus_on_heading_after_each_change"], true);
    assert_eq!(s["controls_without_a_name"], serde_json::json!([]));
    assert_eq!(s["controls_tab_cannot_reach"], serde_json::json!([]));
    assert_eq!(s["focus_ring_visible"], true);
    assert_eq!(s["still_stops_transitions"], true);
    assert_eq!(s["rejected_command_sentence_in_alert"], true);
    assert_eq!(s["text_not_from_wording_file"], serde_json::json!([]));
    assert_eq!(s["left_or_right_in_text"], serde_json::json!([]));
    assert_eq!(s["first_minute_in_text"], serde_json::json!([]));
    assert_eq!(s["caution_sentence_on_a_screen"], false);
    for screen in ["start", "fit", "session", "summary", "network", "log"] {
        assert_eq!(s["contrast"][screen]["below_limits"], serde_json::json!([]), "{screen}");
    }
}

#[test]
fn the_tally_adds_up() {
    let t = &front().result("tally")["info"];
    for m in ["app", "own"] {
        assert_eq!(t[m]["parts_sum_to_lines"], true, "{m}");
        assert_eq!(t[m]["equals_backend_seconds"], true, "{m}");
        assert_eq!(t[m]["by_stretch_equals_backend_stretches"], true, "{m}");
        assert!(t[m]["longest_focused"].as_u64().unwrap() <= t[m]["focused"].as_u64().unwrap(), "{m}");
    }
    // Derived from the library's tests of the same gap shape (Plan B, Task 3).
    assert_eq!(t["own"]["no_index_covers_255_to_285"], true);
    assert_eq!(t["app_null_seconds_in_251_to_290"], serde_json::json!((251..=289).collect::<Vec<u64>>()));
    assert_eq!(t["area_shares_equal_the_crates"], true);
}
```

  Extend `page_loads_nothing_from_outside` in `tests/build.rs` to walk every `.html`, `.css` and `.js` file under `app/ui/` except `vendor/`. `shell` runs once at the end of the run, when every screen exists; until then the test fails, which is expected through Task 10. `rejected_command_sentence_in_alert` calls `read_session` with id `../x` and reads the alert. `tally` runs a whole Focus session on **demo** (speed 50, saved) through `selftest_source`, then compares `tally` and `byStretch` on the `metrics` lines it received with the last `session` event's `seconds` and with `list_sessions`' `stretches`, for both measures; the counts themselves are reported. `area_shares_equal_the_crates`: the check writes the shares it computed for the lines of seconds 60, 120 and 200 into its report, and the Rust test reads the same three lines from the session's `metrics.jsonl`, deserialises them as `Metrics` and compares with `AreaValues::share` for each band within 1e-12. `text_not_from_wording_file` walks the visible text of each screen and lists any that is neither in `WORDS`, nor a number, date, label or name from data. `first_minute_in_text` lists any visible text matching `/first minute|first 60/i`. `contrast` is described under "Design review of each screen".

- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement the shell.** Screens are placeholders with their headings.
- [ ] **Step 4: Run the tests.** Expected: `the_tally_adds_up` passes; `every_screen_is_reached_and_used_by_keyboard` fails only on what later tasks add. Say so in the report.
- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: page shell, shared state, wording in one file, totals for both measures checked against the backend"
```

### Task 3: The 3D stage, the glass head and the brain

**Files:**
- Create: `app/ui/assets/meshes.json`, `app/ui/assets/VERSION`, `app/ui/assets/CREDITS.md`, `app/ui/js/scene3d/stage.js`, `app/ui/js/scene3d/meshes.js`, `app/ui/js/scene3d/head.js`, `app/ui/js/scene3d/brain.js`, `app/ui/css/scene.css`, `app/ui/js/selftest/checks-screens-3d.js`
- Test: `app/src-tauri/tests/screens.rs`

**Interfaces:**
- Produces (`stage.js`): `createStage(container, { still, testable }) -> Stage | null` (`null` without WebGL, after putting `WORDS.no_3d` in the container). `Stage`: `scene`, `camera`, `place(direction, distance, target)`, `renderNow()` (draws at once, outside an animation frame), `project([x, y, z]) -> { x, y, behind }` in canvas pixels, `pixels() -> { width, height, data }` (needs `testable`, which keeps the drawing buffer), `still`, `onFrame(fn)`, `dispose()`. Drag turns, scroll zooms; with the canvas focused the arrow keys turn by 10 degrees, `+` and `-` zoom, `0` resets. It draws only in animation frames and once on `visibilitychange` to visible.
- Produces: `loadMeshes() -> Promise<Meshes>`; `createHead(stage, meshes)`; `createBrain(stage, meshes) -> { mesh, inside([x, y, z], room_mm) -> boolean, shade(weights, colours) }`.
- `meshes.json` holds `scale`, `head` and `brain` only. `VERSION` records where each came from, the date and the SHA-256 of each asset file; `CREDITS.md` names the head scan ("Infinite, 3D Head Scan" by Lee Perry-Smith, CC BY 3.0, registered to fsaverage), the fsaverage surface (FreeSurfer) and three.js, as the prototypes' credits do (`local/prototypes/fit-view/CREDITS.md`). The source address of the head scan and of the CC BY 3.0 licence are copied from the prototype's credits and each is opened once by hand to confirm it before it is written (they are text in the app, never fetched).

- [ ] **Step 1: Write the failing test:**

```rust
#[test]
fn the_glass_head_and_brain_are_drawn() {
    let r = front().result("stage_head_brain");
    if no_webgl_expected() {
        assert_eq!(r["info"]["no_3d_sentence_shown"], true, "{r}");
        return;
    }
    let i = &r["info"];
    assert!(i["lit_fraction"].as_f64().unwrap() > 0.10);
    assert!(i["background_fraction"].as_f64().unwrap() > 0.30);
    assert!(i["distinct_colours"].as_u64().unwrap() > 500);
    assert_eq!(i["drawn_outside_an_animation_frame"], true);
    assert_eq!(i["arrow_key_turned_the_view"], true);
    assert_eq!(i["point_in_brain_is_inside"], true);
    assert_eq!(i["point_at_scalp_is_inside"], false);
    assert_eq!(i["frames_requested_while_still"], 0);
    let png = std::fs::read(front().dir().join("stage_head_brain.png")).unwrap();
    assert!(png.len() > 20_000);
    assert_asset_sums_match_version();
}
```

  The fractions are measured as stage 1's `three_renders` measured them, on a 640 by 480 canvas. `assert_asset_sums_match_version` hashes every file in `app/ui/assets/` and finds each sum in `VERSION`. The picture is a `snap` of the canvas's region.

- [ ] **Step 2: Run it.** Expected: FAIL.
- [ ] **Step 3: Add the meshes and implement the stage, head and brain.** The head is see-through and faded back; the brain is solid, as in the prototypes' pictures.
- [ ] **Step 4: Run the test, then read `stage_head_brain.png`.** It must show a brain inside a glass head on the navy ground. Say in the report what it shows.
- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: 3D stage with the glass head and brain; drawn, measured and looked at"
```

### Task 4: The fit view and the Fit screen

**Files:**
- Create: `app/ui/assets/fit.json`, `app/ui/js/scene3d/headset.js`, `app/ui/js/scene3d/fit-view.js`, `app/ui/js/screens/fit.js`, `app/ui/js/ui/signal-strip.js`, `app/ui/css/fit.css`, `app/ui/js/selftest/checks-screens-fit.js`
- Modify: `app/ui/assets/VERSION`
- Test: `app/src-tauri/tests/screens.rs`

**Interfaces:**
- Consumes: Task 3; the `contact` and `trace` events (during the preview of an opened source, Plan B Task 6, and during a session). `fit.json` is taken as data from the fit-view prototype's `assets/fit.json` (ear-cushion rings, band profile, the four contact sites on this head mesh), recorded in `VERSION`.
- Produces: `createFitView(container, meshes, fit, opts) -> { setContact({ A2, A1, C4, C3 }), focus(sensor), reset(), stage, dispose() }`: the head with a plain headset on it (band, two cups, cushions, drawn from `fit.json`'s rings and band profile) and four contact marks coloured and shaped by state.
- Produces (`fit.js`): the screen. A heading (`WORDS.fit.heading`), the view, four cards (sensor name, where its contact is on the headset without naming a side, its state in a shape and a word), one line of advice for the worst contact (`WORDS.fit.advice[state][sensor]`), a strip of the four signals from `trace`, "Start the session" and "Back". With a weak contact the start button stays and `WORDS.fit.weak_warning` shows; with one off, `WORDS.fit.off_warning`. Before the first `contact` event of the preview, the cards say `WORDS.fit.waiting`. Pressing a card turns the view to that contact. Opened from the Session screen it is a dialog over the session with "Back to the session" only, and Escape closes it.

- [ ] **Step 1: Design review, before building** (see "Design review of each screen").
- [ ] **Step 2: Write the failing test:**

```rust
#[test]
fn the_fit_screen_shows_each_contact_as_the_backend_reports_it() {
    let r = &front().result("fit")["info"];
    // The desk recording: a real headset on a desk.
    assert_eq!(r["desk"]["cards_equal_last_contact_event"], true);
    assert!(r["desk"]["off_contacts"].as_u64().unwrap() >= 1);
    assert_eq!(r["desk"]["advice_names_the_worst_sensor"], true);
    assert_eq!(r["desk"]["off_warning_shown"], true);
    assert_eq!(r["desk"]["start_button_enabled"], true);
    // The demo recording: the cards equal what the backend's contact events say.
    assert_eq!(r["demo"]["cards_equal_last_contact_event"], true);
    assert_eq!(r["waiting_shown_before_the_first_contact"], true);
    assert_eq!(r["shape_and_word_for_every_state"], true);
    assert_eq!(r["enter_on_a_card_turned_the_view"], true);
    assert_eq!(r["signal_strip_drew_four_traces"], true);
    if !no_webgl_expected() {
        // Each contact mark has its state's colour where the view says the contact is.
        assert_eq!(r["desk"]["marks_with_wrong_colour"], serde_json::json!([]));
        assert_eq!(r["demo"]["marks_with_wrong_colour"], serde_json::json!([]));
        assert!(r["demo"]["headset_pixels"].as_u64().unwrap() > 8000);
    }
}
```

  The check opens each recording with `open_replay` (speed 20), goes to Fit, and waits for five `contact` events of the preview. The contact classes of **demo** under the provisional thresholds are reported (they were "all good" under the old plan's assumption; that is no longer asserted). A mark's colour is read from `stage.pixels()` at `stage.project` of the contact after `focus(sensor)`, and must be within 40 per channel of the state's token colour. `headset_pixels` counts pixels that differ between a render with the headset and one without.

- [ ] **Step 3: Run it.** Expected: FAIL.
- [ ] **Step 4: Implement the view and the screen.** The headset's shape is this repository's own drawing, sized to `fit.json`.
- [ ] **Step 5: Run the test.** Expected: PASS.
- [ ] **Step 6: Design review, after building:** pictures `fit_demo` and `fit_desk` at both sizes, and the waiting state; read, list, fix, picture again.
- [ ] **Step 7: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: Fit screen with the 3D headset and four contacts from the backend"
```

### Task 5: The brain view: five areas, and six links inside the brain

**Files:**
- Create: `app/ui/assets/areas-display.json`, `app/ui/js/scene3d/areas-view.js`, `app/ui/js/scene3d/links.js`, `app/ui/js/scene3d/ramp.js`, `app/ui/js/model/links-hold.js`, `app/ui/js/ui/brain-panel.js`, `app/ui/css/brain.css`, `app/ui/js/selftest/checks-screens-brain.js`
- Modify: `app/ui/assets/VERSION`, `app/ui/js/selftest/main-screens.js`
- Test: `app/src-tauri/tests/screens.rs`

**Interfaces:**
- Consumes: Task 3; `metrics.areas` (five bare rows) through `areaShares`; `metrics.links` (in the lines that carry them).
- Produces (`ramp.js`): `rampColour(v)` for v from 0 to 1 through `#4a6fe0`, `#3ed6c8`, `#f2b33d`.
- Produces (`links-hold.js`): `HOLD_S = 10`; `heldLinks(lines, t, band) -> { shown: [6 booleans], values: [6] | null, newest_window_end_s | null }` (the links of the lines up to second `t`: a pair is shown when a window ending in `t − 10` to `t` drew it, with the value of the newest such window; `null` values before the first links line).
- Produces (`app/ui/assets/areas-display.json`): `{ areas: [{ id, sensor, node: [x, y, z], label: [x, y, z] }], shade, shade_shape }`: the five areas in the order of `AREA_ORDER` (`sensor` is `C3`, `C4`, `A1`, `A2`, `null`), node and label positions in the coordinates of `meshes.json`, and `shade` a base64 array of one byte per brain vertex per area. Taken as data from `areas.nodes`, `areas.shade` and `areas.shade_shape` of the network-view prototype's `assets/model.json` (which its model script computed for these same five areas and this same brain mesh), with its source and SHA-256 added to `VERSION`. A check requires the order to match the weights file's (`docs/analysis.md`, "Area values").
- Produces (`links.js`): `LINK_ENDS`: the pair of areas each of the six sensor pairs is drawn between, by the `sensor` of `areas-display.json` (the area whose sensor is A2, A1, C4 or C3; `middle` has no sensor and is in none). `fibres(from, to, brain) -> { points, outside }`: a bundle of thin strands along a curve whose centre line lies inside the brain surface, chosen as the least bent of a set of bends that stays inside, the bundle narrowed until at most 3 in 100 of its points are outside, and those moved onto the centre line.
- Produces (`areas-view.js`): `createAreasView(container, meshes, areas, opts) -> { setValues({ shares, links }, at_once), setLinksShown(on), select(id), onSelect(fn), fibreCheck() -> { points, outside }, show(what), stage, dispose() }` (`show` takes `all`, `links` or `brain`, for the checks). Nodes inside the brain sized and coloured by share; each area's cortex softly shaded in its colour; a link is drawn only where `heldLinks` shows it, its brightness by its value; names set clear of the brain with a line to each node. Still: no moving light on the strands, no breathing nodes, values change at once.
- Produces (`brain-panel.js`): `createBrainPanel(container, { live }) -> { setBand(band), setLines(lines, t), dispose() }`: the view, three band buttons, a "Show links" switch, the fixed caption lines of Task 2, and beside the view a list of the five areas with their shares and of the six links with value and whether shown, each link named by its two sensors. Before the first links the list says `WORDS.brain.links_wait`. A line with no reading empties the area values and says `WORDS.states.no_reading`; links follow `heldLinks`.

- [ ] **Step 1: Design review, before building.**
- [ ] **Step 2: Write the failing test:**

```rust
#[test]
fn links_are_drawn_inside_the_brain_and_held_against_flicker() {
    let r = &front().result("brain_view")["info"];
    assert_eq!(r["link_ends_with_middle"], 0);
    assert_eq!(r["display_ids"], serde_json::json!(
        ["left_upper", "right_upper", "left_lower", "right_lower", "middle"]));
    assert_eq!(r["names_shown"], serde_json::json!(
        ["Upper · C3", "Upper · C4", "Lower · A1", "Lower · A2", "Middle"]));
    assert_eq!(r["list_equals_metrics_line"], true);
    assert_eq!(r["links_named_by_sensors"], true);
    assert_eq!(r["at_second_30"]["list_says_links_wait"], true);
    assert_eq!(r["at_second_120"]["links_listed_as_shown"], r["at_second_120"]["links_held_by_independent_loop"]);
    // The hold rule on a built sequence: drawn at 40, not at 45, drawn at 50, then not at 55, 60, 65.
    assert_eq!(r["hold"]["shown_seconds"], serde_json::json!((40..=60).collect::<Vec<u64>>()));
    assert_eq!(r["hold"]["dropped_at"], 61);
    assert_eq!(r["no_reading_line_empties_the_areas"], true);
    assert_eq!(r["caption_lines_present"], true);
    assert_eq!(r["band_buttons"], serde_json::json!(["theta", "alpha", "beta"]));
    if no_webgl_expected() {
        return;
    }
    assert!(r["fibres"]["points"].as_u64().unwrap() > 1000);
    assert!(r["fibres"]["outside"].as_f64().unwrap() / r["fibres"]["points"].as_f64().unwrap() <= 0.03);
    for view in ["front", "side", "top"] {
        let v = &r["all_six_links"][view];
        assert!(v["lit_pixels"].as_u64().unwrap() > 200, "{view}");
        // Seen from three sides, a link pixel is never outside the brain's outline.
        assert!(v["outside_brain_outline"].as_f64().unwrap() / v["lit_pixels"].as_f64().unwrap() <= 0.005, "{view}");
    }
    assert_eq!(r["at_second_30"]["links_only"]["front"]["lit_pixels"], 0);
    assert_eq!(r["links_switched_off"]["lit_pixels"], 0);
    assert_eq!(r["largest_share_node_is_warmest"], true);
    assert_eq!(r["nodes_with_wrong_colour"], serde_json::json!([]));
}
```

  The check runs a Focus session on **demo** through the commands (speed 20, not saved) and feeds the panel the real lines up to seconds 30 and 120. Which links the demo draws is read from its lines and reported; it is not expected. `links_held_by_independent_loop` is computed in the check by a plain loop written apart from `links-hold.js`. `hold` builds a sequence of six links lines (ends 40 to 65, one pair drawn at 40 and 50 only) and asks `heldLinks` for each second from 35 to 70. `all_six_links` draws all six links (`drawn` set for the check's own render, not from data) so the inside-the-outline measure does not depend on what the demo draws; it renders `show("links")` and compares it, pixel by pixel, with the outline from `show("brain")` at the same camera. The 0.5 % allowance is for the outline's soft edge (builder's bound).

- [ ] **Step 3: Run it.** Expected: FAIL.
- [ ] **Step 4: Implement the view, the hold and the panel.**
- [ ] **Step 5: Run the test.** Expected: PASS.
- [ ] **Step 6: Design review, after building:** pictures `brain_120` at both sizes and the state before links; five named nodes, links between outer nodes inside the brain, no text saying left or right. Read, list, fix, picture again.
- [ ] **Step 7: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: brain view with five areas and the six sensor links drawn inside the brain, held against flicker"
```

### Task 6: Start, Settings, About

**Files:**
- Create: `app/ui/js/screens/start.js`, `app/ui/js/ui/settings-dialog.js`, `app/ui/js/ui/about-dialog.js`, `app/ui/css/start.css`, `app/ui/js/selftest/checks-screens-start.js`
- Test: `app/src-tauri/tests/screens.rs`

**Interfaces:**
- Consumes: `load_settings`, `save_settings`, `open_replay`, `list_sessions`, `reveal` (Plan B Task 6); the `link` and `contact` events.
- Produces (`start.js`): the screen, most-used first. The source at the top in words: with none, `WORDS.start.no_source` ("No headset connection in this version. Open a saved recording to run a session from it.") and "Open a recording" (`open_replay { path: null }`); with a recording open, its name and length, a speed choice (1, 4, 16 times; `open_replay` again with the chosen speed) and "Open another". Three kind cards as radio buttons. Length: 15, 25, 45 minutes or "Until I stop". Switches: Music, Brain view, Save the recording (Record only turns the first two off and locks them; Save is shown disabled with `WORDS.start.replay_not_saved` while the source is a recording opened for viewing). "Check the fit" and "Start the session", enabled once a source is open. The three newest sessions, an unfinished one marked, or `WORDS.start.nothing_saved`. "Settings" and "About". `WORDS.privacy`. Every change is saved with `save_settings` (into `Settings.ui`).
- Produces (`settings-dialog.js`): the measure shown first (`Settings.measure`, two radio buttons with "what is this?" behind each), mains frequency (50 or 60), baseline length (10 to 600 s), save sessions, the sessions folder by its last folder name with "Show in Finder" (`reveal { id: null }`). Changing the measure changes only what the screens show first; both are always saved.
- Produces (`about-dialog.js`): the version, `WORDS.about.credits`, `WORDS.privacy`.

- [ ] **Step 1: Design review, before building** (Start, Settings and About).
- [ ] **Step 2: Write the failing test:**

```rust
#[test]
fn start_offers_the_choices_and_a_recording_to_run() {
    let r = &front().result("start")["info"];
    assert_eq!(r["kinds"], serde_json::json!(["focus", "meditation", "record_only"]));
    assert_eq!(r["lengths_seconds"], serde_json::json!([900, 1500, 2700, null]));
    assert_eq!(r["before_any_source"]["check_the_fit_enabled"], false);
    assert_eq!(r["before_any_source"]["says_no_source"], true);
    assert_eq!(r["before_any_source"]["offers_open_a_recording"], true);
    assert_eq!(r["after_open_replay"]["check_the_fit_enabled"], true);
    assert_eq!(r["after_open_replay"]["shows_name_not_path"], true);
    assert_eq!(r["after_open_replay"]["save_switch_disabled_and_says_why"], true);
    assert_eq!(r["speed_choice_reopened_at"], 16.0);
    assert_eq!(r["record_only_locks_music_and_brain_view"], true);
    assert_eq!(r["choices_survive_a_reload_of_settings"], true);
    assert_eq!(r["with_no_sessions"]["says_nothing_saved"], true);
    assert_eq!(r["arrow_keys_change_the_kind"], true);
    assert_eq!(r["settings"]["measure_default"], "app");
    assert_eq!(r["settings"]["measure_saved_and_read_back"], "own");
    assert_eq!(r["settings"]["folder_shown_as_last_name_only"], true);
    assert_eq!(r["about"]["credits_lines"], 4);
    assert_eq!(r["about"]["head_scan_line_present"], true);
    assert_eq!(r["whole_session_from_the_recording"]["screen_after_end"], "summary");
    assert_eq!(r["whole_session_from_the_recording"]["saved"], false);
}
```

  The check opens **demo** with `open_replay { path }` (a path from `selftest_paths`; the chooser itself is a person's check in Task 11), sets the speed to 16, and, as the owner would, presses "Start the session", lets the replay run to its end and reaches the Summary of a session that was not saved. The settings check sets `measure` to `own` and back to `app` at the end.

- [ ] **Step 3: Run it.** Expected: FAIL.
- [ ] **Step 4: Implement the screen and the two dialogs.**
- [ ] **Step 5: Run the test.** Expected: PASS.
- [ ] **Step 6: Design review, after building:** pictures of Start with no source, with **demo** open, with Record only chosen; Settings; About; at both sizes. Read, list, fix, picture again.
- [ ] **Step 7: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: Start screen with a saved recording as the source; settings and credits"
```

### Task 7: Session

**Files:**
- Create: `app/ui/js/screens/session.js`, `app/ui/js/ui/index-trace.js`, `app/ui/js/ui/task-switch.js`, `app/ui/js/ui/sound-dialog.js`, `app/ui/css/session.css`, `app/ui/js/selftest/checks-screens-session.js`
- Modify: `app/ui/js/app.js`
- Test: `app/src-tauri/tests/screens.rs`

**Interfaces:**
- Consumes: `start_session`, `switch_task`, `add_marker`, `end_session`; the `metrics`, `session`, `contact` and `link` events; `createBrainPanel`; `createSound`, `createSoundPanel`, `controlFromMetrics`; `tally`, `trace`.
- Produces (`index-trace.js`): `createIndexTrace(canvas, { kind, measure, window_seconds }) -> { set(lines, stretches, levels), dispose() }`. Own: the kind's z over time, a line at the baseline (z = 0) and one at the level where the state begins (`numbers.enter_sd`, 3.5, from `SessionStarted.numbers`), the baseline period shaded up to the second it closed. App: the kind's ratio over time with its level (0.4 or 1.3), seconds that were not clean drawn dimmed. Both: seconds with no value left empty (never joined across), and under it a strip coloured by task when `stretches` is given. It redraws when data arrives, not in animation frames. Beside it, as text: the latest value and the label.
- Produces (`task-switch.js`): `createTaskSwitch(container, { labels, onSwitch(label) })`: the current label with its own clock, one button per saved label, "New label" (a text field with `maxlength` 60; Enter adds it to `settings.ui.task_labels` and switches). Labels are always set as text.
- Produces (`sound-dialog.js`): the stage-5 panel (`createSoundPanel`, with `lockKind: true` while a session runs) in a dialog, with `sound-panel.css` as it is; the panel's meter is given `controlFromMetrics` of each line.
- Produces (`session.js`): the screen, most-used first. Kind and session clock (`clock(lines.length)`, and "of 25:00" when a length was planned); the label of the shown measure for the current second, alone (`WORDS.states`), dimmed with `WORDS.measure.not_clean` when the app-style second is not clean; "Focused for" (or "Calm for") so far; the baseline line (`WORDS.session.baseline_running`, `baseline_waiting` or `baseline_closed` from the `session` event's `baseline`); a contact summary that opens the Fit dialog; the task switch; the brain panel (when Brain view is on and the kind is not Record only); the trace; the sound line (preset name, volume, mute, "Sound settings" opening the sound dialog); "Add a marker"; "End session". Sound starts inside the click that starts the session and follows `onMetrics`. On `session` phase `reconnecting`: the clock stops, `sound.pause()`, and the alert shows the link's reason and that the app is trying again; on `baseline`, `baseline_waiting` or `running` again: `sound.resume()`. On `ended`, or after `end_session` answers: `sound.stop()` and go to Summary (for a session that was not saved, from the `SessionSummary` and the lines the page received). If `sound.status()` is `blocked`, a button brings the sound back.

- [ ] **Step 1: Design review, before building** (the Session screen and the sound dialog, reusing the panel's conventions).
- [ ] **Step 2: Write the failing test:**

```rust
#[test]
fn a_focus_session_runs_from_start_to_summary_on_the_demo_recording() {
    let r = &front().result("session_focus")["info"];
    assert_eq!(r["label_equals_app_state_at_every_second"], true);
    assert_eq!(r["label_alone_no_other_words"], true);
    assert_eq!(r["not_clean_seconds_dimmed_and_said"], true);
    assert_eq!(r["baseline_words_follow_the_session_event"], true);
    assert_eq!(r["baseline_closed_words_name_the_closing_second"], true);
    assert_eq!(r["clock_equals_lines_at_every_sample"], true);
    assert_eq!(r["task_switches_sent"], 2);
    assert_eq!(r["task_clock_restarted_on_switch"], true);
    assert_eq!(r["marker_sent"], 1);
    assert_eq!(r["time_in_state_equals_tally"], true);
    assert_eq!(r["no_reading_shown_during_the_gap"], true);
    assert_eq!(r["trace_empty_during_the_gap"], true);
    assert_eq!(r["sound_status_while_running"], "running");
    assert_eq!(r["sound_status_after_end"], "off");
    assert_eq!(r["sound_dialog_is_the_stage_5_panel"], true);
    assert_eq!(r["fit_dialog_opened_and_session_kept_counting"], true);
    assert_eq!(r["two_presses_of_end_sent_one_command"], true);
    assert_eq!(r["late_metrics_after_end_ignored"], true);
    assert_eq!(r["screen_after_end"], "summary");
    assert_eq!(r["label_with_markup_shown_as_text"], true);
    assert_eq!(r["label_field_maxlength"], 60);
    let own = &front().result("session_own")["info"];
    assert_eq!(own["label_equals_state_at_every_second"], true);
    assert_eq!(own["baseline_label_until_the_closing_second"], true);
    assert_eq!(own["trace_level_line_at"], 3.5);
}

#[test]
fn record_only_and_poor_signal_say_so() {
    let r = &front().result("session_desk")["info"];
    assert_eq!(r["kind"], "record_only");
    assert_eq!(r["brain_panel_present"], false);
    assert_eq!(r["sound_started"], false);
    assert_eq!(r["state_words_shown"], serde_json::json!([]));
    assert_eq!(r["usable_signal_line_equals_metrics"], true);
    assert_eq!(r["contact_summary_says_a_contact_is_off"], true);
    let m = &front().result("session_meditation")["info"];
    assert_eq!(m["time_in_state_word"], "calm");
    assert_eq!(m["time_in_state_equals_tally"], true);
    let w = &front().result("session_waiting")["info"];
    assert_eq!(w["waiting_words_shown_after_the_setting"], true);
    assert_eq!(w["readings_count_equals_session_event"], true);
}
```

  `session_focus` drives the real controls: Start (Focus, "Until I stop", all switches on, measure `app`), Fit, "Start the session", then **demo** through `selftest_source` (as the link, so it is saved) at speed 20 with sound at volume 0; it switches to `Email` at second 100 and to the label `Read, "notes" <b>` at second 180, adds a marker at 200, opens and closes the Fit dialog near 220, opens and closes the sound dialog near 230, and lets the end of the replay end the session (a second run of 60 s is ended by pressing "End session" twice quickly). It pictures `session_focus` near second 130 and `session_no_reading` near second 265. `session_own` runs the same with measure `own`, not saved. `session_meditation` runs **demo-late** as Meditation, `session_desk` runs **desk** as Record only; all three of `session_focus`, `session_meditation` and `session_desk` are saved, for Tasks 8 to 10. `session_waiting` runs **desk** as Focus with measure `own`, not saved: the baseline cannot close on a headset lying on a desk (no usable segment), so the waiting words must show from the setting's second.

- [ ] **Step 3: Run them.** Expected: FAIL.
- [ ] **Step 4: Implement the trace, the task switch, the sound dialog and the screen.**
- [ ] **Step 5: Run the tests.** Expected: PASS.
- [ ] **Step 6: Design review, after building:** pictures `session_focus`, `session_no_reading`, the waiting baseline, the reconnecting alert (Task 11's run), the sound dialog, at both sizes. Read, list, fix, picture again.
- [ ] **Step 7: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: Session screen: clock, label, baseline words, tasks, live brain view, index trace, sound, markers"
```

### Task 8: Summary

**Files:**
- Create: `app/ui/js/screens/summary.js`, `app/ui/css/summary.css`, `app/ui/js/selftest/checks-screens-summary.js`
- Test: `app/src-tauri/tests/screens.rs`

**Interfaces:**
- Consumes: `read_session`, `reveal`; `end_session`'s `SessionSummary` for a session that was not saved; `byStretch` (unsaved sessions only), `createIndexTrace`, `createBrainPanel`.
- Produces: the screen, for any session (just ended, or opened from the Log by `id`). Most important first: the scores, "Calm score 73" and "Focus score 57" (the session kind's first; `scores.calm`, `scores.focus`), each with a small "what is this?" link that opens `WORDS.score.explain`, and beside them `WORDS.score.not_clean` with `scores.not_clean_s` of `scores.counted_s`; with measure `own` shown first, the own measure's seconds take that place and the scores move to the second row. Then a line saying the kind, the day and time, the length, and whether it was recorded in full, in parts, or is unfinished; four totals of the shown measure (focused, calm, neither, no reading) from the backend's `seconds`; the other measure in a smaller row; the baseline as `WORDS.own.baseline_closed` with the closing second, or `WORDS.own.baseline_never` with `readings_s` of `needed`; the longest focused (or calm) stretch. The whole session's trace with the task strip. A table by task: label, time, time in the kind's state, score. A brain view card showing the session's mean line, with "Explore the network". The recording: folder name, the channel order and rate, samples, lost samples, markers, parts, and "Show in Finder"; for a session that was not saved, `WORDS.summary.not_saved`. "Open the work log" and "Done". A Record-only session shows the recording and the task table without states or scores.

- [ ] **Step 1: Design review, before building.**
- [ ] **Step 2: Write the failing test:**

```rust
#[test]
fn the_summary_shows_the_numbers_that_were_saved() {
    let r = &front().result("summary")["info"];
    for s in ["focus", "meditation", "desk"] {
        assert_eq!(r[s]["totals_equal_backend_seconds"], true, "{s}");
        assert_eq!(r[s]["task_table_equals_backend_tasks"], true, "{s}");
        assert_eq!(r[s]["samples_and_lost_equal_entry"], true, "{s}");
        assert_eq!(r[s]["shows_a_path"], false, "{s}");
    }
    assert_eq!(r["focus"]["score_text"], format!("Focus score {}", r["focus"]["backend_scores"]["focus"]));
    assert_eq!(r["focus"]["what_is_this_opens_the_explanation"], true);
    assert_eq!(r["focus"]["not_clean_count_shown"], r["focus"]["backend_scores"]["not_clean_s"]);
    assert_eq!(r["focus"]["baseline_words_name_the_closing_second"], true);
    assert_eq!(r["focus"]["totals_sum_to_length"], true);
    assert_eq!(r["focus"]["task_rows"], 3);
    assert_eq!(r["focus"]["lost_samples_shown"], 7500);
    assert_eq!(r["desk"]["state_totals_present"], false);
    assert_eq!(r["desk_as_focus"]["baseline_never_words_shown"], true);
    assert_eq!(r["not_saved"]["says_not_saved"], true);
    assert_eq!(r["not_saved"]["in_list_sessions"], false);
    assert_eq!(r["first_minute_in_text"], serde_json::json!([]));
    // Eight hours of lines (the demo's real lines, repeated) are drawn quickly.
    assert_eq!(r["eight_hours"]["lines"], 28800);
    assert!(r["eight_hours"]["trace_draw_ms"].as_f64().unwrap() < 100.0);
    assert!(r["eight_hours"]["tally_ms"].as_f64().unwrap() < 100.0);
}
```

  The 100 ms bounds are the builder's. `desk_as_focus` is `session_waiting`'s session of Task 7 (not saved; its Summary comes from the `SessionSummary`). The time `read_session` takes on an eight-hour folder (the demo's lines repeated to 28800 in a copy of the focus session, about 38 MB) is measured and reported.

- [ ] **Step 3: Run it.** Expected: FAIL.
- [ ] **Step 4: Implement the screen.** The trace draws at most two points per pixel column.
- [ ] **Step 5: Run the test.** Expected: PASS.
- [ ] **Step 6: Design review, after building:** pictures of the focus session's Summary (several pictures down its height), with "what is this?" open, the Record-only one and the unsaved one, at both sizes. Read, list, fix, picture again.
- [ ] **Step 7: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: Summary screen: scores, both measures, the baseline as it closed, from the saved session"
```

### Task 9: Network

**Files:**
- Create: `app/ui/js/screens/network.js`, `app/ui/js/ui/links-strip.js`, `app/ui/js/model/links-by-task.js`, `app/ui/css/network.css`, `app/ui/js/selftest/checks-screens-network.js`
- Test: `app/src-tauri/tests/screens.rs`

**Interfaces:**
- Consumes: `read_session`; `createBrainPanel`; `heldLinks`.
- Produces (`links-by-task.js`): `linkWindows(lines) -> [{ window_end_s, value, drawn }]` (one per line that carries `links`); `meanByStretch(windows, stretches, band, pair) -> [{ label, mean | null, windows }]` (a window belongs to the stretch its end falls in); `sessionMean(lines, band) -> { shares, links }`.
- Produces (`links-strip.js`): six rows over the session's length, one per sensor pair, each window drawn by value where `drawn` and left empty where not or where there were no links (no hold here: the strip shows each window as computed); the task strip under it; a mark at the scrubber's second.
- Produces (`network.js`): the screen: band buttons; a scrubber (a range input over the session's seconds, with the minute and task in words beside it); "Play the session" (moves the scrubber a second every 50 ms; with reduced motion it steps once per press); the brain panel showing the scrubbed second's line with `heldLinks`; the strip; the strongest shown links at that second; for a chosen pair, its mean by task; "Compare with the session average" (shows the session's mean beside the scrubbed values); "Back".

- [ ] **Step 1: Design review, before building.**
- [ ] **Step 2: Write the failing test:**

```rust
#[test]
fn the_network_screen_replays_the_saved_links() {
    let r = &front().result("network")["info"];
    assert_eq!(r["bands"], serde_json::json!(["theta", "alpha", "beta"]));
    assert_eq!(r["panel_line_equals_metrics_at_scrubbed_second"], true);
    assert_eq!(r["panel_links_equal_held_links"], true);
    assert_eq!(r["arrow_key_moved_scrubber_by_one_second"], true);
    assert_eq!(r["strip_windows"], r["lines_with_links_in_metrics"]);
    assert_eq!(r["strip_empty_before_second_40"], true);
    assert_eq!(r["strip_empty_where_not_drawn"], true);
    assert_eq!(r["by_task_means_equal_independent_sum"], true);
    assert_eq!(r["position_words_name_minute_and_task"], true);
    assert_eq!(r["play_reached_the_end"], true);
    assert_eq!(r["desk_session_says_no_links"], true);
}
```

  `by_task_means_equal_independent_sum` recomputes the means in the check from the raw lines by a plain loop written apart from `links-by-task.js`.

- [ ] **Step 3: Run it.** Expected: FAIL.
- [ ] **Step 4: Implement the screen.**
- [ ] **Step 5: Run the test.** Expected: PASS.
- [ ] **Step 6: Design review, after building:** pictures `network` (second 130, alpha) and the desk session's, at both sizes. Read, list, fix, picture again.
- [ ] **Step 7: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: Network screen: the after-session brain view with a scrubber and links over time"
```

### Task 10: Log and CSV export

**Files:**
- Create: `app/ui/js/screens/log.js`, `app/ui/js/model/log.js`, `app/ui/js/ui/day-bars.js`, `app/ui/css/log.css`, `app/ui/js/selftest/checks-screens-log.js`
- Test: `app/src-tauri/tests/screens.rs`

**Interfaces:**
- Consumes: `list_sessions`, `export_csv`, `reveal`.
- Produces (`model/log.js`): `weekOf(unix) -> { start_unix, days: [7] }` (weeks begin on Monday); `byDay(entries, week, measure) -> [7 × { focused, calm, neither, no_reading, baseline }]` (from each entry's `stretches[].state[measure]`); `byLabel(entries, week, measure) -> [{ label, seconds, focused, calm }]`; `rows(entries, week, label | null) -> [{ id, started_unix, kind, label, seconds, focused, calm, unfinished }]` (one per stretch, newest first; a stretch belongs to the day and week it began, `started_unix + start_s`).
- Produces (`log.js`): the screen: the week with "Earlier" and "Later"; the stacked bars by day with the same numbers in a table; the table by label (time, share in state); the entries, filtered by label buttons, each a button that opens that session's Summary, an unfinished session marked `WORDS.log.unfinished`; the sessions `list_sessions` skipped, named by folder with their reason; "Edit labels" (the quick-switch list); "Export as CSV", which then shows the file's name (`file_name`), the number of rows and "Show in Finder"; "Settings", "About", "New session". With no sessions: `WORDS.log.empty`.

- [ ] **Step 1: Design review, before building.**
- [ ] **Step 2: Write the failing test:**

```rust
#[test]
fn the_log_adds_up_by_day_and_label_and_exports() {
    let r = &front().result("log")["info"];
    assert_eq!(r["week_shown"], "2026-12-14");
    assert_eq!(r["entries_rows"], r["stretches_in_list_sessions_this_week"]);
    assert_eq!(r["day_totals_equal_sum_of_stretches"], true);
    assert_eq!(r["label_totals_equal_sum_of_stretches"], true);
    // The session that began on Sunday 20 December at 23:58 is in this week, on Sunday.
    assert_eq!(r["late_session_day_index"], 6);
    assert_eq!(r["later_week_is_empty_and_says_so"], true);
    assert_eq!(r["filter_by_label_rows_all_have_label"], true);
    assert_eq!(r["entry_opened_its_summary"], true);
    assert_eq!(r["csv"]["rows"], r["stretches_in_list_sessions"]);
    assert_eq!(r["csv"]["file_name_shown"], "open-eno-work-log.csv");
    assert_eq!(r["csv"]["two_presses_one_file"], true);
    assert_eq!(r["skipped_folder_named"], true);
    assert_eq!(r["two_hundred_sessions"]["render_ms_under_200"], true);
}

#[test]
fn a_label_with_commas_and_quotes_comes_back_from_the_csv() {
    let dir = front().sessions_dir();
    let csv = newest_csv(&dir);
    let label = "Read, \"notes\" <b>";
    assert_eq!(csv_rows(&csv).iter().filter(|row| row.iter().any(|cell| cell == label)).count(), 1);
}
```

  `two_hundred_sessions` gives `model/log.js` and the screen the real entries of this run repeated to 200 with their start times moved back a day at a time (the 200 ms bound is the builder's). `skipped_folder_named` adds a folder holding a broken `session.json` before the check and removes it after. `csv_rows` is a small CSV reader written in the test file.

- [ ] **Step 3: Run them.** Expected: FAIL.
- [ ] **Step 4: Implement the model and the screen.**
- [ ] **Step 5: Run the tests.** `every_screen_is_reached_and_used_by_keyboard` (Task 2) must now pass too.
- [ ] **Step 6: Design review, after building:** pictures `log` (week of 14 December), the empty week, the export result, at both sizes. Read, list, fix, picture again.
- [ ] **Step 7: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: Log screen by day and label, with CSV export"
```

### Task 11: When things go wrong, hidden windows, reduced motion

**Files:**
- Create: `app/ui/js/selftest/checks-screens-wrong.js`, `docs/app/hardware-checks.md`
- Modify: whichever screens the checks find wanting; `app/src-tauri/tests/screens.rs`, `mkdocs.yml`

**Interfaces:**
- Consumes: everything above; `OPEN_ENO_APP_SELFTEST_WINDOW=hidden`; `selftest_source` with two parts and a gap (Plan B Task 6), which plays a lost and regained link without a headset; a second and third run of the app on one sessions folder.

- [ ] **Step 1: Write the failing tests:**

```rust
#[test]
fn a_session_runs_correctly_with_the_window_hidden() {
    let run = hidden(); // demo, Focus, speed 20, window hidden a second after the start
    let r = &run.result("hidden_session")["info"];
    assert_eq!(r["page"]["after"]["visibility"], "hidden");
    assert_eq!(r["lines_received"], 300);
    assert_eq!(r["clock_text_at_end"], "5:00");
    assert_eq!(r["time_in_state_equals_tally"], true);
    assert_eq!(r["summary_totals_equal_saved"], true);
    assert_eq!(r["animation_frames_requested_by_screens"], 0);
}

#[test]
fn a_lost_link_pauses_the_screen_and_the_session_goes_on() {
    let r = &front().result("lost_link")["info"];
    // demo cut at second 120 into two parts, 30 s apart (Plan B Task 4: a short gap keeps the baseline).
    // Which phase the session is in at second 120 depends on when demo's baseline closes (to be measured);
    // after the gap it is the phase it was in before, since the baseline is kept.
    assert_eq!(r["phase_after_reconnecting_equals_phase_before"], true);
    assert_eq!(r["reconnecting_seen_once"], true);
    assert_eq!(r["last_phase"], "ended");
    assert_eq!(r["alert_said_the_reason_and_trying_again"], true);
    assert_eq!(r["sound_paused_then_resumed"], true);
    assert_eq!(r["clock_stopped_while_reconnecting"], true);
    assert_eq!(r["summary_says_in_parts"], true);
    assert_eq!(r["summary_parts"], 2);
}

#[test]
fn a_session_cut_short_by_a_quit_is_offered_as_unfinished() {
    let sessions = fresh_sessions_dir("quit");
    // Run 1: start a saved Focus session on demo at speed 1; kill the app when it reports second 20.
    let child = start_app("quit-1", &sessions, &[("OPEN_ENO_APP_SELFTEST_CHECKS", "start_then_wait")]);
    wait_for_progress(&child, "session_second_20");
    kill(child);
    // Run 2: the Log and Start show it, marked unfinished, and its Summary opens.
    let run = run_app_with("quit-2", &sessions, &[("OPEN_ENO_APP_SELFTEST_CHECKS", "unfinished")]);
    let r = &run.result("unfinished")["info"];
    assert_eq!(r["sessions_listed"], 1);
    assert_eq!(r["marked_unfinished_on_start"], true);
    assert_eq!(r["marked_unfinished_in_log"], true);
    assert_eq!(r["summary_opened_and_says_unfinished"], true);
    assert!(r["seconds_shown"].as_u64().unwrap() >= 15);
}

#[test]
fn reduced_motion_stops_everything_that_moves_on_its_own() {
    let r = &front().result("still")["info"];
    assert_eq!(r["css_transitions_with_duration"], 0);
    assert_eq!(r["css_animations_running"], 0);
    assert_eq!(r["two_brain_renders_a_second_apart_differ_in_pixels"], 0);
    assert_eq!(r["play_steps_once_per_press"], true);
    assert_eq!(r["follows_the_system_setting"], true);
}
```

  `OPEN_ENO_APP_SELFTEST_CHECKS` names which group of checks `main-screens.js` runs (default: all but `start_then_wait` and `unfinished`), read through `selftest_checks`. `follows_the_system_setting` confirms that `still` is set from `matchMedia("(prefers-reduced-motion: reduce)")` and follows its `change` event; the check cannot change the system's setting, so it confirms the listener is attached and that `mountApp(root, { still: true })` gives the same state. `two_brain_renders...` renders the brain view twice with `renderNow`, a second apart, with links shown.

- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement the checks and fix what they find.**
- [ ] **Step 4: Write `docs/app/hardware-checks.md`** and add it to `mkdocs.yml`: the checks that need a person, and those that need a headset, each with what to do and what the screen must show, to be run before the first version is called done (design section 12). Without a headset, in the owner's build: "Open a recording" shows the system's folder chooser, opens a recording folder and refuses a raw capture with a sentence; Cancel leaves Start as it was; "Show in Finder" shows the session's folder; a whole session from a recording reaches the Summary; the About dialog shows the credits. With a headset (once the live plan is done): no headset paired; several paired; Bluetooth off; Bluetooth permission refused; connect; the Fit screen with each contact lifted in turn (this is also the check that settles which sensor is on which side; only after it may `SIDES_CONFIRMED` change, and that is the owner's decision); a ten-minute session; the headset switched off mid-session (the session pauses, the music fades, the alert says what happened, and on return the session goes on with the gap shown as no reading); switched off for more than 262 s (the session goes on in a new part with a new baseline, and the screen says the baseline is collecting again); quitting mid-session.
- [ ] **Step 5: Run the tests.** Expected: PASS.
- [ ] **Step 6: Run every check in Global Constraints, then commit.**

```bash
git add app docs/app/hardware-checks.md mkdocs.yml
git commit -m "app: hidden-window sessions, lost links on replays, unfinished sessions and reduced motion checked; checklist"
```

### Task 12: Screenshots, READMEs, user guide, credits, clean-up

**Files:**
- Create: `docs/app/screens/start.png`, `start-recording-open.png`, `fit.png`, `session.png`, `session-no-reading.png`, `summary.png`, `summary-what-is-this.png`, `network.png`, `log.png`, `sound-settings.png`, `settings.png`, `about.png` (all under `docs/app/screens/`), `docs/app/guide.md`, `docs/app/credits.md`, `app/ui/js/selftest/checks-screens-shots.js`
- Modify: `README.md`, `app/README.md`, `mkdocs.yml`, `Cargo.toml` (add `docs/app/screens/` to `exclude`), `.gitignore` (if the clean-up finds anything to add), `app/src-tauri/tests/screens.rs`

**Interfaces:**
- Consumes: `snap`, `size`; the sessions saved by Task 7; `mountApp(root, { still: true })`.

- [ ] **Step 1: Write the failing test:**

```rust
const SHOTS: [&str; 12] = ["start", "start_recording_open", "fit", "session", "session_no_reading",
    "summary", "summary_what_is_this", "network", "log", "sound_settings", "settings", "about"];

#[test]
fn every_screen_has_a_picture_and_fits_the_smallest_window() {
    let r = &front().result("shots")["info"];
    let ratio = r["device_pixel_ratio"].as_f64().unwrap();
    for name in SHOTS {
        let (w, h, rgba) = picture(&format!("shot_{name}"));
        assert_eq!(w as f64, (1440.0 * ratio).round(), "{name}");
        assert_eq!(h as f64, (900.0 * ratio).round(), "{name}");
        assert!(distinct_colours(&rgba) > 300, "{name}");
        assert_eq!(r[name]["screen_text_present"], true, "{name}");
        assert_eq!(r[name]["text_with_a_slash_path"], serde_json::json!([]), "{name}");
    }
    // At 1024 by 700 nothing is cut off and nothing covers anything.
    for screen in ["start", "fit", "session", "summary", "network", "log"] {
        assert_eq!(r["smallest_window"][screen]["elements_cut_off"], serde_json::json!([]), "{screen}");
        assert_eq!(r["smallest_window"][screen]["elements_overlapping"], serde_json::json!([]), "{screen}");
    }
    assert_eq!(r["smallest_window"]["session"]["end_session_in_view"], true);
}

#[test]
fn the_readmes_and_guide_show_the_committed_pictures() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (doc, prefix) in [("README.md", "docs/app/screens/"), ("app/README.md", "../docs/app/screens/"),
                          ("docs/app/guide.md", "screens/")] {
        let text = std::fs::read_to_string(root.join(doc)).unwrap();
        for file in ["start.png", "fit.png", "session.png", "summary.png", "network.png", "log.png"] {
            assert!(text.contains(&format!("]({prefix}{file})")), "{doc}: {file}");
            let png = std::fs::read(root.join("docs/app/screens").join(file)).unwrap();
            assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        }
        assert!(!text.contains("```sh"), "{doc}");
    }
    let credits = std::fs::read_to_string(root.join("docs/app/credits.md")).unwrap();
    assert!(credits.contains("Infinite, 3D Head Scan") && credits.contains("Lee Perry-Smith") && credits.contains("CC BY 3.0"));
    let readme = std::fs::read_to_string(root.join("README.md")).unwrap();
    assert!(readme.contains("These are numbers computed from four sensors. They are not a measurement of how calm or focused you were."));
}
```

  `shots` runs last in the front run, with the app still (`still: true`) and the window at 1440 by 900 (`size`). It pictures each screen in a fixed state: Start with no source; Start with **demo** open; Fit on **demo**; Session at second 130 of a fresh Focus run on **demo** at speed 20 (and at second 265, in the gap); the Summary (top of the screen), the Summary with "what is this?" open, Network (second 130, alpha) and Log (week of 14 December) of the sessions saved in Task 7; the sound dialog; Settings; About. The window is then set to 1024 by 700 and each screen is measured. `elements_cut_off` lists `data-role` elements whose content is wider or taller than their box; `elements_overlapping` lists pairs of sibling `data-role` elements whose boxes intersect.

- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement the check; fix any layout the smallest window breaks.**
- [ ] **Step 4: Run the tests.** The first passes; the second still fails (no committed pictures or pages).
- [ ] **Step 5: A person reads every picture before it is committed.** Open each of the twelve `shot_*.png` files from the run's folder. For each, confirm and write in the report: it shows the screen it is named for, laid out as the mockup was and as its design review settled; the numbers are the demo's; no user name, path, headset name or address is visible; no text says left or right, "first minute", or claims a measured mental state; the caution sentence is on no screen; the 3D view shows the brain with links inside it (Session, Network) or the headset on the head (Fit). A picture that fails any of these is not committed: fix the screen and run again. Only then copy them:

```bash
mkdir -p docs/app/screens
for n in start fit session summary network log settings about; do cp "$RUN/shot_$n.png" "docs/app/screens/$n.png"; done
cp "$RUN/shot_start_recording_open.png" docs/app/screens/start-recording-open.png
cp "$RUN/shot_session_no_reading.png" docs/app/screens/session-no-reading.png
cp "$RUN/shot_summary_what_is_this.png" docs/app/screens/summary-what-is-this.png
cp "$RUN/shot_sound_settings.png" docs/app/screens/sound-settings.png
```

  (`$RUN` is the front run's folder under `app/src-tauri/target/tmp/`.)

- [ ] **Step 6: READMEs, the user guide and the credits.**
  - Root `README.md`, section "The Mac app": two factual sentences on what the app does at this stage, how to build and open it (pointing to `app/README.md`), the six main pictures, each with alt text saying what the screen shows, one line saying the pictures come from a replayed, synthesized recording, not from a person, and the sentence "These are numbers computed from four sensors. They are not a measurement of how calm or focused you were."
  - `app/README.md`: the same six pictures; how the owner builds and runs it (the commands of "How the owner runs this build", each run once by the implementer on this branch before it is written: `cargo tauri dev`, `cargo tauri build --debug`, `cargo tauri build`, with where each puts the app); that this version has no headset connection and runs sessions from saved recordings ("Open a recording" on Start; `examples/bin_to_recording.rs` turns a raw capture into a recording folder); how to run the tests; `bash` fences only (the sound branch already changed the old `sh` ones).
  - `docs/app/guide.md` (added to `mkdocs.yml`), the user guide, one section each with its picture: starting (choosing a kind, length and switches; opening a recording and its speed), the fit check, a session (the label, the baseline words, tasks and markers, a lost link), the summary (the scores and what they count, the own measure, the baseline as it closed, not-clean seconds), the brain view and Network (what the areas and links are, the fixed caption, the sides notice, the 10 s hold), the Log and CSV export (the columns of Plan B Task 5), the sound (pointing to `docs/app/sound.md`), settings (the measure), and where sessions are saved (pointing to `docs/app/sessions.md`). It carries the caution sentence once, near the top. Every number on a screen is said to be computed from what (pointing to `docs/analysis.md`).
  - `docs/app/credits.md` (added to `mkdocs.yml`): the head scan's CC BY 3.0 attribution line as in the app, with its source and the licence's address, each opened by hand once to confirm it; the fsaverage surface; three.js; the fonts; that the headset in the fit view is this project's own drawing.
  - These documents describe what the code does; any sentence about what the app is for, or what people should conclude from its numbers, beyond the owner's caution sentence, is drafted in the report for the owner and not committed without their word.
- [ ] **Step 7: Clean-up checklist.** Confirm each and write the result in the report: `git status` and `git ls-files` show no screenshot, PNG, WAV, scratch script or run folder outside `docs/`, `scripts/` and `tests/fixtures/` (and `app/` sources, fonts, icons and assets); `.gitignore` covers `app/src-tauri/target/`, run folders and any listening or picture output the tests write; plans and specs are under `docs/superpowers/` only; no file holds a user name, home path, email or device address (`git grep` for `/Users/`, `@`, and the address pattern `([0-9A-F]{2}[:-]){5}[0-9A-F]{2}`, each hit read); `cargo package --list --allow-dirty` at the root and `uv build --sdist` followed by a listing of the archive have no path under `app/` or `docs/app/screens/`; the built archive is deleted.
- [ ] **Step 8: List the wording.** Put the whole of `WORDS` in the report for the owner, marked as draft, with the sentences about "focused" and "calm" first, and the sound panel's two `following_note` sentences (which end "not a reading of your state of mind") marked as a question for the owner: whether they stay on the sound panel or, like the caution sentence, move to the documentation.
- [ ] **Step 9: Run every check in Global Constraints (including `mkdocs build --strict`), then commit.**

```bash
git add app docs/app README.md mkdocs.yml Cargo.toml .gitignore
git commit -m "docs: screenshots of every screen from a replayed recording; user guide, credits and app README"
```
