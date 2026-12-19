# open-eno

open-eno is a Rust library with Python bindings. It reads an enophone EEG headset over the Bluetooth serial port that the headset provides, streams its data, and records it to disk. The Python package is imported as `open_eno`.

## What works in this version

- `connect(port)` opens the headset on a serial port. On macOS a paired headset appears as a `/dev/cu.*` port. On the one Mac this was tested on, the serial port returned data for one session per start of the Bluetooth service; see [macOS connection](macos-connection.md). There is no headset discovery in this version.
- `Headset.stream()` yields `Chunk` objects of 25 samples (the last chunk of a stream can be shorter): a NumPy array in microvolts with four columns, 250 samples a second.
- `Headset.record(directory)` writes a recording folder (see [Recordings](recordings.md)).
- `read_recording` and `replay` read a recording folder back.
- The only byte the library writes to the headset is `0xAA`, once, to start the stream. The library makes no network connection.
- Data are raw microvolts: no filtering, no re-referencing.

## Pages

- [Quickstart](quickstart.md): install, connect, stream, record, read.
- [API](api.md): the Python reference, generated from the type stubs.
- [Recordings](recordings.md): the files of a recording folder.
- [Analysis](analysis.md): what the Rust analysis module computes for each second, and what has not been verified.
- [Device](device.md): what is known about the headset, and how each fact is known.
- [Protocol](protocol.md): the byte stream.
- [Troubleshooting](troubleshooting.md): pairing mode, the "not ready" bytes, macOS observations.
- [macOS connection](macos-connection.md): a dated account of connecting from one Mac.

## License

MIT, see the `LICENSE` file in the repository.
