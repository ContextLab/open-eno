"""Type stubs for the compiled module ``open_eno._core`` (src/python.rs)."""

import os
from collections.abc import Iterator
from pathlib import Path
from types import TracebackType
from typing import Any, Self

import numpy as np
import numpy.typing as npt

__version__: str
CHANNELS: list[str]
SAMPLE_RATE: float

class Error(Exception):
    """Base class of the errors raised by open_eno."""

class NoHeadset(Error):
    """No paired enophone was found."""

class SeveralHeadsets(Error):
    """More than one paired enophone was found; the message lists them."""

class NotReady(Error):
    """The headset answered as in pairing mode; switch it on normally and try again."""

class OpenError(Error):
    """The port could not be opened or set up."""

class NoData(Error):
    """The port opened, but no data arrived within 5 seconds."""

class Disconnected(Error):
    """The connection to the headset was lost."""

class Marker:
    """A marker saved with a recording."""

    @property
    def label(self) -> str:
        """The text given to `Recording.mark`."""
    @property
    def sample(self) -> int:
        """The sample number of the next sample the recording took when the marker was placed."""
    @property
    def unix_time(self) -> float:
        """Host time (seconds since the Unix epoch) when the marker was placed."""

class Chunk:
    """A run of consecutive samples."""

    @property
    def index(self) -> int:
        """Number of chunks made before this one on its stream."""
    @property
    def first_sample(self) -> int:
        """Sample number of row 0."""
    @property
    def samples(self) -> int:
        """Number of rows in `data`."""
    @property
    def time(self) -> float:
        """Host time (seconds since the Unix epoch) of row 0."""
    @property
    def lost(self) -> int:
        """Samples lost immediately before the first row or inside the chunk."""
    @property
    def data(self) -> npt.NDArray[np.float64]:
        """Microvolts, float64, C-contiguous, shape `(samples, 4)`."""

class Stream(Iterator[Chunk]):
    """Iterator returned by `Headset.stream()`."""

    def __iter__(self) -> Stream: ...
    def __next__(self) -> Chunk: ...

class Recording:
    """A recording in progress. Returned by `Headset.record()`."""

    @property
    def directory(self) -> Path:
        """The recording folder."""
    @property
    def closed(self) -> bool:
        """True once the recording takes no more data: after `close()`, after the headset was closed, or after the link dropped."""
    def mark(self, label: str) -> int:
        """Place a marker at the next sample of the recording; returns that sample number.

        Raises `Disconnected` if the link dropped (the recording ended then), and
        `Error` once the recording is closed. A marker that raises is not saved.
        """
    def close(self) -> None:
        """Stop recording and complete the files.

        Raises `OSError` if any write failed or `recording.bdf` was not written
        (the other files are complete then), and `Disconnected` if the recording
        had already been ended by a link drop (its files are complete and closed
        all the same). Closing again does nothing. Leaving a `with` block closes
        the recording the same way; if the block is already raising an exception,
        a link drop is not raised over it.
        """
    def __enter__(self) -> Self: ...
    def __exit__(
        self,
        exc_type: type[BaseException] | None,
        exc: BaseException | None,
        tb: TracebackType | None,
    ) -> bool: ...

class HeadsetInfo:
    """A paired headset found by `find_headsets`."""

    @property
    def name(self) -> str:
        """The name the headset is paired under."""
    @property
    def address(self) -> str:
        """Its Bluetooth address, six lowercase hex pairs separated by `-`."""
    @property
    def connected(self) -> bool:
        """Whether the computer currently has a Bluetooth connection to it."""

class Headset:
    """An open connection to a headset. Use `connect` to make one."""

    @property
    def channel_names(self) -> list[str]:
        """Names of the four channels, in the order of the columns of `Chunk.data`."""
    @property
    def sample_rate(self) -> float:
        """Samples per second."""
    @property
    def port(self) -> str | None:
        """The port given to `connect`; `None` for a direct connection."""
    @property
    def sample_index(self) -> int:
        """Index of the next sample: samples received plus samples lost."""
    def stream(self, maxsize: int = 100) -> Stream:
        """A new iterator over chunks as they arrive.

        The first stream of a connection begins with the chunks made before it
        was opened (up to 60 seconds of them, as many as `maxsize` holds), so it
        starts at sample 0. Later streams begin with the next chunk made.
        """
    def record(
        self,
        directory: str | os.PathLike[str],
        participant: str | None = None,
    ) -> Recording:
        """Start recording into `directory`."""
    def close(self) -> None:
        """Stop the reader thread, close open recordings and close the port."""
    def __enter__(self) -> Self: ...
    def __exit__(
        self,
        exc_type: type[BaseException] | None,
        exc: BaseException | None,
        tb: TracebackType | None,
    ) -> bool: ...

class Replay(Iterator[Chunk]):
    """A saved recording, iterated as chunks. Returned by `replay()`."""

    @property
    def markers(self) -> list[Marker]:
        """The markers of the recording."""
    @property
    def meta(self) -> dict[str, Any]:
        """The contents of `meta.json` as a dict."""
    def __iter__(self) -> Replay: ...
    def __next__(self) -> Chunk: ...

class RecordingData:
    """A recording read whole by `read_recording`."""

    @property
    def data(self) -> npt.NDArray[np.float64]:
        """Microvolts, float64, shape `(n, 4)`: one row per sample received."""
    @property
    def markers(self) -> list[Marker]:
        """The markers of the recording, as `Marker` objects."""
    @property
    def meta(self) -> dict[str, Any]:
        """The contents of `meta.json` as a dict."""
    @property
    def lost(self) -> list[tuple[int, int]]:
        """Lost samples as a list of `(sample, count)`."""

def connect(port: str | None = None, *, address: str | None = None) -> Headset:
    """Open the headset on the serial port `port`, or directly on macOS.

    Without `port`, macOS opens the paired headset (`address` picks one of
    several); other platforms raise `OpenError`. Both given raises
    `ValueError`; a malformed `address` raises `OpenError`. Raises `NoHeadset`
    if no paired headset is found, and `SeveralHeadsets` if several are paired
    and not exactly one is connected.
    """

def find_headsets() -> list[HeadsetInfo]:
    """The paired headsets (macOS only; an empty list elsewhere)."""

def replay(directory: str | os.PathLike[str], realtime: bool = False) -> Replay:
    """Open the recording in `directory` as chunks of 25 samples; the last chunk can be shorter."""

def read_recording(directory: str | os.PathLike[str]) -> RecordingData:
    """Read the whole recording in `directory`."""
