"""Runs the Python snippets of README.md and docs/quickstart.md.

The snippets are read from the markdown files themselves, so the
documentation and this test cannot drift. Every ``python`` fence is runnable.
A snippet that needs the real headset is not written as a ``python`` fence; it
is a ``text`` fence and the page says it needs the headset.

Each snippet runs in a fresh namespace, in a scratch folder (entered and left
by ``working_directory``) that is shared by the snippets of one page (the read snippets read the recording folder that the
record snippet wrote). The one place a snippet is changed: the port literal
``"/dev/cu.XXXX"`` becomes the pseudo-terminal of a device playing a captured
fixture (``tests/fixtures/start_6s.bin``). No mock objects.
"""

import contextlib
import io
import os
import re
from collections.abc import Iterator
from pathlib import Path

import pytest
from pty_device import PtyDevice, fixture

ROOT = Path(__file__).resolve().parents[2]
DOCS = ROOT / "docs"
README = ROOT / "README.md"
QUICKSTART = DOCS / "quickstart.md"

PORT_LITERAL = '"/dev/cu.XXXX"'
KNOWN_LANGUAGES = {"python", "bash", "text", ""}


def doc_pages() -> list[Path]:
    """Every markdown page under docs/ except the design and plan documents."""
    return sorted(
        p for p in DOCS.rglob("*.md") if "superpowers" not in p.relative_to(DOCS).parts
    )


def fences(markdown: str, name: str) -> list[tuple[str, str]]:
    """(language, body) of every fenced block; fails on a fence not understood."""
    found = []
    lines = markdown.split("\n")
    i = 0
    while i < len(lines):
        line = lines[i]
        if line.lstrip().startswith("~~~"):
            pytest.fail(f"{name}:{i + 1}: ~~~ fence")
        if line.lstrip().startswith("```"):
            m = re.fullmatch(r"```(\w*)", line)
            if not m:
                pytest.fail(f"{name}:{i + 1}: indented or unrecognised fence {line!r}")
            language = m.group(1)
            if language not in KNOWN_LANGUAGES:
                pytest.fail(f"{name}:{i + 1}: unknown fence language {language!r}")
            body = []
            i += 1
            while i < len(lines) and lines[i] != "```":
                body.append(lines[i])
                i += 1
            if i == len(lines):
                pytest.fail(f"{name}: unclosed fence")
            found.append((language, "\n".join(body) + "\n"))
        i += 1
    return found


def blocks(path: Path, language: str) -> list[str]:
    return [b for lang, b in fences(path.read_text(), path.name) if lang == language]


@contextlib.contextmanager
def working_directory(path: Path) -> Iterator[None]:
    """Run the body in ``path``, then return to the directory it started in."""
    before = os.getcwd()
    os.chdir(path)
    try:
        yield
    finally:
        os.chdir(before)


def run_snippet(block: str, name: str) -> tuple[str, bytes]:
    """Run one snippet against a device playing a fixture: (stdout, bytes written)."""
    device = PtyDevice.playing(fixture("start_6s.bin"))
    try:
        code = block.replace(PORT_LITERAL, repr(device.path))
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            exec(compile(code, name, "exec"), {})  # noqa: S102 - the docs' own snippets
        return out.getvalue(), device.received()
    finally:
        device.hang_up()


@pytest.mark.parametrize("path", [README, *doc_pages()], ids=lambda p: p.name)
def test_every_fence_is_understood(path):
    fences(path.read_text(), path.name)


@pytest.mark.parametrize(
    "path", [p for p in doc_pages() if p != QUICKSTART], ids=lambda p: p.name
)
def test_no_python_blocks_in_other_pages(path):
    # Python blocks elsewhere would not be run by this file.
    assert not blocks(path, "python")


def test_the_port_literal_is_only_in_connect_calls():
    for path in [README, QUICKSTART]:
        for block in blocks(path, "python"):
            for line in block.splitlines():
                if PORT_LITERAL in line:
                    assert f"connect({PORT_LITERAL})" in line, (path.name, line)


def test_readme_example_runs(tmp_path):
    snippets = blocks(README, "python")
    assert len(snippets) == 1
    with working_directory(tmp_path):
        out, written = run_snippet(snippets[0], "README.md")
    assert written == bytes([0xAA])
    shape, markers = out.splitlines()
    rows, columns = shape.strip("()").split(", ")
    assert int(rows) >= 500 and columns == "4"
    assert markers == "['start']"
    assert sorted(p.name for p in (tmp_path / "my-session").iterdir()) == [
        "clock.jsonl",
        "markers.jsonl",
        "meta.json",
        "raw.bin",
        "recording.bdf",
    ]


def test_quickstart_snippets_run(tmp_path):
    snippets = blocks(QUICKSTART, "python")
    assert len(snippets) == 5
    outputs = []
    for i, block in enumerate(snippets):
        with working_directory(tmp_path):
            out, written = run_snippet(block, f"quickstart.md[{i}]")
        outputs.append(out)
        # Only the snippets that connect talk to the device, and only one byte.
        assert written == (bytes([0xAA]) if "connect(" in block else b"")

    stream, record, read, replay, bdf = (o.splitlines() for o in outputs)
    assert stream[0] == "['A2', 'A1', 'C4', 'C3'] 250.0"
    assert stream[1:] == [f"{i} 25 (25, 4) 0" for i in range(5)]
    assert record == ["my-session"]
    rows, columns = read[0].strip("()").split(", ")
    assert int(rows) >= 500 and columns == "4"
    # The marker is placed a few milliseconds after the recording opens.
    assert read[1] == "[]"
    assert re.fullmatch(r"\[\('start', \d+\)\]", read[2])
    assert int(re.findall(r"\d+", read[2])[0]) < 50
    assert read[3] == "P01 True"
    # Chunks of 25 samples; the last one can be shorter.
    count, total = (int(v) for v in replay[0].split())
    assert total == int(rows)
    assert count == -(-int(rows) // 25)
    assert replay[1] == "25 4"
    assert bdf[0] == "250.0"
    assert len(bdf) == 2 and "A2" in bdf[1]
