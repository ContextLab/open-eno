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

`app/` holds the start of a Mac app for sessions with the headset. At this stage it opens a window and runs a self-test of the system web view ([results](docs/app/webview-proof.md)); it does not connect to a headset. Its Rust side can run a session on a replayed recording and save it as a folder ([saved sessions](docs/app/sessions.md)); no screen offers this yet, and no session has been run with a headset. See [app/README.md](app/README.md).

## Install

From a checkout only. `uv sync` builds the Rust extension, so it needs a Rust toolchain and Python 3.10 or newer.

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

## License

MIT, see [LICENSE](LICENSE).
