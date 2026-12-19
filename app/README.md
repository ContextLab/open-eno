# open-eno app

The Mac app for enophone sessions. It is at an early stage: it opens one window and shows a
page from `app/ui/`. It does not connect to a headset yet.

- `src-tauri/`: the Rust side (a [Tauri](https://tauri.app) 2 app). It is its own crate with its
  own lock file and is not part of the `open-eno` library package.
- `ui/`: the page, as plain HTML, CSS and ES modules. There is no build step. Fonts ship in
  `ui/fonts/`; nothing is loaded from the network.

## Building

Needs Rust and, once, the Tauri command-line tool:

```bash
cargo install tauri-cli --version 2.13.1 --locked
```

Then, from `app/src-tauri/`:

```bash
cargo test -- --test-threads=1   # includes the self-test, which opens the app's window
cargo tauri build --debug   # makes target/debug/bundle/macos/open-eno.app
```

The app is not signed. A copy built on one Mac may be refused by macOS on another.

## Self-test

`cargo test --test webview -- --test-threads=1` starts the app (its debug build) with `OPEN_ENO_APP_SELFTEST` set to a folder. The app loads `ui/selftest.html`, which checks commands and events, the no-network policy, generated audio and 3D drawing inside the system web view, and writes `results.json` there. What it found is in `docs/app/webview-proof.md`.

A self-test run can also ask the web view for a picture of itself (`selftest_snapshot`, which uses WKWebView's `takeSnapshot`), press real keys in the app's window (`selftest_key`) and resize the window (`selftest_resize`). A fourth, `selftest_assets`, reads every embedded file of the UI back and names any that is damaged. These commands exist only in a self-test run. The key event's `isARepeat` is given as a Rust `bool`, which objc2's `msg_send!` converts to the Objective-C `BOOL` of the processor it is built for (its `Bool` type: `bool` on arm64, a signed char on x86_64). The picture includes what WebGL drew: on the 3D page the canvas's place in it held 1794 distinct colours. It can also have the backend show or hide the window after a delay (`selftest_window`), which works while the page itself is held back.

## Sound

`ui/js/sound/` is the sound engine: an AudioWorklet that makes a pad, a pedal tone with an optional beat, a melody, a pulse and a background from sine waves and seeded noise, followed by a limiter that lets no sample pass 0.7079 of full scale. Nothing is recorded or loaded. `createSound()` (`sound.js`) plays it, `createSoundPanel()` (`panel.js`) is the panel of controls, and `presets.js` holds the six shipped presets and the functions for the user's own. What was measured, and where the build differs from its plan, is in `docs/app/sound.md`.

```bash
cargo test --test sound -- --test-threads=1   # about four minutes; opens the window three times
```

The same tests write 30 s of each shipped preset as WAV files to `target/tmp/sound-listen/`, for listening.

## Sessions

The Rust side holds a session engine (`src-tauri/src/`, the library `open_eno_app`). It has been tested on replayed recordings only: no session has been run with a headset, and no screen starts one yet.

- `source.rs` plays a recording folder as if it were the headset's link, through the `open-eno` library's own `Headset`.
- `engine.rs` runs one session: the analysis of each second with both measures, the baseline, task stretches, markers, and the session folder. `gaps.rs` decides what a lost link does to the analysis.
- `log.rs` builds the Log from the session folders, reads one session whole, and writes the CSV.
- `commands.rs` holds the commands the page calls: `load_settings`, `save_settings`, `choose_sessions_folder`, `use_default_sessions_folder`, `open_replay`, `start_session`, `switch_task`, `add_marker`, `end_session`, `list_sessions`, `read_session`, `export_csv` and `reveal`. The events the page receives are `link`, `contact`, `trace`, `metrics` and `session`.

Quitting the app or closing its window ends a running session and writes its files (`commands::quit_plugin`, registered in `main.rs`).

What a saved session holds, and what each command accepts, is in `docs/app/sessions.md`. The limits a session is kept within, and what is on the disk after a crash or a power loss, are there too.

`cargo test -- --test-threads=1` runs all of it. `cargo test --test session_app -- --test-threads=1` starts the app on `ui/selftest-session.html` and runs whole sessions on replayed recordings through the commands and events. From the repository root, `uv run pytest -m app` runs sessions with the example `replay_session` and reads the folders back with the Python package.
