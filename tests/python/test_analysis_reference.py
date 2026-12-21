"""The committed analysis reference files are what the script computes.

``scripts/analysis/reference.py`` computes the analysis of a recording with
numpy and scipy, independently of the Rust. ``tests/analysis_reference.rs``
compares the crate with the two files the script wrote. This test rebuilds
each file from its capture, so the committed files cannot drift from the
script.
"""

import json
import math
import subprocess
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests" / "fixtures"

sys.path.insert(0, str(ROOT / "scripts" / "analysis"))

import reference


def assert_same(got, want, where: str) -> None:
    """Numbers within 1e-7 relative or 1e-9 absolute; everything else equal."""
    if isinstance(want, dict):
        assert isinstance(got, dict) and got.keys() == want.keys(), where
        for key in want:
            assert_same(got[key], want[key], f"{where}.{key}")
    elif isinstance(want, list):
        assert isinstance(got, list) and len(got) == len(want), where
        for i, (g, w) in enumerate(zip(got, want, strict=True)):
            assert_same(g, w, f"{where}[{i}]")
    elif isinstance(want, float):
        assert isinstance(got, float), where
        assert math.isclose(got, want, rel_tol=1e-7, abs_tol=1e-9), (where, got, want)
    else:
        assert type(got) is type(want) and got == want, (where, got, want)


@pytest.mark.parametrize(
    ("name", "band_powers"), [("worn_cues_40s", True), ("desk_6min", False)]
)
def test_committed_reference_is_what_the_script_computes(tmp_path, name, band_powers):
    folder = tmp_path / name
    subprocess.run(
        [
            "cargo",
            "run",
            "--quiet",
            "--example",
            "bin_to_recording",
            "--",
            str(FIXTURES / f"{name}.bin"),
            str(folder),
        ],
        cwd=ROOT,
        check=True,
    )
    computed = reference.compute(folder, band_powers=band_powers)
    committed = json.loads((FIXTURES / "analysis" / f"{name}.json").read_text())
    # Through JSON, so that both sides hold the same types.
    assert_same(json.loads(reference.dumps(computed)), committed, name)
