"""A session folder the Mac app saves, read back with the Python package.

The sessions are made by the app's own engine on a recording played as the
link (the example ``replay_session`` of the app crate). Nothing here touches a
headset. The tests build the app crate, which needs macOS: run them with
``-m app``.
"""

import csv
import json
import random
import shutil
import subprocess
from pathlib import Path

import open_eno
import pytest

pytestmark = pytest.mark.app

ROOT = Path(__file__).resolve().parents[2]
APP = ROOT / "app" / "src-tauri"
WORN = ROOT / "tests" / "fixtures" / "worn_cues_40s.bin"
LINE_KEYS = {
    "second",
    "usable_fraction",
    "contact",
    "band_power",
    "areas",
    "app",
    "app_clean",
    "app_state",
    "focus",
    "calm",
    "muscle",
    "in_baseline",
    "baseline",
    "focus_z",
    "calm_z",
    "state",
    "links",
}


@pytest.fixture(scope="module")
def worn(tmp_path_factory) -> Path:
    """A recording folder made from ``worn_cues_40s.bin``."""
    folder = tmp_path_factory.mktemp("recordings") / "worn"
    subprocess.run(
        [
            "cargo",
            "run",
            "--quiet",
            "--example",
            "bin_to_recording",
            "--",
            str(WORN),
            str(folder),
        ],
        cwd=ROOT,
        check=True,
    )
    return folder


def app_example(name: str, *args: object) -> str:
    """Run an example of the app crate; returns the last line it printed."""
    done = subprocess.run(
        [
            "cargo",
            "run",
            "--quiet",
            "--manifest-path",
            str(APP / "Cargo.toml"),
            "--example",
            name,
            "--",
            *[str(a) for a in args],
        ],
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
    )
    return done.stdout.strip().splitlines()[-1]


def replay_session(
    sessions: Path, kind: str, speed: int, gap_s: int, *parts: Path
) -> Path:
    """Run one saved session on ``parts``; returns its folder."""
    folder = Path(app_example("replay_session", sessions, kind, speed, gap_s, *parts))
    assert folder.parent == sessions
    return folder


def session_sample(part: dict, sample: int) -> int:
    """Where a part's sample lies on the session timeline (as in the docs)."""
    for jump in reversed(part.get("jumps", [])):
        if jump["sample"] <= sample:
            return jump["session_sample"] + sample - jump["sample"]
    return part["first_session_sample"] + sample


def read_parts(folder: Path, session: dict) -> list:
    """The recording of each part, ``None`` for a part without one (as in the docs)."""
    return [
        open_eno.read_recording(folder / part["dir"])
        if part.get("recorded", True)
        else None
        for part in session["parts"]
    ]


def read_lines(folder: Path) -> list[dict]:
    return [
        json.loads(line) for line in (folder / "metrics.jsonl").read_text().splitlines()
    ]


def test_a_session_folder_is_a_recording_the_package_reads(worn, tmp_path):
    folder = replay_session(tmp_path / "sessions", "focus", 50, 0, worn)
    assert sorted(p.name for p in folder.iterdir()) == [
        "metrics.jsonl",
        "part-01",
        "session.json",
    ]

    recording = open_eno.read_recording(folder / "part-01")
    assert recording.data.shape == (9996, 4)
    assert [m.label for m in recording.markers] == ["session start", "task: (none)"]
    assert [m.sample for m in recording.markers] == [0, 0]

    lines = read_lines(folder)
    assert len(lines) == 39
    for n, line in enumerate(lines, start=1):
        assert set(line) == LINE_KEYS
        assert line["second"] == n
        assert line["focus"] is None
        assert line["areas"] is None
        assert line["baseline"] is None
        assert line["links"] is None
        assert line["app_clean"] is False
        assert (line["app"] is not None) == (n >= 10), n

    session = json.loads((folder / "session.json").read_text())
    assert session["format"] == "open-eno-session"
    assert session["finished"] is True
    assert session["kind"] == "focus"
    assert session["measure"] == "app"
    assert session["scores"] == {
        "calm": 73,
        "focus": 57,
        "counted_s": 30,
        "not_clean_s": 30,
    }
    # No path of this machine is in the session's own files.
    assert str(tmp_path) not in (folder / "session.json").read_text()
    assert str(tmp_path) not in (folder / "metrics.jsonl").read_text()


def test_each_part_reads_on_its_own(worn, tmp_path):
    folder = replay_session(tmp_path / "sessions", "focus", 50, 10, worn, worn)
    for part in ("part-01", "part-02"):
        assert open_eno.read_recording(folder / part).data.shape == (9996, 4)
    session = json.loads((folder / "session.json").read_text())
    parts = session["parts"]
    assert [p["dir"] for p in parts] == ["part-01", "part-02"]
    assert [p["first_session_sample"] for p in parts] == [0, 12496]
    assert [p["new_baseline"] for p in parts] == [True, False]
    # 22492 positions: 89 whole seconds.
    assert len(read_lines(folder)) == 89
    second = open_eno.read_recording(folder / "part-02")
    assert [(m.label, m.sample) for m in second.markers] == [("task: (none)", 0)]


def test_the_csv_reads_back_with_the_csv_module(worn, tmp_path):
    sessions = tmp_path / "sessions"
    first = replay_session(sessions, "record_only", 50, 0, worn)
    # Labels as a session folder from someone else might carry them, and what the file
    # must give back for each.
    labels = {
        "x;=1+1": "x;'=1+1",
        "x\t=1+1": "x =1+1",
        "\n=1+1": " '=1+1",
        "\uff1d1+1": "'\uff1d1+1",
        "deep-work": "deep-work",
        '=HYPERLINK("http://example.invalid","x")': '\'=HYPERLINK("http://example.invalid","x")',
        "-3.2": "'-3.2",
        "@a, +b": "'@a, '+b",
        'x;"=1+1;': "x;\"'=1+1;",
        '"=1+1': "\"'=1+1",
        'x,""@a': 'x,""\'@a',
    }
    started = json.loads((first / "session.json").read_text())["started_unix"]
    for n, label in enumerate(labels):
        copy = sessions / f"copy-{n:02}"
        shutil.copytree(first, copy)
        session = json.loads((copy / "session.json").read_text())
        session["tasks"][0]["label"] = label
        session["started_unix"] = started + 1 + n
        (copy / "session.json").write_text(json.dumps(session))

    written = Path(app_example("export_csv", sessions))
    assert written == sessions / "open-eno-work-log.csv"
    with written.open(newline="", encoding="utf-8") as file:
        rows = list(csv.reader(file))
    header, rows = rows[0], rows[1:]
    assert len(header) == 25
    assert len(rows) == len(labels) + 1
    task = header.index("task")
    assert rows[0][task] == ""
    assert [row[task] for row in rows[1:]] == list(labels.values())
    for row in rows:
        assert len(row) == 25
        # The numbers are numbers: the length of the recording, 9996 samples.
        assert float(row[header.index("duration_s")]) == 39.984
        for column, value in zip(header, row, strict=True):
            if value[:1] in ("=", "+", "-", "@", "\t", "\r", "\n"):
                float(value)  # only a number may begin so
                assert column not in ("task", "session_id")


TRIGGERS = "=+-@\uff1d\uff0b\uff0d\uff20"


def bare(piece: str) -> str:
    """``piece`` without the white space and double quotes in front of it."""
    while piece and (piece[0].isspace() or piece[0] == '"'):
        piece = piece[1:]
    return piece


def test_no_piece_of_a_text_field_of_the_csv_begins_as_a_formula(worn, tmp_path):
    sessions = tmp_path / "sessions"
    first = replay_session(sessions, "record_only", 50, 0, worn)
    # Three thousand labels from the characters that matter, by a fixed seed: a thousand
    # task stretches in each of three sessions.
    rng = random.Random(20261219)
    alphabet = TRIGGERS + "\"',; \t\r\na1"
    labels = [
        "".join(rng.choice(alphabet) for _ in range(rng.randrange(15)))
        for _ in range(3000)
    ]
    session = json.loads((first / "session.json").read_text())
    stretch = session["tasks"][0]
    for n in range(3):
        copy = sessions / f"copy-{n}"
        shutil.copytree(first, copy)
        session["tasks"] = [
            dict(stretch, label=label) for label in labels[n * 1000 :][:1000]
        ]
        session["started_unix"] += 1
        (copy / "session.json").write_text(json.dumps(session))

    written = Path(app_example("export_csv", sessions))
    with written.open(newline="", encoding="utf-8") as file:
        rows = list(csv.reader(file))
    header, rows = rows[0], rows[1:]
    assert len(rows) == 3001
    task = header.index("task")
    fields = [row[task] for row in rows[1:]]
    changed = 0
    for label, field in zip(labels, fields, strict=True):
        assert not any(c in field for c in "\t\r\n"), (label, field)
        for piece in field.replace(";", ",").split(","):
            assert bare(piece)[:1] not in tuple(TRIGGERS), (label, field, piece)
        # Nothing was changed but quotes put in and control characters made spaces.
        spaced = "".join(" " if c in "\t\r\n" else c for c in label)
        assert field.replace("'", "") == spaced.replace("'", ""), (label, field)
        changed += field != spaced
    assert changed > 600
    for row in rows:
        assert len(row) == 25


def test_a_part_without_a_recording_is_skipped_by_a_reader(worn, tmp_path):
    """The engine could not start part 2's recording: the session still reads."""
    folder = Path(
        app_example(
            "replay_session",
            "--no-recording-for-part",
            2,
            tmp_path / "sessions",
            "focus",
            50,
            100,
            worn,
            worn,
        )
    )
    session = json.loads((folder / "session.json").read_text())
    assert [p["recorded"] for p in session["parts"]] == [True, False]
    assert "part-02" in session["save_error"]
    assert not (folder / "part-02").is_dir()
    first, second = read_parts(folder, session)
    assert first.data.shape == (9996, 4)
    assert second is None
    # The lines of both links are there all the same.
    lines = read_lines(folder)
    part = session["parts"][1]
    last = session_sample(part, part["samples"]) // 250
    assert lines[-1]["second"] == last
    assert session["actual_s"] * 250 == session_sample(part, part["samples"])


def test_a_jump_inside_a_part_places_its_samples(worn, tmp_path):
    """A link that went silent for 300 s and carried on: one part with a jump."""
    raw = (worn / "raw.bin").read_bytes()
    silent = tmp_path / "silent"
    silent.mkdir()
    cut = 100_000
    (silent / "raw.bin").write_bytes(raw[:cut] + bytes(1_500_000) + raw[cut:])
    # As a recording that was never closed: its counts are those its bytes decode to.
    meta = json.loads((worn / "meta.json").read_text())
    meta.update(finished=False, samples=0, lost=0)
    (silent / "meta.json").write_text(json.dumps(meta))

    folder = replay_session(tmp_path / "sessions", "focus", 50, 0, silent)
    session = json.loads((folder / "session.json").read_text())
    (part,) = session["parts"]
    (jump,) = part["jumps"]
    (recording,) = read_parts(folder, session)
    assert recording.data.shape[0] == part["samples"] - part["lost"]
    # Before the jump the samples lie where they are; from it on, further on by what
    # the clock measured (about 300 s), from a whole second.
    assert session_sample(part, jump["sample"] - 1) == jump["sample"] - 1
    assert session_sample(part, jump["sample"]) == jump["session_sample"]
    assert jump["session_sample"] % 250 == 0
    moved_s = (jump["session_sample"] - jump["sample"]) / 250
    # The replay runs at 50 times real time, so a machine that stalls for a moment as the
    # silence begins or ends moves this by 50 times the stall (265.1 s was measured on
    # GitHub's Intel Mac once: a stall of 0.7 s). One second of stall is allowed each way.
    # The lines below hold whatever was measured to the rest of the session exactly.
    assert 250 <= moved_s <= 350, moved_s
    assert session["actual_s"] * 250 == session_sample(part, part["samples"])
    # Every line after the jump holds a second its samples map to.
    lines = read_lines(folder)
    late = [
        line["second"] for line in lines if line["second"] * 250 > jump["sample"] + 250
    ]
    assert late and late[0] == jump["session_sample"] // 250 + 1
    assert late[-1] <= session_sample(part, part["samples"]) // 250
