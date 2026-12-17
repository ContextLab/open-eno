# API

The Python package is `open_eno`. Version string: `open_eno.__version__`. Constants: `open_eno.CHANNELS` (`["A2", "A1", "C4", "C3"]`) and `open_eno.SAMPLE_RATE` (`250.0`).

## Functions

::: open_eno.connect
    options:
      heading_level: 3
      filters: ["!^_"]

::: open_eno.find_headsets
    options:
      heading_level: 3
      filters: ["!^_"]

::: open_eno.replay
    options:
      heading_level: 3
      filters: ["!^_"]

::: open_eno.read_recording
    options:
      heading_level: 3
      filters: ["!^_"]

## Classes

::: open_eno.Headset
    options:
      heading_level: 3
      filters: ["!^_"]

::: open_eno.HeadsetInfo
    options:
      heading_level: 3
      filters: ["!^_"]

::: open_eno.Stream
    options:
      heading_level: 3
      filters: ["!^_"]

::: open_eno.Recording
    options:
      heading_level: 3
      filters: ["!^_"]

`Recording.close()` raises `OSError` when `recording.bdf` is not written, which includes a recording with more lost samples than the export allows; the recording is closed and the other files are complete then, and `meta.json` gives the reason in `bdf_not_written`. See [Recordings](recordings.md#when-recordingbdf-is-not-written).

::: open_eno.Chunk
    options:
      heading_level: 3
      filters: ["!^_"]

::: open_eno.Marker
    options:
      heading_level: 3
      filters: ["!^_"]

::: open_eno.Replay
    options:
      heading_level: 3
      filters: ["!^_"]

::: open_eno.RecordingData
    options:
      heading_level: 3
      filters: ["!^_"]

## Errors

::: open_eno.Error
    options:
      heading_level: 3
      filters: ["!^_"]

`connect()` with no port on macOS raises `NoHeadset` if no paired enophone is found (or none has the given `address`), and `SeveralHeadsets` if several are paired and not exactly one of them is connected.

::: open_eno.NoHeadset
    options:
      heading_level: 3
      filters: ["!^_"]

::: open_eno.SeveralHeadsets
    options:
      heading_level: 3
      filters: ["!^_"]

::: open_eno.NotReady
    options:
      heading_level: 3
      filters: ["!^_"]

::: open_eno.OpenError
    options:
      heading_level: 3
      filters: ["!^_"]

::: open_eno.NoData
    options:
      heading_level: 3
      filters: ["!^_"]

::: open_eno.Disconnected
    options:
      heading_level: 3
      filters: ["!^_"]

