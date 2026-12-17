# open-eno app

The Mac app for enophone sessions. It is at an early stage: it opens one window and shows a
page from `app/ui/`. It does not connect to a headset yet.

- `src-tauri/`: the Rust side (a [Tauri](https://tauri.app) 2 app). It is its own crate with its
  own lock file and is not part of the `open-eno` library package.
- `ui/`: the page, as plain HTML, CSS and ES modules. There is no build step. Fonts ship in
  `ui/fonts/`; nothing is loaded from the network.

## Building

Needs Rust and, once, the Tauri command-line tool:

```sh
cargo install tauri-cli --version 2.13.1 --locked
```

Then, from `app/src-tauri/`:

```sh
cargo test -- --test-threads=1   # includes the self-test, which opens the app's window
cargo tauri build --debug   # makes target/debug/bundle/macos/open-eno.app
```

The app is not signed. A copy built on one Mac may be refused by macOS on another.

## Self-test

`cargo test --test webview -- --test-threads=1` starts the app (its debug build) with `OPEN_ENO_APP_SELFTEST` set to a folder. The app loads `ui/selftest.html`, which checks commands and events, the no-network policy, generated audio and 3D drawing inside the system web view, and writes `results.json` there. What it found is in `docs/app/webview-proof.md`.
