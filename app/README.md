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
