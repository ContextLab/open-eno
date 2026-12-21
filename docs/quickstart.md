# Quickstart

## Install

Install from a checkout of the repository that contains this documentation. Run `uv sync` from its top directory. It builds the Rust extension, so it needs a Rust toolchain and Python 3.10 or newer.

```bash
uv sync
```

The package is not published to PyPI.

## Connect

`connect` takes the path of the serial port. On macOS a paired headset appears as a `/dev/cu.*` port. On the one Mac this was tested on, the serial port returned data for one session per start of the Bluetooth service; see [macOS connection](macos-connection.md). There is no headset discovery in this version.

The Python snippets below are run by `tests/python/test_docs_snippets.py`, which reads them from this file. In that test the port literal `"/dev/cu.XXXX"` is replaced by a pseudo-terminal that plays a captured recording. With the headset, `"/dev/cu.XXXX"` stands for its serial port.

## Stream

```python
import open_eno as eno

with eno.connect("/dev/cu.XXXX") as headset:
    print(headset.channel_names, headset.sample_rate)
    for chunk in headset.stream():
        print(chunk.index, chunk.samples, chunk.data.shape, chunk.lost)
        if chunk.index >= 4:
            break
```

`chunk.data` is a float64 array of shape `(samples, 4)` in microvolts. The columns are in the order of `headset.channel_names`: `A2`, `A1`, `C4`, `C3`. `chunk.lost` is the number of samples lost immediately before the first row or inside the chunk.

A stream that falls behind drops chunks for that stream only, and a dropped chunk shows as a gap in `chunk.index`. A recording still gets every byte.

The first stream opened on a connection begins with the chunks made before it was opened (up to 60 seconds of them, as many as its queue holds), so it starts at sample 0. A stream opened later begins with the next chunk.

No data for 5 seconds ends the streams with `Disconnected` and closes an open recording. After that, `recording.mark` raises `Disconnected`, `recording.closed` is `True`, and `recording.close()` (or leaving its `with` block) raises `Disconnected`; the recording's files are complete.

## Record

`record` writes a recording folder. `mark` places a marker at the next sample of the recording and returns that sample number. `record` raises `FileExistsError` for a folder that already holds any of the recording files, and changes nothing in it.

The first recording opened on a connection before 300,000 bytes (about 60 seconds) have arrived starts at the first byte of the connection, so its sample numbers are the stream's. Any other recording starts when it is opened.

```python
import open_eno as eno

directory = "my-session"
with eno.connect("/dev/cu.XXXX") as headset:
    with headset.record(directory, participant="P01") as recording:
        recording.mark("start")
        seen = 0
        for chunk in headset.stream():
            seen += chunk.samples
            if seen >= 500:
                break
print(directory)
```

## Read a recording

`read_recording` reads a recording folder whole. `lost` lists `(sample, count)` pairs for the lost samples.

```python
import open_eno as eno

recording = eno.read_recording("my-session")
print(recording.data.shape)
print(recording.lost)
print([(marker.label, marker.sample) for marker in recording.markers])
print(recording.meta["participant"], recording.meta["finished"])
```

## Replay a recording

`replay` reads a recording folder as chunks of 25 samples; the last chunk can be shorter. `realtime=True` delivers them at the recording's pace.

```python
import open_eno as eno

chunks = list(eno.replay("my-session"))
print(len(chunks), sum(chunk.samples for chunk in chunks))
print(chunks[0].samples, chunks[0].data.shape[1])
```

## Open the BDF file

`recording.bdf` opens in other tools. This snippet uses MNE-Python, which is a separate install (it is in the `dev` dependency group of this repository).

```python
import mne

raw = mne.io.read_raw_bdf("my-session/recording.bdf", verbose="error")
print(raw.info["sfreq"])
print(raw.ch_names)
```
