"""The Python API against a pseudo-terminal that plays the captured bytes.

The scenario in ``session`` runs once: it connects, opens a recording, takes
every chunk to the end (the device goes silent after the fixture, so the link
drops after 5 seconds), and keeps what it saw for the tests below.
"""

import json
import os
import signal
import subprocess
import sys
import textwrap
import threading
import time
from dataclasses import dataclass
from pathlib import Path

import numpy as np
import open_eno as eno
import pytest
from pty_device import PtyDevice, fixture

# Microvolts per raw count: counts x 5 / 2^23 / 100 x 10^6.
MICROVOLTS = 5.0 / 8388608.0 / 100.0 * 1e6
FIXTURE_ROWS = 1409
PACKET = 20
START_UP_TAGS = (0x50, 0x51, 0x52, 0x53)
ORDINARY_TAGS = (0x10, 0x11, 0x12, 0x13)


def packets(data: bytes):
    """Whole packets of ``data`` from the first ``bS``, as (tags, counts)."""
    out = []
    at = data.index(b"bS")
    while at + PACKET <= len(data) and data[at : at + 2] == b"bS":
        packet = data[at : at + PACKET]
        tags = tuple(packet[4 * i + 7] for i in range(4))
        counts = [
            int.from_bytes(packet[4 * i + 4 : 4 * i + 7], "big", signed=True)
            for i in range(4)
        ]
        out.append((tags, counts))
        at += PACKET
    return out


def first_ordinary_counts(data: bytes) -> list[int]:
    """Counts of the first ordinary packet after the run of start-up packets."""
    found = packets(data)
    last_start_up = max(
        (i for i, (tags, _) in enumerate(found) if tags == START_UP_TAGS), default=-1
    )
    for tags, counts in found[last_start_up + 1 :]:
        if tags == ORDINARY_TAGS:
            return counts
    raise AssertionError("no ordinary packet in the fixture")


@dataclass
class Session:
    directory: Path
    chunks: list
    error: BaseException | None
    after_end: BaseException | None
    existing_error: BaseException | None
    closed_after_drop: bool | None
    mark_after_drop: BaseException | None
    close_error: BaseException | None
    port: str
    port_after_close: str
    sample_index_end: int


@pytest.fixture(scope="module")
def session(tmp_path_factory):
    directory = tmp_path_factory.mktemp("rec") / "session"
    dev = PtyDevice.playing(fixture("start_6s.bin"))
    hs = eno.connect(dev.path)
    stream = hs.stream(1000)
    chunks = []
    existing = None
    closed_after_drop = None
    mark_after_drop = None
    close_error = None
    try:
        with hs.record(directory, participant="P01") as rec:
            rec.mark("first")
            rec.mark("second")
            try:
                hs.record(directory)
            except BaseException as e:  # noqa: BLE001 - kept for the test
                existing = e
            error = None
            try:
                chunks.extend(stream)
            except eno.Error as e:
                error = e
            closed_after_drop = rec.closed
            try:
                rec.mark("after the drop")
            except BaseException as e:  # noqa: BLE001 - kept for the test
                mark_after_drop = e
    # Leaving the block after the link dropped raises `Disconnected`.
    except BaseException as e:  # noqa: BLE001 - kept for the test
        close_error = e
    after_end = None
    try:
        next(stream)
    except BaseException as e:  # noqa: BLE001
        after_end = e
    result = Session(
        directory,
        chunks,
        error,
        after_end,
        existing,
        closed_after_drop,
        mark_after_drop,
        close_error,
        hs.port,
        "",
        hs.sample_index,
    )
    hs.close()
    result.port_after_close = hs.port
    dev.hang_up()
    dev.check()
    return result


def rows(chunks) -> np.ndarray:
    return np.concatenate([c.data for c in chunks])


def test_constants():
    assert eno.CHANNELS == ["A2", "A1", "C4", "C3"]
    assert eno.SAMPLE_RATE == 250.0
    assert isinstance(eno.__version__, str)


def test_errors_are_subclasses_of_error():
    for name in [
        "NoHeadset",
        "SeveralHeadsets",
        "NotReady",
        "OpenError",
        "NoData",
        "Disconnected",
    ]:
        assert issubclass(getattr(eno, name), eno.Error), name
    assert issubclass(eno.Error, Exception)


def test_the_stream_has_1409_float64_rows(session):
    data = rows(session.chunks)
    assert data.shape == (FIXTURE_ROWS, 4)
    assert data.dtype == np.float64
    for chunk in session.chunks:
        assert chunk.data.dtype == np.float64
        assert chunk.data.flags["C_CONTIGUOUS"]
        assert chunk.data.shape == (chunk.samples, 4)
    assert sum(c.samples for c in session.chunks) == FIXTURE_ROWS


def test_the_first_row_is_the_first_ordinary_packet(session):
    expected = [c * MICROVOLTS for c in first_ordinary_counts(fixture("start_6s.bin"))]
    assert rows(session.chunks)[0].tolist() == expected


def test_chunk_fields(session):
    first = session.chunks[0]
    assert (first.index, first.first_sample, first.samples) == (0, 0, 25)
    assert first.time > 1e9
    assert all(c.lost == 0 for c in session.chunks)
    assert [c.index for c in session.chunks] == list(range(len(session.chunks)))
    # A fresh array the caller owns: it can be written without touching the rest.
    assert first.data.flags["WRITEABLE"]
    before = session.chunks[1].data.copy()
    original = first.data[0, 0]
    first.data[0, 0] = 12345.0
    try:
        np.testing.assert_array_equal(session.chunks[1].data, before)
    finally:
        first.data[0, 0] = original  # the session is shared with other tests


def test_the_stream_ends_with_disconnected_then_stops(session):
    assert isinstance(session.error, eno.Disconnected)
    assert isinstance(session.after_end, StopIteration)


def test_a_marker_after_the_link_drop_raises_disconnected(session):
    assert session.closed_after_drop is True
    assert isinstance(session.mark_after_drop, eno.Disconnected)
    # It was not saved.
    labels = [m.label for m in eno.read_recording(session.directory).markers]
    assert labels == ["first", "second"]


def test_leaving_a_recording_ended_by_a_link_drop_raises_disconnected(session):
    assert isinstance(session.close_error, eno.Disconnected)
    # The files are complete and closed all the same.
    rec = eno.read_recording(session.directory)
    assert rec.meta["finished"] is True
    assert rec.data.shape == (FIXTURE_ROWS, 4)
    assert (session.directory / "recording.bdf").is_file()


def test_a_record_only_script_learns_that_the_link_dropped(start_6s, tmp_path):
    # Two seconds of data, then silence: the link drops 5 seconds later.
    dev = PtyDevice.playing(start_6s[: PACKET * 500])
    with eno.connect(dev.path) as hs:
        rec = hs.record(tmp_path / "r")
        assert rec.closed is False
        rec.mark("start")
        deadline = time.monotonic() + 15
        while not rec.closed and time.monotonic() < deadline:
            time.sleep(0.1)
        assert rec.closed is True
        with pytest.raises(eno.Disconnected):
            rec.mark("late")
        with pytest.raises(eno.Disconnected):
            rec.close()
        rec.close()  # closing again does nothing
        assert rec.closed is True
        # The same with a `with` block whose body ends normally.
        with pytest.raises(eno.Disconnected), hs.record(tmp_path / "s"):
            pass
    recording = eno.read_recording(tmp_path / "r")
    assert recording.meta["finished"] is True
    assert [m.label for m in recording.markers] == ["start"]
    assert recording.data.shape[0] > 0
    dev.hang_up()
    dev.check()


def test_an_error_in_the_with_body_is_not_replaced_by_disconnected(start_6s, tmp_path):
    dev = PtyDevice.playing(start_6s[: PACKET * 250])
    with (
        eno.connect(dev.path) as hs,
        pytest.raises(KeyError),
        hs.record(tmp_path / "r") as rec,
    ):
        deadline = time.monotonic() + 15
        while not rec.closed and time.monotonic() < deadline:
            time.sleep(0.1)
        assert rec.closed is True
        raise KeyError("the body's own error")
    dev.hang_up()
    dev.check()


def test_a_stream_opened_after_a_pause_starts_at_sample_zero(device):
    with eno.connect(device.path) as hs:
        time.sleep(0.5)
        assert hs.sample_index >= 100
        first = next(hs.stream())
        assert (first.index, first.first_sample, first.samples) == (0, 0, 25)
        time.sleep(0.5)
        # Only the first stream gets the chunks made before it: a later one
        # starts at the present (one chunk may be completed but not yet
        # handed out when it opens).
        made = hs.sample_index
        later = next(hs.stream())
        assert later.first_sample == 25 * later.index
        assert later.first_sample + 50 >= made >= 200


def test_other_threads_are_not_held_while_the_headset_closes(start_6s):
    # One second of data, then silence: each read then waits its full 200 ms,
    # so closing waits for the read in progress. Meanwhile `repr` from this
    # thread must not wait for the close.
    dev = PtyDevice.playing(start_6s[: PACKET * 250])
    hs = eno.connect(dev.path)
    time.sleep(1.5)
    closer = threading.Thread(target=hs.close)
    waits = []
    closer.start()
    while closer.is_alive():
        began = time.monotonic()
        repr(hs)
        waits.append(time.monotonic() - began)
    closer.join()
    assert max(waits, default=0.0) < 0.05, max(waits)
    assert repr(hs).endswith("closed)")
    dev.hang_up()
    dev.check()


def test_open_eno_exports_only_its_public_names():
    assert not hasattr(eno, "annotations")
    public = {name for name in dir(eno) if not name.startswith("_")}
    assert public == set(eno.__all__) - {"__version__"}


def test_headset_properties(session):
    assert session.port.startswith("/dev/")
    assert session.port_after_close == session.port
    assert session.sample_index_end == FIXTURE_ROWS


def test_an_existing_recording_raises_file_exists_error(session):
    assert isinstance(session.existing_error, FileExistsError)


def test_the_recording_holds_the_stream_and_both_markers(session):
    rec = eno.read_recording(session.directory)
    assert rec.data.dtype == np.float64
    assert rec.data.shape == (FIXTURE_ROWS, 4)
    np.testing.assert_array_equal(rec.data, rows(session.chunks))
    assert [m.label for m in rec.markers] == ["first", "second"]
    assert all(isinstance(m, eno.Marker) for m in rec.markers)
    assert rec.markers[0].sample <= rec.markers[1].sample
    assert rec.markers[0].unix_time > 1e9
    assert rec.meta["participant"] == "P01"
    assert rec.meta["sample_rate"] == 250.0
    assert rec.lost == []


def test_replay_equals_read_recording(session):
    rec = eno.read_recording(session.directory)
    replayed = eno.replay(session.directory)
    assert [m.label for m in replayed.markers] == ["first", "second"]
    assert replayed.meta == rec.meta
    chunks = list(replayed)
    np.testing.assert_array_equal(rows(chunks), rec.data)
    assert [c.first_sample for c in chunks][:2] == [0, 25]


def test_replay_in_real_time_takes_real_time(session):
    began = time.monotonic()
    chunks = []
    for chunk in eno.replay(session.directory, realtime=True):
        chunks.append(chunk)
        if len(chunks) == 25:  # 25 x 25 samples = 2.5 s of recording
            break
    assert time.monotonic() - began >= 2.0


def test_reading_a_missing_recording_raises_oserror(tmp_path):
    with pytest.raises(OSError):
        eno.read_recording(tmp_path / "nothing-here")
    with pytest.raises(OSError):
        eno.replay(tmp_path / "nothing-here")


def test_not_ready():
    dev = PtyDevice.not_ready()
    began = time.monotonic()
    with pytest.raises(eno.NotReady):
        eno.connect(dev.path)
    assert time.monotonic() - began < 5
    dev.hang_up()
    dev.check()


def test_silent_device_raises_no_data():
    dev = PtyDevice.silent()
    with pytest.raises(eno.NoData):
        eno.connect(dev.path)
    dev.hang_up()
    dev.check()


def test_a_port_that_is_not_there_raises_open_error(tmp_path):
    with pytest.raises(eno.OpenError):
        eno.connect(str(tmp_path / "no-such-port"))


def test_closed_headset_stream_and_recording_raise_error(device, tmp_path):
    hs = eno.connect(device.path)
    stream = hs.stream()
    rec = hs.record(tmp_path / "r")
    assert next(stream).samples == 25
    hs.close()
    hs.close()  # harmless
    with pytest.raises(eno.Error, match="closed"):
        hs.stream()
    with pytest.raises(eno.Error, match="closed"):
        hs.record(tmp_path / "again")
    with pytest.raises(eno.Error, match="closed"):
        hs.sample_index  # noqa: B018
    # The stream drains what was queued and ends.
    for _ in stream:
        pass
    with pytest.raises(StopIteration):
        next(stream)
    # Closed with the headset, not by a link drop: `Error`, not `Disconnected`.
    assert rec.closed is True
    with pytest.raises(eno.Error, match="closed") as refused:
        rec.mark("after the headset closed")
    assert not isinstance(refused.value, eno.Disconnected)
    rec.close()
    rec.close()  # harmless
    with pytest.raises(eno.Error, match="closed"):
        rec.mark("late")
    assert (tmp_path / "r" / "raw.bin").exists()


def test_context_managers_close(device, tmp_path):
    with eno.connect(device.path) as hs:
        with hs.record(tmp_path / "r") as rec:
            assert rec.closed is False
            rec.mark("x")
        assert rec.closed is True
        with pytest.raises(eno.Error, match="closed"):
            rec.mark("y")
    with pytest.raises(eno.Error, match="closed"):
        hs.stream()
    assert eno.read_recording(tmp_path / "r").meta["finished"] is True


def test_exiting_python_with_an_open_headset_and_recording(start_6s, tmp_path):
    """A script that never closes anything still exits promptly and leaves a whole recording."""
    dev = PtyDevice.playing(start_6s)
    script = textwrap.dedent(
        f"""
        import open_eno as eno
        hs = eno.connect({dev.path!r})
        stream = hs.stream()
        rec = hs.record({str(tmp_path / "left-open")!r})
        next(stream)
        """
    )
    done = subprocess.run(
        [sys.executable, "-c", script],
        check=False,
        capture_output=True,
        text=True,
        timeout=20,
    )
    dev.hang_up()
    assert done.returncode == 0, done.stderr
    assert eno.read_recording(tmp_path / "left-open").meta["finished"] is True
    dev.check()


def test_dropping_a_headset_without_close_releases_the_port(start_6s):
    dev = PtyDevice.playing(start_6s)
    hs = eno.connect(dev.path)
    stream = hs.stream()
    next(stream)
    del hs, stream
    # The port is free again: a new connection can be made to the same device.
    dev2 = PtyDevice.playing(start_6s)
    with eno.connect(dev2.path) as other:
        assert other.port == dev2.path
    dev2.hang_up()
    dev2.check()
    dev.hang_up()


def test_ctrl_c_interrupts_a_blocked_next(start_6s):
    """A real SIGINT reaches a ``next()`` that is blocked waiting for a chunk."""
    # The device plays one second of the fixture and then goes silent.
    dev = PtyDevice.playing(start_6s[: PACKET * 250])
    script = textwrap.dedent(
        f"""
        import sys
        import open_eno as eno
        hs = eno.connect({dev.path!r})
        stream = hs.stream()
        try:
            for chunk in stream:
                print("chunk", flush=True)
        except KeyboardInterrupt:
            print("interrupted", flush=True)
            sys.exit(0)
        print("ended without interrupt", flush=True)
        sys.exit(3)
        """
    )
    proc = subprocess.Popen(
        [sys.executable, "-u", "-c", script],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    try:
        assert proc.stdout.readline().strip() == "chunk"
        time.sleep(
            1.5
        )  # the device played its second and went silent: blocked in next()
        began = time.monotonic()
        os.kill(proc.pid, signal.SIGINT)
        out, err = proc.communicate(timeout=10)
        took = time.monotonic() - began
    finally:
        if proc.poll() is None:
            proc.kill()
        dev.hang_up()
    assert "interrupted" in out, (out, err)
    assert proc.returncode == 0, (out, err)
    assert took < 2.0, took
    dev.check()


def test_every_public_name_has_a_docstring():
    for name in eno.__all__:
        if name in ("__version__", "CHANNELS", "SAMPLE_RATE"):
            continue
        assert getattr(eno, name).__doc__, name


def test_connect_port_and_address_is_value_error():
    with pytest.raises(ValueError):
        eno.connect("/dev/null", address="00-11-22-33-44-55")


def test_connect_bad_address_is_open_error():
    with pytest.raises(eno.OpenError):
        eno.connect(address="nonsense")


@pytest.mark.skipif(
    sys.platform != "linux", reason="only Linux has no native transport"
)
def test_connect_without_port_is_open_error():
    with pytest.raises(eno.OpenError, match="serial port"):
        eno.connect()


def test_connect_unpaired_address():
    # Well formed but not paired: reads the paired list only, contacts no device.
    if sys.platform == "darwin":
        with pytest.raises(eno.NoHeadset):
            eno.connect(address="00-11-22-33-44-55")
    else:
        with pytest.raises(eno.OpenError, match="serial port"):
            eno.connect(address="00-11-22-33-44-55")


def test_find_headsets_returns_list():
    found = eno.find_headsets()
    assert isinstance(found, list)
    for info in found:
        assert isinstance(info, eno.HeadsetInfo)
        assert isinstance(info.name, str)
        assert isinstance(info.address, str)
        assert isinstance(info.connected, bool)


def test_a_repeated_counter_in_a_short_recording_closes_it_and_meta_says_why(
    start_6s, tmp_path
):
    # The fixture (under 6 seconds), then its last packet twice more: once
    # with the next counter and once with that counter again. A counter that
    # does not move reads as 65,535 samples lost, too many for an export of a
    # recording this short.
    at = start_6s.index(b"bS")
    whole = (len(start_6s) - at) // PACKET
    last = start_6s[at + PACKET * (whole - 1) : at + PACKET * whole]
    assert tuple(last[4 * i + 7] for i in range(4)) == ORDINARY_TAGS
    following = ((int.from_bytes(last[2:4], "big") + 1) % 65536).to_bytes(2, "big")
    repeated = (last[:2] + following + last[4:]) * 2
    dev = PtyDevice.playing(start_6s[: at + PACKET * whole] + repeated)
    directory = tmp_path / "r"
    with eno.connect(dev.path) as hs:
        rec = hs.record(directory)
        deadline = time.monotonic() + 15
        while dev.finished_at is None and time.monotonic() < deadline:
            time.sleep(0.05)
        assert dev.finished_at is not None
        time.sleep(0.5)
        with pytest.raises(OSError, match="recording.bdf was not written") as raised:
            rec.close()
        assert rec.closed
        rec.close()  # closing again does nothing
    # The folder is closed, and says what the caller was told.
    meta = json.loads((directory / "meta.json").read_text())
    assert meta["finished"] is True
    assert meta["lost"] == 65535
    assert meta["samples"] == FIXTURE_ROWS + 2 + 65535
    assert meta["bdf_not_written"] in str(raised.value)
    assert "65535 samples were lost" in meta["bdf_not_written"]
    assert sorted(f.name for f in directory.iterdir()) == [
        "clock.jsonl",
        "markers.jsonl",
        "meta.json",
        "raw.bin",
    ]
    recording = eno.read_recording(directory)
    assert recording.meta == meta
    assert recording.data.shape == (FIXTURE_ROWS + 2, 4)
    dev.hang_up()
    dev.check()


def test_a_recording_with_too_many_lost_samples_gets_no_bdf(start_6s, tmp_path):
    # The fixture, then 40 of its ordinary packets with counters that go up by
    # 30000 each time: more than a million samples "lost" in 0.16 seconds.
    at = start_6s.index(b"bS")
    whole = (len(start_6s) - at) // PACKET
    template = next(
        start_6s[at + PACKET * n : at + PACKET * (n + 1)]
        for n in reversed(range(whole))
        if tuple(start_6s[at + PACKET * n + 4 * i + 7] for i in range(4))
        == ORDINARY_TAGS
    )
    jumps = b"".join(
        template[:2] + ((30000 * (k + 1)) % 65536).to_bytes(2, "big") + template[4:]
        for k in range(40)
    )
    dev = PtyDevice.playing(start_6s[: at + PACKET * whole] + jumps)
    directory = tmp_path / "r"
    with eno.connect(dev.path) as hs:
        rec = hs.record(directory)
        deadline = time.monotonic() + 15
        while dev.finished_at is None and time.monotonic() < deadline:
            time.sleep(0.05)
        assert dev.finished_at is not None
        time.sleep(0.5)
        with pytest.raises(OSError, match="lost") as raised:
            rec.close()
        assert "recording.bdf was not written" in str(raised.value)
        rec.close()  # closing again does nothing
    recording = eno.read_recording(directory)
    assert recording.meta["finished"] is True
    assert recording.meta["lost"] > 1_000_000
    assert recording.data.shape == (FIXTURE_ROWS + 40, 4)
    assert not (directory / "recording.bdf").exists()
    assert not (directory / "recording.bdf.tmp").exists()
    assert all(f.stat().st_size < 1_000_000 for f in directory.iterdir())
    assert (directory / "raw.bin").read_bytes()[-len(jumps) :] == jumps
    dev.hang_up()
    dev.check()
