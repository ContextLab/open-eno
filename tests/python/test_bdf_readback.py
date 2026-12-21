"""A recording's BDF file read back with MNE-Python."""

import mne
import numpy as np
import open_eno as eno
import pytest
from pty_device import PtyDevice, fixture


def test_mne_reads_the_recording_bdf(tmp_path):
    directory = tmp_path / "session"
    dev = PtyDevice.playing(fixture("start_6s.bin"))
    # The stream runs to the link drop, which also ends the recording:
    # leaving its block raises `Disconnected`, with the files complete.
    with (
        eno.connect(dev.path) as hs,
        pytest.raises(eno.Disconnected),
        hs.record(directory) as rec,
    ):
        rec.mark("start")
        try:
            for _ in hs.stream(1000):
                pass
        except eno.Disconnected:
            pass
        assert rec.closed
    dev.hang_up()
    dev.check()

    data = eno.read_recording(directory).data
    raw = mne.io.read_raw_bdf(
        directory / "recording.bdf", preload=True, verbose="error"
    )
    names = [
        name.removeprefix("EEG ").strip() for name in raw.ch_names if name != "Status"
    ]
    assert names == ["A2", "A1", "C4", "C3"]
    assert raw.info["sfreq"] == 250.0
    volts = raw.get_data(picks=range(4))
    # The last 1-second record is padded to full length (annotated "padding").
    assert volts.shape[1] == 1500
    assert data.shape[0] == 1409
    np.testing.assert_allclose(
        volts[:, : data.shape[0]].T, data * 1e-6, rtol=0, atol=1e-12
    )
    assert "padding" in set(raw.annotations.description)


def test_mne_reads_overflowing_long_and_non_ascii_markers(tmp_path):
    """Many markers in one second, a long label and a non-ASCII one."""
    directory = tmp_path / "markers"
    labels = [f"cue {k:02} in one second" for k in range(15)]
    labels += ["x" * 200, "Augen geöffnet – Ω"]
    dev = PtyDevice.playing(fixture("start_6s.bin"))
    with eno.connect(dev.path) as hs, hs.record(directory) as rec:
        for label in labels:
            rec.mark(label)
        seen = 0
        for chunk in hs.stream():
            seen += chunk.samples
            if seen >= 500:
                break
    dev.hang_up()
    dev.check()

    saved = eno.read_recording(directory)
    assert [m.label for m in saved.markers] == labels
    raw = mne.io.read_raw_bdf(
        directory / "recording.bdf", preload=True, verbose="error"
    )
    found = sorted(d for d in raw.annotations.description if d != "padding")
    expected = sorted(labels[:15] + ["x" * 80, "Augen geöffnet – Ω"])
    assert found == expected
    for label, onset in zip(raw.annotations.description, raw.annotations.onset):
        if label.startswith("cue"):
            # Absolute onsets, whichever record the annotation landed in.
            assert onset < 1.0
