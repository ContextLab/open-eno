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
cargo test                  # checks that need no window
cargo tauri build --debug   # makes target/debug/bundle/macos/open-eno.app
```

The app is not signed. A copy built on one Mac may be refused by macOS on another.
