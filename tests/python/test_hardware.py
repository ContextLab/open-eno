"""Tests that need a headset, switched on normally and paired with this computer.

Deselected by default (``-m 'not hardware'``); run with
``uv run pytest -q -m hardware``. Without a headset they fail: connecting
raises, and nothing here skips.
"""

import time

import mne
import open_eno as eno
import pytest

pytestmark = pytest.mark.hardware


def test_connect_default_streams():
    with eno.connect() as headset:
        assert headset.port is None
        began = time.monotonic()
        samples = 0
        for chunk in headset.stream():
            samples += len(chunk.data)
            if time.monotonic() - began >= 5.0:
                break
    assert samples >= 1000


def test_record_60_s_reads_back_in_mne(tmp_path):
    folder = tmp_path / "rec"
    with eno.connect() as headset, headset.record(folder):
        time.sleep(60.0)
    data = eno.read_recording(folder)
    assert data.data.shape[0] >= 14900
    raw = mne.io.read_raw_bdf(folder / "recording.bdf", preload=True, verbose="error")
    assert len(raw.ch_names) == 4
    assert raw.n_times >= 14900


def test_ten_connects_one_process():
    for _ in range(10):
        with eno.connect() as headset:
            assert headset.port is None
            first = next(iter(headset.stream()))
            assert len(first.data) > 0
