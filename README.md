# open-eno

open-eno is a Rust library with Python bindings. It reads an enophone EEG headset over the Bluetooth serial port that the headset provides, streams its data, and records it to disk. The Python package is imported as `open_eno`.

## What works in this version

- `open_eno.connect(port)` opens the headset on a serial port. On macOS a paired headset appears as a `/dev/cu.*` port. On the one Mac this was tested on, the serial port returned data for one session per start of the Bluetooth service; see [macOS connection](docs/macos-connection.md). There is no headset discovery in this version.
- `Headset.stream()` yields chunks of 25 samples (the last chunk of a stream can be shorter) as NumPy arrays in microvolts, four channels, 250 samples a second.
- `Headset.record(directory)` writes a recording folder: the bytes exactly as received, metadata, markers, a clock file and a BDF+ file.
- `read_recording` reads a recording folder whole; `replay` reads it as chunks.
- The only byte the library writes to the headset is `0xAA`, once, to start the stream.
- The Rust crate, with the cargo feature `analysis`, computes one line of numbers for each second of a stream (band powers, two indices, contact classes, links between sensors, and estimates for five areas of a standard head from fixed weights); see [Analysis](docs/analysis.md). These functions are not in the Python package.

## The Mac app

`app/` holds a Mac app that runs a session from a saved recording: it computes the numbers of each second, shows them on a 3D head while the session runs, plays generated sound that follows one of them, and saves the session as a folder. Its screens are Start, a fit check, the session, a summary, a replay of the links between sensors, and a work log with CSV export. This version does not connect to a headset, and no session has been run with one.

The head it shows is "Infinite, 3D Head Scan" by Lee Perry-Smith, licensed under CC BY 3.0, changed for this app ([credits](docs/app/credits.md)).

How to build and open it is in [app/README.md](app/README.md); how to use it is in the [guide](docs/app/guide.md). The pictures below were taken by the app's tests from a replayed recording that the tests synthesize (`app/src-tauri/tests/support/demo.rs`); it was not recorded from a person.

![The Start screen before a recording is opened: the button "Open a recording", the playback speeds, the three session kinds, four lengths, and switches for music, the brain view and saving.](docs/app/screens/start.png)

![The fit check: a head with the headset on it, four contact marks, a card for each sensor reading Good, and the four filtered signals.](docs/app/screens/fit.png)

![A Focus session a little over two minutes in: the clock, the label Focused, the task Email, and, on the tab "Brain view", a brain with five areas coloured and two links drawn inside it, the areas' shares and the six links. A second tab holds the focus index over time.](docs/app/screens/session.png)

![The Summary: Focus score 69 and Calm score 60, and, on the tab "Overview", the time under each label as a bar and four numbers and the same by the other measure. Four more tabs: Over time, Tasks, Brain view, Recording.](docs/app/screens/summary.png)

![The Network screen: a position slider at minute 2, second 10, and, on the tab "Brain view", the brain with areas and links at that second. Three more tabs: Links over the session, Mean by task, Session average.](docs/app/screens/network.png)

![The work log: the week with "Earlier" and "Later", and, on the tab "By day", one bar for each day and a table by day. Three more tabs: By task, Sessions, Labels.](docs/app/screens/log.png)

## Install

Everything is built from source: this project has not published a built app or a package.

The Mac app, in one line:

```bash
curl -fsSL https://raw.githubusercontent.com/ContextLab/open-eno/main/scripts/install.sh | bash
```

The script ([scripts/install.sh](scripts/install.sh)) fetches the source into `~/.open-eno`, builds the app and puts it in `/Applications/open-eno.app`. It needs Apple's command line tools (`xcode-select --install`); it installs the Rust toolchain with rustup if there is no `cargo`, and tauri-cli 2.13.1 if that version is not there. It asks for no administrator password: an account that may not write to `/Applications` is told so and can name another folder with `OPEN_ENO_APPS`. Running it again brings the source up to date and replaces the app. The folders and the branch can be changed with `OPEN_ENO_HOME`, `OPEN_ENO_APPS` and `OPEN_ENO_REF`. The app is not signed by a registered developer.

The Python library, in one line (it builds the Rust extension, so it needs a Rust toolchain and Python 3.10 or newer):

```bash
pip install "git+https://github.com/ContextLab/open-eno"
```

In a checkout, `uv sync` does the same and installs the tools the tests use.

```bash
uv sync
```

## Example

This records about two seconds and reads the recording back. `/dev/cu.XXXX` stands for the serial port of the headset. The tests of this repository run this example against a pseudo-terminal that plays a captured recording.

```python
import open_eno as eno

with eno.connect("/dev/cu.XXXX") as headset:
    with headset.record("my-session") as recording:
        recording.mark("start")
        seen = 0
        for chunk in headset.stream():
            seen += chunk.samples
            if seen >= 500:
                break

data = eno.read_recording("my-session")
print(data.data.shape)
print([marker.label for marker in data.markers])
```

## Documentation

- [Home](docs/index.md)
- [Quickstart](docs/quickstart.md)
- [API](docs/api.md)
- [Recordings](docs/recordings.md)
- [Analysis](docs/analysis.md)
- [Device](docs/device.md)
- [Protocol](docs/protocol.md)
- [Troubleshooting](docs/troubleshooting.md)
- [macOS connection](docs/macos-connection.md)
- [App guide](docs/app/guide.md)
- [Saved sessions](docs/app/sessions.md)
- [Sound](docs/app/sound.md)
- [Credits](docs/app/credits.md)

## License

MIT, see [LICENSE](LICENSE).
