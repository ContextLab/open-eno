"""Fixtures for the Python API tests.

Every connection goes to a pseudo-terminal from ``pty_device.py``, which
plays real captured bytes at the headset's pace.
"""

import sys
from pathlib import Path

import pytest

if sys.platform == "win32":
    pytest.skip(
        "the Python tests use a pseudo-terminal, which exists on unix only",
        allow_module_level=True,
    )

sys.path.insert(0, str(Path(__file__).resolve().parent))

from pty_device import PtyDevice, fixture


@pytest.fixture
def start_6s() -> bytes:
    """The bytes of ``tests/fixtures/start_6s.bin``."""
    return fixture("start_6s.bin")


@pytest.fixture
def device(start_6s):
    """A device playing ``start_6s.bin``; checks the one-byte rule at the end."""
    dev = PtyDevice.playing(start_6s)
    yield dev
    dev.hang_up()
    dev.check()
