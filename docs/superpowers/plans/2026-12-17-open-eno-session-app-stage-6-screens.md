# Session App Stage 6 (Screens) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The six screens of the design (Start, Fit, Session, Summary, Network, Log) in the app's page, wired to the backend's commands and events, with the 3D fit view and brain view, every state of design section 11 shown in words, full keyboard use, reduced motion respected, and real screenshots of each screen in both READMEs.

**Architecture:** One page with no build step. `backend.js` is the only module that touches the framework; `app.js` holds the shared state and switches screens; each screen is one module that draws from that state and calls commands. Numbers shown are the backend's per-second lines, added up by one pure module. The 3D views draw only in animation frames and are never the only carrier of a fact: every value in a 3D view is also in a list beside it. A self-test page mounts the same app, drives the real controls against the real backend on replayed recordings, and has the backend take pictures of the window.

**Tech Stack:** Plain ES modules and CSS, three.js r128 (the pinned copy in `app/ui/vendor/three/`), 2D canvas for charts, Tauri 2.13.1 commands and events, the stage-1 self-test harness, Rust integration tests. For window pictures: `objc2` 0.6.5, `objc2-web-kit` 0.3.2, `objc2-app-kit` 0.3.2, `objc2-foundation` 0.3.2, `block2` 0.6.2, and as a dev-dependency `png` 0.18.1. All six are already in `app/src-tauri/Cargo.lock` at those versions as dependencies of Tauri (read from the lock file on 2026-12-17), so nothing new is downloaded; they become direct dependencies.

**Spec:** `docs/superpowers/specs/2026-12-17-open-eno-session-app-design.md`, sections 2, 3, 5, 8, 9, 10, 11, 12 and 13. Also `docs/app/webview-proof.md` (what the web view does when hidden), the stage-1 plan (the harness) and the stage-5 plan (sound; `docs/superpowers/plans/2026-12-17-open-eno-session-app-stage-5-sound.md`).

The owner called the mockups of these six screens "great" and saw the 3D prototypes. The mockups' sources are not in the repository; the prototypes are in `local/prototypes/fit-view/` and `local/prototypes/network-view/` (kept out of git). Read them for layout, look and behaviour. None of their code is copied: what this plan needs from them is written in the tasks.

This plan needs the session-engine stage, the head-model stage and stage 5 to be done. It is the last stage before live headset use.

## Interfaces this plan assumes

None of these exists yet. The names are the design's (section 5); the payloads are this plan's assumption and must be reconciled with the plans that provide them. Argument names are given as the page writes them (Tauri turns `plannedSeconds` into `planned_seconds`). A command that fails rejects with one sentence a user can read.

**Commands, from the session-engine stage**

|Command|Arguments|Returns|
|-|-|-|
|`load_settings`|none|`Settings` (below)|
|`save_settings`|`{ settings }`|nothing|
|`find_headsets`|none|`[{ id, name }]`|
|`connect`|`{ id }`|nothing; progress comes as `link` events|
|`open_replay`|`{ path, speed }` (`path: null` lets the backend show the system's folder chooser; `speed` 1 is real time)|`{ seconds }`; the source is then the replay|
|`start_session`|`{ kind, plannedSeconds, save, task: { label, note }, sound }` (`plannedSeconds: null` is open-ended; `sound` is the sound settings with their seed, or `null`)|`{ session_id, folder_name }` (`folder_name: null` when not saved)|
|`switch_task`|`{ label, note }`|nothing|
|`add_marker`|`{ label }`|nothing|
|`end_session`|none|`{ session_id }`|
|`list_sessions`|none|`[SessionEntry]`, newest first|
|`read_session`|`{ sessionId }`|`{ entry: SessionEntry, session, metrics }` (`session` is `session.json`; `metrics` the lines of `metrics.jsonl`)|
|`export_csv`|none|`{ file_name, rows }`; the file is written into the sessions folder|
|`reveal`|`{ sessionId }` (`null`: the sessions folder)|nothing; shows it in the Finder|

`load_settings` and `reveal` are not in the design's list. `Settings`: `{ kind, planned_seconds, music, visuals, save, volume, muted, mains_hz, sound: { focus, meditation }, sound_presets, task_labels, sessions_folder_name }`. `SessionEntry`: `{ session_id, folder_name, kind, started_unix, planned_seconds, seconds, finished, parts, samples, lost_samples, markers, stretches }`, each stretch `{ label, note, start_second, end_second, focused, calm, neither, no_reading, baseline }` (the last five in seconds, adding up to the stretch's length).

**Events**

|Event|Payload|
|-|-|
|`link`|`{ source: "headset" or "replay", state, reason }`; `state` is one of `idle`, `searching`, `connecting`, `connected`, `lost`, `reconnecting`, `failed`; `reason` is a sentence or `null`|
|`contact`|`{ contact: [4] }`, each `good`, `weak` or `off`, in the order A2, A1, C4, C3; sent whenever a source is connected, session or not|
|`trace`|`{ per_second, rows }`, rows of four microvolt values in the same order|
|`metrics`|one a second during a session: the stage-2 `Metrics` struct as JSON, plus `areas`|
|`session`|`{ phase, reason }`; `phase` is `running`, `paused` (the link was lost) or `ended` (also sent when the planned length is reached, and when a replay reaches its end)|

`metrics.areas` is what the head-model stage's plan (`docs/superpowers/plans/2026-12-17-open-eno-session-app-stage-3-areas.md`) adds to `Metrics`: `{ power: { theta: [5], alpha: [5], beta: [5] }, share: { ... } }` or `null`, the five values in the order of its `AREA_IDS`: `left_upper`, `right_upper`, `left_lower`, `right_lower`, `middle`. Those ids are internal and never shown (see Sides below).

**From the head-model stage:** only `metrics.areas`. That stage ships the weights inside the library and nothing for drawing, so where each area's node sits and which part of the brain surface is shaded for it are this plan's (Task 5, `app/ui/assets/areas-display.json`).

**From stage 5:** `createSound()`, `createSoundPanel()`, `defaultsFor`, `normalise`, `listPresets` as that plan's Tasks 2, 7 and 8 define them, and `app/src-tauri/tests/common/mod.rs` (`run_app`, `Run`). If stage 5 has not moved those test helpers out of `webview.rs` yet, Task 1 here does.

## Global Constraints

- No mock or stand-in objects in tests. Every check runs the real page in the system web view of the built app against the real backend, with a replayed recording as the source. A recording synthesized from signals with known content and written by the library's own writer is a real input.
- Never weaken a test to make it pass. A failing check is a finding: report it with its numbers; never move a number, widen a tolerance, skip or delete a check. Bounds this plan marks as the builder's are reported and ruled on if a first run breaks them for a reason other than a bug.
- The app makes no network connection. Fonts, the 3D library, meshes and weights ship inside it. The content security policy is not changed. No analytics, crash reporting or update check. No Tauri plugin is added.
- Nothing from the vendor's app or website is copied: no asset, sound, image or text. The headset in the fit view is drawn in code; it carries no wordmark and no logo.
- No file in the repository holds a user name, a home-directory path, an email address, a headset's Bluetooth address or a phone model. This covers the screenshots: no screen shows a full path (a session is named by its folder's name), and replay runs show no headset name.
- **Wording.** Text says what was computed, never that a mental state was measured. Every string a user reads is in `app/ui/js/wording.js`, in one object `WORDS`, under a comment saying it is a draft awaiting the owner. The sentences about "focused" and "calm" are the owner's to approve; the report lists all of `WORDS` for them. No screen module holds a sentence of its own.
- **Sides.** Which sensor is on the left and which on the right has not been confirmed on a headset (design section 13 item 4). Until `SIDES_CONFIRMED` in `app/ui/js/wording.js` is true (it ships false and nothing in the app changes it), no text says left or right: areas are named by their sensor, advice names the sensor, and the brain view carries a fixed line saying the sides are not confirmed.
- **Fixed caption** on every brain view (design section 8): areas are estimated from four sensors through a standard head; links are measured between sensors. The middle area is marked least reliable.
- A hidden or covered window gets no animation frames, while events and timers carry on. Nothing but 3D drawing may depend on animation frames; counts and timers come from the `metrics` lines, never from the page's clock.
- Without WebGL (one CI runner hands over a lost context) every screen still works: the 3D panel shows one sentence, and the lists beside it carry the same facts.
- Keyboard: every action is reachable and usable with the keyboard alone, with a visible focus ring. Reduced motion: when the system asks for it, nothing moves on its own and values change at once.
- These keep passing. In `app/src-tauri/`: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test -- --test-threads=1`. At the repository root: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test --all-features`, `uv run pytest`, `uv run ruff check .`, `uv run ruff format --check .`, `uv run --group docs mkdocs build --strict`. If a fix changes anything, run all of them again.
- Documentation is updated when behaviour it describes changes. Pages under `docs/` (outside `docs/superpowers/`) and both READMEs use only `bash`, `python` or `text` code fences (`app/README.md` has `sh` fences today; Task 12 changes them). Markdown tables use the minimum separator `|-|-|`.

## Builder's calls

|Choice|Decision|Reason|
|-|-|-|
|Window pictures|The backend asks the web view for a snapshot (`WKWebView`'s own call) and saves it through the harness, under the same name rule as `selftest_save_png`|A page cannot draw itself into a picture in this web view; a screen grab from outside needs a permission the tests cannot have|
|Area names|`Upper · C3`, `Upper · C4`, `Lower · A1`, `Lower · A2`, `Middle` until the sides are confirmed|The Sides constraint|
|Bands|Theta, alpha, beta. The Network mockup also showed gamma|The analysis filters out everything above 45 Hz and computes three bands|
|Timers|The session clock and every total count `metrics` lines|The page's timers are not reliable evidence of recorded time, and the saved numbers are these lines|
|Totals|One module, `tally.js`, adds up states for the Session, Summary and Network screens; the Log uses the backend's `stretches`; a check requires the two to agree|"The Summary shows the numbers the session showed"|
|Starting with a contact off|Allowed, with a sentence that seconds without that contact will show "no reading"|Design section 11: with poor signal the session continues and says so|
|Record only|No sound, no brain view, no state; the Session screen shows the clock, the task, the contacts and the share of usable signal|The approved Start mockup; design section 6|
|Recording location|The session folder's name and a "Show in Finder" button; never the path|The privacy rule, and the mockup's `.bdf` file name does not match the library's folder format|
|Notes and labels|A task has a label and an optional note, typed when switching. Editing a note after the session (in the Log mockup) is left out. "Edit labels" edits the quick-switch list in settings|No command in the design changes a saved session|
|Dates|English, the computer's time zone; a stretch belongs to the day it began|Design is silent|
|Display meshes|`meshes.json` (glass head and brain) and `fit.json` (ear rings, band, contact sites) are taken as data from the prototypes, with their sources, licences and SHA-256 recorded|Design section 14: "The 3D drawing details, within what the prototypes showed". If the head-model stage ships its own, use those|
|Open a recording|A button on Start, beside the design's menu item (which the session-engine stage owns, with the folder chooser)|With no headset the Start screen must offer something to do|
|Charts|2D canvas, each with a text summary beside it|No dependency; the facts must not live in a picture alone|
|Screenshot runs|Replay at 20 times real time; task switches land within about 2 s of their planned second|Reproducible in content, not to the pixel|

## Review Focus

1. A task label or note with commas, quotes, a line break, markup characters, or 300 characters: shown as plain text, cut to 60 characters (label) and 200 (note), and read back unchanged from the exported CSV. Tasks 7 and 10.
2. A long session and a full Log (eight hours of lines; two hundred sessions): the screens stay quick and correct. Tasks 8 and 10.
3. The window at its smallest size (1024 by 700) with the longest strings: nothing is cut off or covers anything, and "End session" is in view. Task 12.
4. A second press before the first has answered (Start, End session, Export), and events that arrive for a screen that is not showing or after the session has ended: one command is sent, nothing breaks, nothing is counted twice. Task 7.
5. A session that crosses midnight or the end of a week: each stretch is counted on the day it began, and day totals add up to the session. Task 10.

## The demo recordings

Three session folders are made by tests, never committed, under the run's folder:

- **demo.** 300 s synthesized by `tests/common/demo.rs` from the stage-2 test signals (included with `#[path]` from the library's `tests/common/signals.rs`): every channel is `lagged_noise(1, 75000)` times 5.0; C4 and C3 also carry 6 Hz at amplitude 10, 10 Hz at 20 and 20 Hz at an amplitude by second s: 30 for 90 ≤ s < 150, otherwise 9 or 11 as `(s / 10)` is even or odd; from 200 ≤ s < 240 the 10 Hz amplitude is 60. Samples 62500 up to 70000 (seconds 250 to 280) are left out, as lost. Encoded as device packets by `encode(rows, lost) -> Vec<u8>` (the inverse of `parse_packet`), written by `RecordingWriter` with start time 1797242700.0 (Monday 14 December 2026, 10:05 UTC).
- **demo-late.** The same samples with start time 1797811080.0 (Sunday 20 December 2026, 23:58 UTC).
- **desk.** The committed `tests/fixtures/desk_6min.bin` (a real headset lying on a desk, 375 s) written the same way: the real poor-signal case.

The app is started with `TZ=UTC` in these tests.

---

### Task 1: Screens self-test page, window pictures, demo recordings

**Files:**
- Create: `app/ui/selftest-screens.html`, `app/ui/js/selftest/main-screens.js`, `app/ui/js/selftest/drive.js`, `app/ui/js/selftest/checks-screens-harness.js`, `app/ui/js/main.js`, `app/ui/js/app.js`, `app/src-tauri/src/capture.rs`, `app/src-tauri/tests/common/demo.rs`, `app/src-tauri/tests/screens.rs`
- Modify: `app/ui/index.html`, `app/src-tauri/src/selftest.rs`, `app/src-tauri/src/main.rs`, `app/src-tauri/Cargo.toml`

**Interfaces:**
- Consumes: the stage-1 harness; `register(name, fn, limitMs)` from stage 5 (add the third argument here if it is not there yet).
- Produces (Rust): `PAGES` gains `selftest-screens.html`. In a self-test run the app's own commands are registered beside the self-test ones. Command `selftest_capture(name) -> u64` (a 1280-pixel-wide PNG of the whole web view written as `<name>.png`; the same name rule as `selftest_save_png`). Command `selftest_paths() -> { demo, demo_late, desk }`, the folders named by `OPEN_ENO_APP_SELFTEST_RECORDINGS`.
- Produces (Rust tests): `demo::rows() -> Vec<[f64; 4]>`, `demo::encode`, `demo::write_all(dir) -> Recordings`; in `screens.rs`: `fn front() -> &'static Run` (one shared run of `selftest-screens.html`, `TZ=UTC`, a fresh sessions folder under `CARGO_TARGET_TMPDIR` given to the app the way the session-engine stage provides, limit 600 s); `Run::dir()` and `Run::sessions_dir()` (added to `tests/common/mod.rs`); `picture(name) -> (u32, u32, Vec<u8>)` (a saved PNG decoded to RGBA); `close(a: [u8; 3], b: [u8; 3], within: u8) -> bool`; `distinct_colours(rgba) -> usize`; `decode_all(decoder, bytes) -> Vec<Sample>`; `no_webgl_expected()` as in `webview.rs`. Task 11 adds `hidden()` (the same with `OPEN_ENO_APP_SELFTEST_WINDOW=hidden`), `fresh_sessions_dir(tag)`, `start_app(tag, sessions, env) -> Child`, `run_app_with(tag, sessions, env) -> Run`, `wait_for_progress(child, name)` (polls the run's `progress.json` until a check of that name has ended) and `kill(child)`; Task 10 adds `newest_csv(dir)` and `csv_rows(path) -> Vec<Vec<String>>`.
- Produces (JS): `mountApp(root, { still = false }) -> App` in `app.js` (`App`: `go(screen)`, `screen()`, `state`, `dispose()`); `index.html` and `selftest-screens.html` both hold only `<div id="app"></div>` and one module, and both call `mountApp`. `drive.js`: `el(role)` (the one element with `data-role="<role>"`, failing if none or several), `text(role)`, `click(role)`, `press(key, role)`, `type(role, text)`, `until(fn, ms)`, `capture(name)`. Every element a check needs carries a `data-role`.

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
fn the_backend_can_take_a_picture_of_the_window() {
    let run = front();
    let c = run.result("capture_probe");
    assert_eq!(c["pass"], true, "{c}");
    let (w, h, rgba) = picture("capture_probe");
    assert_eq!(w, 1280);
    assert!((780..=820).contains(&h));
    // An amber square drawn by CSS at 100,100 to 200,200 and, when WebGL exists, stage 1's lit sphere.
    let at = |x: u32, y: u32| { let i = ((y * w + x) * 4) as usize; [rgba[i], rgba[i + 1], rgba[i + 2]] };
    assert!(close(at(150, 150), [0xf2, 0xb3, 0x3d], 8));
    assert!(close(at(20, 20), [0x12, 0x18, 0x26], 8));
    if !no_webgl_expected() {
        assert!(c["info"]["canvas_lit_pixels_in_picture"].as_u64().unwrap() > 5000);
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

  `capture_probe` adds the square and a WebGL canvas to the page, calls `capture`, and removes them. `canvas_lit_pixels_in_picture` is counted by the Rust side inside the canvas's rectangle, which the check reports.

- [ ] **Step 2: Run them.** `cd app/src-tauri && cargo test --test screens -- --test-threads=1`. Expected: FAIL.
- [ ] **Step 3: Implement the demo recordings and the page shell.** `mountApp` shows an empty Start screen for now.
- [ ] **Step 4: Implement `selftest_capture`** in `capture.rs`: through `WebviewWindow::with_webview`, call the web view's `takeSnapshotWithConfiguration:completionHandler:` with a snapshot width of 1280, turn the image into PNG bytes, and write them. macOS only; the crate is Mac-only at this stage.
- [ ] **Step 5: Run the tests.** Expected: PASS, 3 tests. If the picture lacks the WebGL canvas, that is a finding about this web view: report what the picture shows and stop; Tasks 3 to 12 depend on it.
- [ ] **Step 6: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: screens self-test page; the backend can take a picture of the window; demo recordings"
```

### Task 2: Shell: state, screens, wording, keyboard

**Files:**
- Create: `app/ui/js/backend.js`, `app/ui/js/wording.js` (or extend it if stage 5 made it), `app/ui/js/format.js`, `app/ui/js/model/tally.js`, `app/ui/js/screens/frame.js`, `app/ui/css/app.css`, `app/ui/js/selftest/checks-screens-shell.js`
- Modify: `app/ui/js/app.js`, `app/ui/css/tokens.css`, `app/ui/js/selftest/main-screens.js`, `app/src-tauri/tests/build.rs`
- Test: `app/src-tauri/tests/screens.rs`

**Interfaces:**
- Produces (`backend.js`): `call(command, args) -> Promise` and `on(event, fn) -> unlisten`; no other module names `window.__TAURI__`.
- Produces (`app.js`): `state` with `settings`, `link`, `contact`, `session` (`null` or `{ id, kind, planned_seconds, lines, stretches, phase }`), and `subscribe(fn)`; `go(screen, params)` for `start`, `fit`, `session`, `summary`, `network`, `log`. `metrics` lines are appended to `state.session.lines` whichever screen is showing.
- Produces (`frame.js`): the frame every screen sits in: a heading that takes focus when the screen changes, a `role="alert"` line for the link's `reason` and for a rejected command's sentence, and a `role="status"` line.
- Produces (`tally.js`): `tally(lines) -> { focused, calm, neither, no_reading, baseline, longest_focused, longest_calm }` (seconds; a line with `in_baseline` counts as baseline, otherwise by its `state`; a line outside the baseline whose `state` is `null`, as in a Record-only session, is counted in none of them); `byStretch(lines, stretches) -> [{ label, note, seconds, ...tally }]`; `trace(lines, kind) -> [{ second, z | null }]`.
- Produces (`format.js`): `clock(seconds)` (`12:48`, `1:22:10`), `span(seconds)` (`9 min 40 s`, `2 h 35 min`), `day(unix)`, `time(unix)`, `share(part, whole)` (`78%`, or a dash when whole is 0).
- Produces (`tokens.css`): `--good #3ed6c8`, `--weak` (the amber), `--off #ff6b6b`, `--focus-ring`. State is never shown by colour alone: good is a circle, weak a square, off a triangle, each with its word.
- Produces (`wording.js`): `WORDS`, `SIDES_CONFIRMED = false`, `areaName(id)`. Draft sentences this plan fixes, for the owner:
  - Kinds: "Focus: music that follows the focus index while you work." "Meditation: slower music that follows the calm index." "Record only: no music or brain view. Just save the signal."
  - States: "Focused", "Calm", "Neither", "No reading", "Baseline".
  - What they mean (shown on Session and Summary behind "What do these mean?"): "The focus index is beta power divided by alpha plus theta power at the two central sensors. The calm index is the share of alpha power. 'Focused' and 'calm' mean that index stayed above the level set by the first minute of this session. They are numbers computed from four sensors. They are not a measurement of your state of mind."
  - Brain view: "Areas are estimated from four sensors through a standard head. Links are measured between sensors." "Middle is the least reliable area." "Which sensor sits on which side of the head has not been confirmed for this headset." "Links appear after 40 seconds of usable signal."
  - "Recordings stay on this computer. Nothing is uploaded."

- [ ] **Step 1: Write the failing tests:**

```rust
#[test]
fn every_screen_is_reached_and_used_by_keyboard() {
    let s = &front().result("shell")["info"];
    assert_eq!(s["screens_reached_by_keyboard"], serde_json::json!(
        ["start", "fit", "session", "summary", "network", "log"]));
    assert_eq!(s["focus_on_heading_after_each_change"], true);
    assert_eq!(s["controls_without_a_name"], serde_json::json!([]));
    assert_eq!(s["controls_tab_cannot_reach"], serde_json::json!([]));
    assert_eq!(s["focus_ring_visible"], true);
    assert_eq!(s["still_stops_transitions"], true);
    assert_eq!(s["rejected_command_sentence_in_alert"], true);
    assert_eq!(s["text_not_from_wording_file"], serde_json::json!([]));
    assert_eq!(s["left_or_right_in_text"], serde_json::json!([]));
}

#[test]
fn the_tally_adds_up() {
    let t = &front().result("tally")["info"];
    assert_eq!(t["parts_sum_to_lines"], true);
    assert_eq!(t["equals_backend_stretches"], true);
    assert_eq!(t["gap_counted_as_no_reading_seconds"], 30);
    assert!(t["focused_seconds"].as_u64().unwrap() >= 30);
    assert!(t["longest_focused"].as_u64().unwrap() <= t["focused_seconds"].as_u64().unwrap());
}
```

  Extend `page_loads_nothing_from_outside` in `tests/build.rs` to walk every `.html`, `.css` and `.js` file under `app/ui/` except `vendor/`. `shell` runs once at the end of the run, when every screen exists; until then the test fails, which is expected through Task 10. `rejected_command_sentence_in_alert` calls `connect` with an id no headset has and reads the alert. `tally` runs a whole Focus session on **demo** (speed 50, saved) through the commands, then compares `tally` and `byStretch` on the `metrics` lines it received with `read_session` and `list_sessions`. `text_not_from_wording_file` walks the visible text of each screen and lists any that is neither in `WORDS`, nor a number, date, label or name from data.

- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement the shell.** Screens are placeholders with their headings.
- [ ] **Step 4: Run the tests.** Expected: `the_tally_adds_up` passes; `every_screen_is_reached_and_used_by_keyboard` fails only on what later tasks add. Say so in the report.
- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: page shell, shared state, wording in one file, totals from the per-second lines"
```

### Task 3: The 3D stage, the glass head and the brain

**Files:**
- Create: `app/ui/assets/meshes.json`, `app/ui/assets/VERSION`, `app/ui/assets/CREDITS.md`, `app/ui/js/scene3d/stage.js`, `app/ui/js/scene3d/meshes.js`, `app/ui/js/scene3d/head.js`, `app/ui/js/scene3d/brain.js`, `app/ui/css/scene.css`, `app/ui/js/selftest/checks-screens-3d.js`
- Test: `app/src-tauri/tests/screens.rs`

**Interfaces:**
- Produces (`stage.js`): `createStage(container, { still, testable }) -> Stage | null` (`null` without WebGL, after putting `WORDS.no_3d` in the container). `Stage`: `scene`, `camera`, `place(direction, distance, target)`, `renderNow()` (draws at once, outside an animation frame), `project([x, y, z]) -> { x, y, behind }` in canvas pixels, `pixels() -> { width, height, data }` (needs `testable`, which keeps the drawing buffer), `still`, `onFrame(fn)`, `dispose()`. Drag turns, scroll zooms; with the canvas focused the arrow keys turn by 10 degrees, `+` and `-` zoom, `0` resets. It draws only in animation frames and once on `visibilitychange` to visible.
- Produces: `loadMeshes() -> Promise<Meshes>`; `createHead(stage, meshes)`; `createBrain(stage, meshes) -> { mesh, inside([x, y, z], room_mm) -> boolean, shade(weights, colours) }`.
- `meshes.json` holds `scale`, `head` and `brain` only. `VERSION` records where each came from, the date and the SHA-256 of each asset file; `CREDITS.md` names the head scan (Lee Perry-Smith, CC BY 3.0), the fsaverage surface (FreeSurfer) and three.js, as the prototypes' credits do.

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

  The fractions are measured as stage 1's `three_renders` measured them, on a 640 by 480 canvas. `assert_asset_sums_match_version` hashes every file in `app/ui/assets/` and finds each sum in `VERSION`.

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
- Consumes: Task 3; the `contact` and `trace` events. `fit.json` is taken as data from the fit-view prototype's `assets/fit.json` (ear-cushion rings, band profile, the four contact sites on this head mesh), recorded in `VERSION`.
- Produces: `createFitView(container, meshes, fit, opts) -> { setContact({ A2, A1, C4, C3 }), focus(sensor), reset(), stage, dispose() }`: the head with a plain headset on it (band, two cups, cushions, drawn from `fit.json`'s rings and band profile) and four contact marks coloured and shaped by state.
- Produces (`fit.js`): the screen. A heading (`WORDS.fit.heading`), the view, four cards (sensor name, where its contact is on the headset without naming a side, its state in a shape and a word), one line of advice for the worst contact (`WORDS.fit.advice[state][sensor]`), a strip of the four signals from `trace`, "Start the session" and "Back". With a weak contact the start button stays and `WORDS.fit.weak_warning` shows; with one off, `WORDS.fit.off_warning`. Pressing a card turns the view to that contact. Opened from the Session screen it is a dialog over the session with "Back to the session" only, and Escape closes it.

- [ ] **Step 1: Write the failing test:**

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
    // The demo recording: all four good.
    assert_eq!(r["demo"]["cards"], serde_json::json!(["good", "good", "good", "good"]));
    assert_eq!(r["demo"]["no_warning_shown"], true);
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

  The check opens each recording with `open_replay` (speed 20), goes to Fit, and waits for five `contact` events. A mark's colour is read from `stage.pixels()` at `stage.project` of the contact after `focus(sensor)`, and must be within 40 per channel of the state's token colour. `headset_pixels` counts pixels that differ between a render with the headset and one without.

- [ ] **Step 2: Run it.** Expected: FAIL.
- [ ] **Step 3: Implement the view and the screen.** The headset's shape is this repository's own drawing, sized to `fit.json`.
- [ ] **Step 4: Run the test, then read `fit_demo.png` and `fit_desk.png`** (the check captures both). Say in the report what they show.
- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: Fit screen with the 3D headset and four contacts from the backend"
```

### Task 5: The brain view: five areas, and six links inside the brain

**Files:**
- Create: `app/ui/assets/areas-display.json`, `app/ui/js/scene3d/areas-view.js`, `app/ui/js/scene3d/links.js`, `app/ui/js/scene3d/ramp.js`, `app/ui/js/ui/brain-panel.js`, `app/ui/css/brain.css`, `app/ui/js/selftest/checks-screens-brain.js`
- Modify: `app/ui/assets/VERSION`, `app/ui/js/selftest/main-screens.js`
- Test: `app/src-tauri/tests/screens.rs`

**Interfaces:**
- Consumes: Task 3; `metrics.areas` and `metrics.links` (`value`, `drawn`, `threshold` per band, six pairs in the order A2–A1, A2–C4, A2–C3, A1–C4, A1–C3, C4–C3).
- Produces (`ramp.js`): `rampColour(v)` for v from 0 to 1 through `#4a6fe0`, `#3ed6c8`, `#f2b33d`; `areaShares(areas, band) -> [5] | null` (`areas.share[band]`, the backend's own numbers; `null` when `areas` is).
- Produces (`app/ui/assets/areas-display.json`): `{ areas: [{ id, sensor, node: [x, y, z], label: [x, y, z] }], shade, shade_shape }`: the five areas in the order of `AREA_IDS` (`sensor` is `C3`, `C4`, `A1`, `A2`, `null`), node and label positions in the coordinates of `meshes.json`, and `shade` a base64 array of one byte per brain vertex per area. Taken as data from `areas.nodes`, `areas.shade` and `areas.shade_shape` of the network-view prototype's `assets/model.json` (which its model script computed for these same five areas and this same brain mesh), with its source and SHA-256 added to `VERSION`. A check requires the order to match what the backend sends.
- Produces (`links.js`): `LINK_ENDS`: the pair of areas each of the six sensor pairs is drawn between, by the `sensor` of `areas-display.json` (the area whose sensor is A2, A1, C4 or C3; `middle` has no sensor and is in none). `fibres(from, to, brain) -> { points, outside }`: a bundle of thin strands along a curve whose centre line lies inside the brain surface, chosen as the least bent of a set of bends that stays inside, the bundle narrowed until at most 3 in 100 of its points are outside, and those moved onto the centre line.
- Produces (`areas-view.js`): `createAreasView(container, meshes, areas, opts) -> { setValues({ shares, links }, at_once), setLinksShown(on), select(id), onSelect(fn), fibreCheck() -> { points, outside }, show(what), stage, dispose() }` (`show` takes `all`, `links` or `brain`, for the checks). Nodes inside the brain sized and coloured by share; each area's cortex softly shaded in its colour; a link is drawn only where `drawn` is true, its brightness by `value`; names set clear of the brain with a line to each node. Still: no moving light on the strands, no breathing nodes, values change at once.
- Produces (`brain-panel.js`): `createBrainPanel(container, { live }) -> { setBand(band), setLine(metrics_line), dispose() }`: the view, three band buttons, a "Show links" switch, the fixed caption lines of Task 2, and beside the view a list of the five areas with their shares and of the six links with value and whether drawn, each link named by its two sensors. Before the first links the list says `WORDS.brain.links_wait`. A line with no reading empties the values and says `WORDS.states.no_reading`.

- [ ] **Step 1: Write the failing test:**

```rust
#[test]
fn links_are_drawn_inside_the_brain_and_only_when_they_stand_above_the_null() {
    let r = &front().result("brain_view")["info"];
    assert_eq!(r["link_ends_with_middle"], 0);
    assert_eq!(r["display_ids"], serde_json::json!(
        ["left_upper", "right_upper", "left_lower", "right_lower", "middle"]));
    assert_eq!(r["names_shown"], serde_json::json!(
        ["Upper · C3", "Upper · C4", "Lower · A1", "Lower · A2", "Middle"]));
    assert_eq!(r["list_equals_metrics_line"], true);
    assert_eq!(r["links_named_by_sensors"], true);
    assert_eq!(r["at_second_30"]["list_says_links_wait"], true);
    assert_eq!(r["at_second_120"]["links_listed_as_drawn"], r["at_second_120"]["links_drawn_in_metrics"]);
    assert_eq!(r["no_reading_line_empties_the_view"], true);
    assert_eq!(r["caption_lines_present"], true);
    assert_eq!(r["band_buttons"], serde_json::json!(["theta", "alpha", "beta"]));
    if no_webgl_expected() {
        return;
    }
    assert!(r["fibres"]["points"].as_u64().unwrap() > 1000);
    assert!(r["fibres"]["outside"].as_f64().unwrap() / r["fibres"]["points"].as_f64().unwrap() <= 0.03);
    for view in ["front", "side", "top"] {
        let v = &r["at_second_120"]["links_only"][view];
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

  The check runs a Focus session on **demo** through the commands (speed 20, not saved) and feeds the panel the real lines of seconds 30 and 120. `links_only` renders `show("links")` and compares it, pixel by pixel, with the outline from `show("brain")` at the same camera. The stage-2 tests found two of the six links drawn for this noise (A2–A1 and A1–C3); the check takes what the line says, not that expectation. The 0.5 % allowance is for the outline's soft edge (builder's bound).

- [ ] **Step 2: Run it.** Expected: FAIL.
- [ ] **Step 3: Implement the view and the panel.**
- [ ] **Step 4: Run the test, then read `brain_120.png`** (captured by the check): five named nodes, links between outer nodes inside the brain, no text saying left or right. Say in the report what it shows.
- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: brain view with five areas and the six sensor links drawn inside the brain"
```

### Task 6: Start

**Files:**
- Create: `app/ui/js/screens/start.js`, `app/ui/css/start.css`, `app/ui/js/selftest/checks-screens-start.js`
- Test: `app/src-tauri/tests/screens.rs`

**Interfaces:**
- Consumes: `load_settings`, `save_settings`, `find_headsets`, `connect`, `open_replay`, `list_sessions`, the `link` event.
- Produces: the screen. The link's state in words at the top. Three kind cards as radio buttons. Length: 15, 25, 45 minutes or "Until I stop". Switches: Music, Brain view, Save the recording (Record only turns the first two off and locks them). "Check the fit", enabled once a source is connected. With no source: the sentence for what was found (`WORDS.start.no_headset`, the chooser when several are paired, or the backend's own sentence when Bluetooth is off or not permitted), "Look again", and "Open a recording". The three newest sessions, an unfinished one marked, or `WORDS.start.nothing_saved`. `WORDS.privacy`. Every change is saved with `save_settings`.

- [ ] **Step 1: Write the failing test:**

```rust
#[test]
fn start_offers_the_choices_and_says_what_is_connected() {
    let r = &front().result("start")["info"];
    assert_eq!(r["kinds"], serde_json::json!(["focus", "meditation", "record_only"]));
    assert_eq!(r["lengths_seconds"], serde_json::json!([900, 1500, 2700, null]));
    assert_eq!(r["before_any_source"]["check_the_fit_enabled"], false);
    assert_eq!(r["before_any_source"]["says_what_was_found"], true);
    assert_eq!(r["before_any_source"]["offers_open_a_recording"], true);
    assert_eq!(r["after_open_replay"]["check_the_fit_enabled"], true);
    assert_eq!(r["after_open_replay"]["link_line_says_replay"], true);
    assert_eq!(r["record_only_locks_music_and_brain_view"], true);
    assert_eq!(r["choices_survive_a_reload_of_settings"], true);
    assert_eq!(r["with_no_sessions"]["says_nothing_saved"], true);
    assert_eq!(r["arrow_keys_change_the_kind"], true);
}
```

  `says_what_was_found` is true when the screen shows `WORDS.start.no_headset` and `find_headsets` returned none, or shows a chooser with as many entries as it returned; the check never writes a headset's name into its report.

- [ ] **Step 2: Run it.** Expected: FAIL.
- [ ] **Step 3: Implement the screen.**
- [ ] **Step 4: Run the test.** Expected: PASS.
- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: Start screen"
```

### Task 7: Session

**Files:**
- Create: `app/ui/js/screens/session.js`, `app/ui/js/ui/index-trace.js`, `app/ui/js/ui/task-switch.js`, `app/ui/css/session.css`, `app/ui/js/selftest/checks-screens-session.js`
- Modify: `app/ui/js/app.js`
- Test: `app/src-tauri/tests/screens.rs`

**Interfaces:**
- Consumes: `start_session`, `switch_task`, `add_marker`, `end_session`; the `metrics`, `session`, `contact` and `link` events; `createBrainPanel`; `createSound`, `createSoundPanel`; `tally`, `trace`.
- Produces (`index-trace.js`): `createIndexTrace(canvas, { kind, window_seconds }) -> { set(lines, stretches, levels), dispose() }`: the kind's z over time, a line at the baseline (z = 0) and one at the level where the state begins (`enter_sd` from `session.json`'s rule numbers), the baseline period shaded, seconds with no reading left empty (never joined across), and under it a strip coloured by task when `stretches` is given. It redraws when data arrives, not in animation frames. Beside it, as text: the latest value and the state.
- Produces (`task-switch.js`): `createTaskSwitch(container, { labels, onSwitch({ label, note }) })`: the current label with its own clock, one button per saved label, "New label" (a text field; Enter adds it to `settings.task_labels` and switches), an optional note field. Labels are cut to 60 characters and notes to 200, and always set as text.
- Produces (`session.js`): the screen. Kind and session clock (`clock(lines.length)`, and "of 25:00" when a length was planned); a contact summary that opens the Fit dialog; the task switch; the brain panel (when Brain view is on and the kind is not Record only); the trace with "Focused for" (or "Calm for") and the baseline countdown (`WORDS.session.baseline`); the sound line (preset name, volume, mute, "Sound settings" opening the stage-5 panel in a dialog); "Add a marker"; "End session". Sound starts inside the click that starts the session and follows `onMetrics`. On `session` `paused`: the clock stops, `sound.pause()`, and the alert shows the link's reason and that the app is trying again; on `running`: `sound.resume()`. On `ended`, or after `end_session` answers: `sound.stop()` and go to Summary. If `sound.status()` is `blocked`, a button brings the sound back.

- [ ] **Step 1: Write the failing test:**

```rust
#[test]
fn a_focus_session_runs_from_start_to_summary_on_the_demo_recording() {
    let r = &front().result("session_focus")["info"];
    assert_eq!(r["baseline_message_until_second_60"], true);
    assert_eq!(r["no_state_shown_in_baseline"], true);
    assert_eq!(r["clock_equals_lines_at_every_sample"], true);
    assert_eq!(r["task_switches_sent"], 2);
    assert_eq!(r["task_clock_restarted_on_switch"], true);
    assert_eq!(r["marker_sent"], 1);
    assert_eq!(r["time_in_state_equals_tally"], true);
    assert_eq!(r["no_reading_shown_during_the_gap"], true);
    assert_eq!(r["trace_empty_during_the_gap"], true);
    assert_eq!(r["sound_status_while_running"], "running");
    assert_eq!(r["sound_status_after_end"], "off");
    assert_eq!(r["fit_dialog_opened_and_session_kept_counting"], true);
    assert_eq!(r["two_presses_of_end_sent_one_command"], true);
    assert_eq!(r["late_metrics_after_end_ignored"], true);
    assert_eq!(r["screen_after_end"], "summary");
    assert_eq!(r["label_with_markup_shown_as_text"], true);
    assert_eq!(r["long_label_cut_to"], 60);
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
}
```

  `session_focus` drives the real controls: Start (Focus, "Until I stop", all switches on), Fit, "Start the session", then **demo** at speed 20 with sound at volume 0; it switches to `Email` at second 100 and to the label `Read, "notes" <b>` at second 180, adds a marker at 200, opens and closes the Fit dialog near 220, and lets the end of the replay end the session (a second run of 60 s is ended by pressing "End session" twice quickly). It captures `session_focus` near second 130 and `session_no_reading` near second 265. `session_meditation` runs **demo-late** as Meditation, `session_desk` runs **desk** as Record only; all three are saved, for Tasks 8 to 10.

- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement the trace, the task switch and the screen.**
- [ ] **Step 4: Run the tests, then read `session_focus.png` and `session_no_reading.png`.** Say in the report what they show.
- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: Session screen: clock, tasks, live brain view, index trace, sound, markers"
```

### Task 8: Summary

**Files:**
- Create: `app/ui/js/screens/summary.js`, `app/ui/css/summary.css`, `app/ui/js/selftest/checks-screens-summary.js`
- Test: `app/src-tauri/tests/screens.rs`

**Interfaces:**
- Consumes: `read_session`, `reveal`; `tally`, `byStretch`, `createIndexTrace`, `createBrainPanel`.
- Produces: the screen, for any `session_id` (just ended, or opened from the Log). A line saying the kind, the day and time, the length, and whether it was recorded in full, in parts, or is unfinished. Four totals: focused, calm, neither, no reading (and the baseline's length in small text); the longest focused (or calm) stretch. The whole session's trace with the task strip. A table by task: label, time, time in the kind's state. A brain view card showing the session's mean line, with "Explore the network". The recording: folder name, the channel order and rate, samples, lost samples, markers, parts, and "Show in Finder"; for a session that was not saved, `WORDS.summary.not_saved`. "Open the work log" and "Done". A Record-only session shows the recording and the task table without states.

- [ ] **Step 1: Write the failing test:**

```rust
#[test]
fn the_summary_shows_the_numbers_that_were_saved() {
    let r = &front().result("summary")["info"];
    for s in ["focus", "meditation", "desk"] {
        assert_eq!(r[s]["totals_equal_tally_of_metrics_jsonl"], true, "{s}");
        assert_eq!(r[s]["task_table_equals_backend_stretches"], true, "{s}");
        assert_eq!(r[s]["samples_and_lost_equal_entry"], true, "{s}");
        assert_eq!(r[s]["shows_a_path"], false, "{s}");
    }
    assert_eq!(r["focus"]["totals_sum_to_length"], true);
    assert_eq!(r["focus"]["task_rows"], 3);
    assert_eq!(r["focus"]["lost_samples_shown"], 7500);
    assert_eq!(r["desk"]["state_totals_present"], false);
    assert_eq!(r["not_saved"]["says_not_saved"], true);
    assert_eq!(r["not_saved"]["in_list_sessions"], false);
    // Eight hours of lines (the demo's real lines, repeated) are drawn quickly.
    assert_eq!(r["eight_hours"]["lines"], 28800);
    assert!(r["eight_hours"]["trace_draw_ms"].as_f64().unwrap() < 100.0);
    assert!(r["eight_hours"]["tally_ms"].as_f64().unwrap() < 100.0);
}
```

  The 100 ms bounds are the builder's.

- [ ] **Step 2: Run it.** Expected: FAIL.
- [ ] **Step 3: Implement the screen.** The trace draws at most two points per pixel column.
- [ ] **Step 4: Run the test, then read `summary.png`** (captured for the focus session).
- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: Summary screen from the saved session"
```

### Task 9: Network

**Files:**
- Create: `app/ui/js/screens/network.js`, `app/ui/js/ui/links-strip.js`, `app/ui/js/model/links-by-task.js`, `app/ui/css/network.css`, `app/ui/js/selftest/checks-screens-network.js`
- Test: `app/src-tauri/tests/screens.rs`

**Interfaces:**
- Consumes: `read_session`; `createBrainPanel`.
- Produces (`links-by-task.js`): `linkWindows(lines) -> [{ window_end_s, value, drawn }]` (one per distinct `links.window_end_s`); `meanByStretch(windows, stretches, band, pair) -> [{ label, mean | null, windows }]` (a window belongs to the stretch its end falls in); `sessionMean(lines, band) -> { shares, links }`.
- Produces (`links-strip.js`): six rows over the session's length, one per sensor pair, each window drawn by value where `drawn` and left empty where not or where there were no links; the task strip under it; a mark at the scrubber's second.
- Produces (`network.js`): the screen: band buttons; a scrubber (a range input over the session's seconds, with the minute and task in words beside it); "Play the session" (moves the scrubber a second every 50 ms; with reduced motion it steps once per press); the brain panel showing the scrubbed second's line; the strip; the strongest drawn links at that second; for a chosen pair, its mean by task; "Compare with the session average" (shows the session's mean beside the scrubbed values); "Back".

- [ ] **Step 1: Write the failing test:**

```rust
#[test]
fn the_network_screen_replays_the_saved_links() {
    let r = &front().result("network")["info"];
    assert_eq!(r["bands"], serde_json::json!(["theta", "alpha", "beta"]));
    assert_eq!(r["panel_line_equals_metrics_at_scrubbed_second"], true);
    assert_eq!(r["arrow_key_moved_scrubber_by_one_second"], true);
    assert_eq!(r["strip_windows"], r["distinct_link_windows_in_metrics"]);
    assert_eq!(r["strip_empty_before_second_40"], true);
    assert_eq!(r["strip_empty_where_not_drawn"], true);
    assert_eq!(r["by_task_means_equal_independent_sum"], true);
    assert_eq!(r["position_words_name_minute_and_task"], true);
    assert_eq!(r["play_reached_the_end"], true);
    assert_eq!(r["desk_session_says_no_links"], true);
}
```

  `by_task_means_equal_independent_sum` recomputes the means in the check from the raw lines by a plain loop written apart from `links-by-task.js`.

- [ ] **Step 2: Run it.** Expected: FAIL.
- [ ] **Step 3: Implement the screen.**
- [ ] **Step 4: Run the test, then read `network.png`** (captured at second 130, alpha).
- [ ] **Step 5: Run every check in Global Constraints, then commit.**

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
- Produces (`model/log.js`): `weekOf(unix) -> { start_unix, days: [7] }` (weeks begin on Monday); `byDay(entries, week) -> [7 × { focused, calm, neither, no_reading, baseline }]`; `byLabel(entries, week) -> [{ label, seconds, focused, calm }]`; `rows(entries, week, label | null) -> [{ session_id, started_unix, kind, label, note, seconds, focused, calm, unfinished }]` (one per stretch, newest first; a stretch belongs to the day and week it began).
- Produces (`log.js`): the screen: the week with "Earlier" and "Later"; the stacked bars by day with the same numbers in a table; the table by label (time, share in state); the entries, filtered by label buttons, each a button that opens that session's Summary, an unfinished session marked `WORDS.log.unfinished`; "Edit labels" (the quick-switch list); "Export as CSV", which then shows the file's name, the number of rows and "Show in Finder"; "New session". With no sessions: `WORDS.log.empty`.

- [ ] **Step 1: Write the failing test:**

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
    assert_eq!(r["csv"]["file_name_shown"], true);
    assert_eq!(r["csv"]["two_presses_one_file"], true);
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

  `two_hundred_sessions` gives `model/log.js` and the screen the real entries of this run repeated to 200 with their start times moved back a day at a time (the 200 ms bound is the builder's). `csv_rows` is a small CSV reader written in the test file.

- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement the model and the screen.**
- [ ] **Step 4: Run the tests, then read `log.png`.** `every_screen_is_reached_and_used_by_keyboard` (Task 2) must now pass too.
- [ ] **Step 5: Run every check in Global Constraints, then commit.**

```bash
git add app
git commit -m "app: Log screen by day and label, with CSV export"
```

### Task 11: When things go wrong, hidden windows, reduced motion

**Files:**
- Create: `app/ui/js/selftest/checks-screens-wrong.js`, `docs/app/hardware-checks.md`
- Modify: whichever screens the checks find wanting; `app/src-tauri/tests/screens.rs`, `mkdocs.yml`

**Interfaces:**
- Consumes: everything above; `OPEN_ENO_APP_SELFTEST_WINDOW=hidden`; a second and third run of the app on one sessions folder.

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

  `OPEN_ENO_APP_SELFTEST_CHECKS` names which group of checks `main-screens.js` runs (default: all but these two); it is read through a new command `selftest_checks() -> String`. `follows_the_system_setting` confirms that `still` is set from `matchMedia("(prefers-reduced-motion: reduce)")` and follows its `change` event; the check cannot change the system's setting, so it confirms the listener is attached and that `mountApp(root, { still: true })` gives the same state. `two_brain_renders...` renders the brain view twice with `renderNow`, a second apart, with links drawn.

- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement the checks and fix what they find.**
- [ ] **Step 4: Write `docs/app/hardware-checks.md`** and add it to `mkdocs.yml`: the checks that need a headset and a person, each with what to do and what the screen must show, to be run before the first version is called done (design section 12). No headset paired; several paired; Bluetooth off; Bluetooth permission refused; connect; the Fit screen with each contact lifted in turn (this is also the check that settles which sensor is on which side; only after it may `SIDES_CONFIRMED` change, and that is the owner's decision); a ten-minute session; the headset switched off mid-session (the session pauses, the music fades, the alert says what happened, and on return the session goes on with the gap shown as no reading); quitting mid-session. Link loss cannot be produced without a headset unless the session-engine stage offers a way; say so on the page.
- [ ] **Step 5: Run the tests.** Expected: PASS.
- [ ] **Step 6: Run every check in Global Constraints, then commit.**

```bash
git add app docs/app/hardware-checks.md mkdocs.yml
git commit -m "app: hidden-window sessions, unfinished sessions and reduced motion checked; hardware checklist"
```

### Task 12: Screenshots, READMEs and documents

**Files:**
- Create: `docs/app/screens/start.png`, `fit.png`, `session.png`, `session-no-reading.png`, `summary.png`, `network.png`, `log.png`, `sound-settings.png`, `start-nothing-connected.png` (all under `docs/app/screens/`), `docs/app/screens.md`, `app/ui/js/selftest/checks-screens-shots.js`
- Modify: `README.md`, `app/README.md`, `mkdocs.yml`, `Cargo.toml` (add `docs/app/screens/` to `exclude`), `app/src-tauri/tests/screens.rs`

**Interfaces:**
- Consumes: `capture`; the three sessions saved by Task 7; `mountApp(root, { still: true })`.

- [ ] **Step 1: Write the failing test:**

```rust
const SHOTS: [&str; 9] = ["start", "fit", "session", "session_no_reading", "summary", "network",
    "log", "sound_settings", "start_nothing_connected"];

#[test]
fn every_screen_has_a_picture_and_fits_the_smallest_window() {
    let r = &front().result("shots")["info"];
    for name in SHOTS {
        let (w, h, rgba) = picture(&format!("shot_{name}"));
        assert_eq!(w, 1280, "{name}");
        assert!((780..=820).contains(&h), "{name}");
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
fn the_readmes_show_the_committed_pictures() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (readme, prefix) in [("README.md", "docs/app/screens/"), ("app/README.md", "../docs/app/screens/")] {
        let text = std::fs::read_to_string(root.join(readme)).unwrap();
        for file in ["start.png", "fit.png", "session.png", "summary.png", "network.png", "log.png"] {
            assert!(text.contains(&format!("]({prefix}{file})")), "{readme}: {file}");
            let png = std::fs::read(root.join("docs/app/screens").join(file)).unwrap();
            assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        }
        assert!(!text.contains("```sh"), "{readme}");
    }
}
```

  `shots` runs last in the front run, with the app still (`still: true`) and the window at 1280 by 800. It captures each screen in a fixed state: Start with **demo** open; Fit on **demo**; Session at second 130 of a fresh Focus run on **demo** at speed 20 (and at second 265, in the gap); the Summary, Network (second 130, alpha) and Log (week of 14 December) of the session saved in Task 7; the sound settings dialog; Start with no source. The window is then set to 1024 by 700 (a self-test command `selftest_resize(width, height)`) and each screen is measured. `elements_cut_off` lists `data-role` elements whose content is wider or taller than their box; `elements_overlapping` lists pairs of sibling `data-role` elements whose boxes intersect.

- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement the check and `selftest_resize`; fix any layout the smallest window breaks.**
- [ ] **Step 4: Run the tests.** The first passes; the second still fails (no committed pictures).
- [ ] **Step 5: A person reads every picture before it is committed.** Open each of the nine `shot_*.png` files from the run's folder. For each, confirm and write in the report: it shows the screen it is named for, laid out as the mockup was; the numbers are the demo's; no user name, path, headset name or address is visible; no text says left or right or claims a measured mental state; the 3D view shows the brain with links inside it (Session, Network) or the headset on the head (Fit). A picture that fails any of these is not committed: fix the screen and run again. Only then copy them:

```bash
mkdir -p docs/app/screens
for n in start fit session summary network log; do cp "$RUN/shot_$n.png" "docs/app/screens/$n.png"; done
cp "$RUN/shot_session_no_reading.png" docs/app/screens/session-no-reading.png
cp "$RUN/shot_sound_settings.png" docs/app/screens/sound-settings.png
cp "$RUN/shot_start_nothing_connected.png" docs/app/screens/start-nothing-connected.png
```

  (`$RUN` is the front run's folder under `app/src-tauri/target/tmp/`.)

- [ ] **Step 6: READMEs and the page.** Root `README.md`, section "The Mac app": two factual sentences on what the app does at this stage and the six main pictures, each with alt text saying what the screen shows and one line saying the pictures come from a replayed, synthesized recording, not from a person. `app/README.md`: the same six, how to run the app and the tests, with `bash` fences. `docs/app/screens.md` (added to `mkdocs.yml`): all nine pictures, each screen's purpose in a sentence, what every number on it is computed from, the fixed caption and the sides notice, how the pictures were made, and what has not been checked (a headset, a person's use, other Macs). These documents describe what the code does; any sentence about what the app is for, or what people should conclude from its numbers, is drafted in the report for the owner and not committed without their word.
- [ ] **Step 7: Keep the packages clean.** `cargo package --list --allow-dirty` at the root and `uv build --sdist` followed by a listing of the archive: no path under `app/` or `docs/app/screens/` in either. Delete the built archive.
- [ ] **Step 8: List the wording.** Put the whole of `WORDS` in the report for the owner, marked as draft, with the sentences about "focused" and "calm" first.
- [ ] **Step 9: Run every check in Global Constraints (including `mkdocs build --strict`), then commit.**

```bash
git add app docs/app README.md mkdocs.yml Cargo.toml
git commit -m "docs: screenshots of every screen from a replayed recording; app screens documented"
```
