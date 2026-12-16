"""Streaming and recording for the Enophone EEG headset.

``connect`` opens a headset on a Bluetooth serial port, or, on macOS with no
port, directly; ``find_headsets`` lists the paired ones; ``Headset.stream``
yields ``Chunk`` objects and ``Headset.record`` writes a recording folder
(``raw.bin``, ``meta.json``, ``markers.jsonl``, ``clock.jsonl``,
``recording.bdf``). ``replay`` and ``read_recording`` read a recording folder
back.

The only byte this package writes to a headset is the start byte ``0xAA``.
"""

from ._core import (
    CHANNELS,
    SAMPLE_RATE,
    Chunk,
    Disconnected,
    Error,
    Headset,
    HeadsetInfo,
    Marker,
    NoData,
    NoHeadset,
    NotReady,
    OpenError,
    Recording,
    RecordingData,
    Replay,
    SeveralHeadsets,
    Stream,
    __version__,
    connect,
    find_headsets,
    read_recording,
    replay,
)

__all__ = [
    "CHANNELS",
    "SAMPLE_RATE",
    "Chunk",
    "Disconnected",
    "Error",
    "Headset",
    "HeadsetInfo",
    "Marker",
    "NoData",
    "NoHeadset",
    "NotReady",
    "OpenError",
    "Recording",
    "RecordingData",
    "Replay",
    "SeveralHeadsets",
    "Stream",
    "__version__",
    "connect",
    "find_headsets",
    "read_recording",
    "replay",
]
