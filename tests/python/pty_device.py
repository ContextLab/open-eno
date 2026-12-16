"""Plays captured headset bytes through a real OS pseudo-terminal.

The Python counterpart of ``tests/common/pty_device.rs``. The library opens
the slave side as a serial port; everything it does to the port (open,
termios, reads, writes, close) happens for real.

The device waits for one byte from the library and asserts that it is the
start byte ``0xAA``. Then it plays its bytes exactly as given, 20 bytes (one
packet) every 4 ms, which is the headset's 250 packets a second, and goes
silent with the port left open. Every byte the library writes is kept; a byte
other than ``0xAA``, or any second byte, is recorded as a failure that
``check`` raises.
"""

from __future__ import annotations

import os
import threading
import time
import tty
from pathlib import Path

FIXTURES = Path(__file__).resolve().parents[1] / "fixtures"
#: The one byte the library may write.
START_BYTE = 0xAA
#: What the headset's pairing-mode channel answers ("device not ready").
NOT_READY = bytes([0xFF, 0x01, 0x00, 0x02, 0x00, 0x0A, 0x10, 0x05, 0x01, 0x00])
#: Bytes played per step (one packet) and the time between steps (250 a second).
STEP_BYTES = 20
STEP = 0.004


def fixture(name: str) -> bytes:
    """The bytes of a file in ``tests/fixtures``."""
    return (FIXTURES / name).read_bytes()


class PtyDevice:
    """A pseudo-terminal that behaves like the headset's serial port."""

    def __init__(self, stream: bytes) -> None:
        self._stream = stream
        self._received = bytearray()
        self._violation: str | None = None
        self._lock = threading.Lock()
        self._stop = threading.Event()
        #: ``time.monotonic()`` when the last byte was played, once it was.
        self.finished_at: float | None = None
        self._master, self._slave = os.openpty()
        # Raw mode before anyone opens the slave: a fresh pty echoes input
        # and translates bytes, which would corrupt both directions.
        tty.setraw(self._slave)
        os.set_blocking(self._master, False)
        #: The device node the library should open.
        self.path = os.ttyname(self._slave)
        self._thread = threading.Thread(target=self._run, daemon=True)
        self._thread.start()

    @classmethod
    def playing(cls, stream: bytes) -> PtyDevice:
        """Plays all of ``stream`` after the start byte, then goes silent."""
        return cls(stream)

    @classmethod
    def not_ready(cls) -> PtyDevice:
        """Answers the start byte with the 10 "not ready" bytes, then is silent."""
        return cls(NOT_READY)

    @classmethod
    def silent(cls) -> PtyDevice:
        """Never sends a byte."""
        return cls(b"")

    def received(self) -> bytes:
        """Every byte the library has written so far."""
        self._drain()
        with self._lock:
            return bytes(self._received)

    def check(self) -> None:
        """Fails unless the library wrote exactly one byte, ``0xAA``."""
        received = self.received()
        assert self._violation is None, self._violation
        assert received == bytes([START_BYTE]), (
            f"the device must receive one 0xAA, got {received!r}"
        )

    def hang_up(self) -> None:
        """Stops playing and closes the device side."""
        self._stop.set()
        self._thread.join()
        self._drain()
        with self._lock:
            for name in ("_master", "_slave"):
                fd = getattr(self, name)
                if fd is not None:
                    os.close(fd)
                    setattr(self, name, None)

    def _drain(self) -> None:
        with self._lock:
            if self._master is None:
                return
            while True:
                try:
                    data = os.read(self._master, 256)
                except OSError:
                    # EAGAIN: nothing more queued. EIO: the slave side is not open.
                    break
                if not data:
                    break
                self._received.extend(data)
            if self._violation is None:
                if self._received and self._received[0] != START_BYTE:
                    self._violation = (
                        f"the first byte written was {self._received[0]:#04x}, not 0xaa"
                    )
                elif len(self._received) > 1:
                    self._violation = (
                        f"the library wrote {len(self._received)} bytes, not one"
                    )

    def _play(self, data: bytes) -> bool:
        off = 0
        while off < len(data):
            if self._stop.is_set():
                return False
            with self._lock:
                if self._master is None:
                    return False
                try:
                    off += os.write(self._master, data[off:])
                    continue
                except BlockingIOError:
                    pass
            self._drain()
            time.sleep(0.001)
        return True

    def _run(self) -> None:
        while not self._stop.is_set():
            self._drain()
            if self._received:
                break
            time.sleep(0.001)
        else:
            return
        if self._violation is None:
            start = time.monotonic()
            off = 0
            while off < len(self._stream):
                if self._stop.is_set():
                    return
                self._drain()
                steps = int((time.monotonic() - start) / STEP) + 1
                due = min(steps * STEP_BYTES, len(self._stream))
                if due > off:
                    if not self._play(self._stream[off:due]):
                        return
                    off = due
                time.sleep(0.001)
            self.finished_at = time.monotonic()
        while not self._stop.is_set():
            self._drain()
            time.sleep(0.001)
