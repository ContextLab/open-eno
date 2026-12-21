# open-eno app

The Mac app for enophone sessions. This version has no headset connection: it runs sessions
from saved recordings ("Open a recording" on Start). Nothing in it has been run with a
headset.

- `src-tauri/`: the Rust side (a [Tauri](https://tauri.app) 2 app). It is its own crate with its
  own lock file and is not part of the `open-eno` library package.
- `ui/`: the page, as plain HTML, CSS and ES modules. There is no build step. Fonts, the 3D
  library and the head and brain models ship in `ui/`; nothing is loaded from the network.

How the screens are used is in [the guide](../docs/app/guide.md). Credits are in
[docs/app/credits.md](../docs/app/credits.md).

![The Start screen before a recording is opened: the button "Open a recording", the playback speeds, the three session kinds, four lengths, and switches for music, the brain view and saving.](../docs/app/screens/start.png)

![The fit check: a head with the headset on it, four contact marks, a card for each sensor reading Good, and the four filtered signals.](../docs/app/screens/fit.png)

![A Focus session a little over two minutes in: the clock, the label Focused, the task Email, and, on the tab "Brain view", a brain with five areas coloured and two links drawn inside it, the areas' shares and the six links. A second tab holds the focus index over time.](../docs/app/screens/session.png)

![The Summary: Focus score 69 and Calm score 60, and, on the tab "Overview", the time under each label as a bar and four numbers and the same by the other measure. Four more tabs: Over time, Tasks, Brain view, Recording.](../docs/app/screens/summary.png)

![The Network screen: a position slider at minute 2, second 10, and, on the tab "Brain view", the brain with areas and links at that second. Three more tabs: Links over the session, Mean by task, Session average.](../docs/app/screens/network.png)

![The work log: the week with "Earlier" and "Later", and, on the tab "By day", one bar for each day and a table by day. Three more tabs: By task, Sessions, Labels.](../docs/app/screens/log.png)

The pictures were taken by the tests (`cargo test --test screens`) from a replayed recording
that is synthesized, not recorded from a person.

## Building and running

Needs Rust and, once, the Tauri command-line tool:

```bash
cargo install tauri-cli --version 2.13.1 --locked
```

`scripts/install.sh` at the top of the repository does all of this in one go, from a copy of the
source it keeps in `~/.open-eno`, and puts the release bundle in `/Applications`; it can be
run again to bring the app up to date. The steps below are for working in this checkout.

Then, from `app/src-tauri/`, any of:

```bash
cargo tauri dev             # builds the debug program and opens the app's window
cargo tauri build --debug   # makes target/debug/bundle/macos/open-eno.app
cargo tauri build           # makes target/release/bundle/macos/open-eno.app
```

`cargo tauri dev` reads `ui/` from the disk as it runs; the two bundles hold their own copy.
A bundle is opened from the Finder or with `open target/release/bundle/macos/open-eno.app`.
All three were run on this branch on one Mac (Apple silicon); the debug bundle was 33.7 MiB
and the release bundle 13.8 MiB.

The app is not signed. A copy built on one Mac may be refused by macOS on another.

## A recording to open

"Open a recording" takes a recording folder as the `open-eno` library writes it (it holds
`raw.bin` and `meta.json`; see `docs/recordings.md`). From the repository root, this turns a
raw capture file into such a folder:

```bash
cargo run --example bin_to_recording -- <capture.bin> <folder>
```

## Tests

```bash
cargo test -- --test-threads=1   # everything; 21 minutes on the Mac it was built on; opens the app's window many times
cargo test --test screens -- --test-threads=1   # the screens, on replayed recordings
```

The screens' tests start the app on `ui/selftest-screens.html`, which runs sessions on
recordings the tests synthesize, presses the controls, and reads what each screen shows.
One of them (`nothing_scrolls_and_every_control_is_inside_the_window`) goes through every
screen, dialog, tab and page of a paged list at the smallest window (1024 by 700) and at
1440 by 900, and fails if anything scrolls, is cut off, or lies outside the window.
What they cannot check (the system's panels, the Finder, a headset) is listed in
`docs/app/hardware-checks.md`.

## Self-test

`cargo test --test webview -- --test-threads=1` starts the app (its debug build) with `OPEN_ENO_APP_SELFTEST` set to a folder. The app loads `ui/selftest.html`, which checks commands and events, the no-network policy, generated audio and 3D drawing inside the system web view, and writes `results.json` there. What it found is in `docs/app/webview-proof.md`.

A self-test run can also ask the web view for a picture of itself (`selftest_snapshot`, which uses WKWebView's `takeSnapshot`; with `viewport` the picture is of the page's own area only, which on the Mac this was written on is 32 points lower than the window), press real keys in the app's window (`selftest_key`) and resize the window (`selftest_resize`). A fourth, `selftest_assets`, reads every embedded file of the UI back and names any that is damaged. These commands exist only in a self-test run. The key event's `isARepeat` is given as a Rust `bool`, which objc2's `msg_send!` converts to the Objective-C `BOOL` of the processor it is built for (its `Bool` type: `bool` on arm64, a signed char on x86_64). The picture includes what WebGL drew: on the 3D page the canvas's place in it held 1794 distinct colours. It can also have the backend show or hide the window after a delay (`selftest_window`), which works while the page itself is held back.

## Sound

`ui/js/sound/` is the sound engine: an AudioWorklet that makes a pad, a pedal tone with an optional beat, a melody, a pulse and a background from sine waves and seeded noise, followed by a limiter that lets no sample pass 0.7079 of full scale. Nothing is recorded or loaded. `createSound()` (`sound.js`) plays it, `createSoundPanel()` (`panel.js`) is the panel of controls, and `presets.js` holds the six shipped presets and the functions for the user's own. What was measured, and where the build differs from its plan, is in `docs/app/sound.md`.

```bash
cargo test --test sound -- --test-threads=1   # about six minutes; opens the window three times
```

The same tests write 30 s of each shipped preset as WAV files to `target/tmp/sound-listen/`, for listening.

## Sessions

The Rust side holds a session engine (`src-tauri/src/`, the library `open_eno_app`). It has been tested on replayed recordings only: no session has been run with a headset.

- `source.rs` plays a recording folder as if it were the headset's link, through the `open-eno` library's own `Headset`.
- `engine.rs` runs one session: the analysis of each second with both measures, the baseline, task stretches, markers, and the session folder. `gaps.rs` decides what a lost link does to the analysis.
- `log.rs` builds the Log from the session folders, reads one session whole, and writes the CSV.
- `commands.rs` holds the commands the page calls: `load_settings`, `save_settings`, `choose_sessions_folder`, `use_default_sessions_folder`, `open_replay`, `start_session`, `switch_task`, `add_marker`, `end_session`, `list_sessions`, `read_session`, `export_csv`, `reveal`, `current_state` and `set_replay_speed`. The events the page receives are `link`, `contact`, `trace`, `metrics` and `session`.

Quitting the app or closing its window ends a running session and writes its files (`commands::quit_plugin`, registered in `main.rs`).

What a saved session holds, and what each command accepts, is in `docs/app/sessions.md`. The limits a session is kept within, and what is on the disk after a crash or a power loss, are there too.

`cargo test -- --test-threads=1` runs all of it. `cargo test --test session_app -- --test-threads=1` starts the app on `ui/selftest-session.html` and runs whole sessions on replayed recordings through the commands and events. From the repository root, `uv run pytest -m app` runs sessions with the example `replay_session` and reads the folders back with the Python package.
