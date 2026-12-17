"""The shipped area weights: the file, its checksum and the planted patterns.

The first four tests read committed files and need no MNE. The last rebuilds
the head model with ``scripts/model/build_weights.py`` and is run with
``-m model``.
"""

import hashlib
import json
import os
import re
import subprocess
from pathlib import Path

import numpy as np
import pytest

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "src" / "analysis" / "data"
# The prototype's model.json, columns reordered to A2, A1, C4, C3.
PROTOTYPE = {
    "left_upper": [-0.101656, -0.286709, -0.450818, 0.839183],
    "right_upper": [-0.281961, -0.075827, 0.831099, -0.473311],
    "left_lower": [-0.372080, 0.815638, -0.000510, -0.443048],
    "right_lower": [0.820926, -0.347529, -0.452629, -0.020767],
    "middle": [0.556385, -0.548839, 0.437352, -0.444898],
}
LEADFIELD = {
    "left_upper": [-0.032864, -0.003985, -0.031030, 0.067878],
    "right_upper": [-0.002424, -0.033364, 0.068520, -0.032733],
    "left_lower": [-0.015002, 0.082055, -0.037107, -0.029946],
    "right_lower": [0.078127, -0.013761, -0.028659, -0.035707],
    "middle": [0.034334, -0.035308, 0.041006, -0.040033],
}


def test_the_shipped_weights_are_the_prototypes():
    model = json.loads((DATA / "areas-v1.json").read_text())
    assert (model["format"], model["version"]) == ("open-eno-area-weights", 1)
    assert model["channels"] == ["A2", "A1", "C4", "C3"]
    assert [a["id"] for a in model["areas"]] == list(PROTOTYPE)
    assert [a["sources"] for a in model["areas"]] == [1335, 1340, 822, 833, 398]
    for area in model["areas"]:
        assert np.abs(np.array(area["weights"]) - PROTOTYPE[area["id"]]).max() < 5e-6
        assert np.abs(np.array(area["leadfield"]) - LEADFIELD[area["id"]]).max() < 5e-6
        assert abs(sum(area["weights"])) < 5e-6
        assert abs(np.linalg.norm(area["weights"]) - 1.0) < 5e-6


def test_each_area_answers_most_to_its_own_pattern():
    model = json.loads((DATA / "areas-v1.json").read_text())
    w = np.array([a["weights"] for a in model["areas"]])
    lead = np.array([a["leadfield"] for a in model["areas"]])
    answer = (
        w @ lead.T
    ) ** 2  # row: the area read; column: the area whose pattern is planted
    assert np.argmax(answer, axis=0).tolist() == [0, 1, 2, 3, 4]
    assert (
        abs(answer[4, 0] / answer[0, 0] - 0.6299) < 0.001
    )  # Middle answers 63 % as much


def test_the_checksum_and_the_provenance_match_the_file():
    prov = json.loads((DATA / "areas-v1.provenance.json").read_text())
    assert (
        hashlib.sha256((DATA / "areas-v1.json").read_bytes()).hexdigest()
        == prov["sha256"]
    )
    assert prov["packages"]["mne"] == "1.13.2"
    assert prov["sensor_sites"] == {"C3": "C3", "C4": "C4", "A1": "TP9", "A2": "TP10"}
    text = (DATA / "areas-v1.provenance.json").read_text()
    assert not re.search(r"/Users/|/home/|[A-Za-z]:\\|@", text)


def test_the_planted_patterns_are_the_prototypes():
    plants = json.loads((ROOT / "tests/fixtures/analysis/area_plants.json").read_text())
    assert plants["channels"] == ["A2", "A1", "C4", "C3"]
    assert (
        np.abs(
            np.array(plants["under_c3"]) - [-0.010601, 0.002747, -0.009995, 0.078691]
        ).max()
        < 5e-6
    )
    assert (
        np.abs(
            np.array(plants["under_c4"]) - [0.002862, -0.011835, 0.087915, -0.011052]
        ).max()
        < 5e-6
    )


@pytest.mark.model
def test_a_rebuild_matches_the_shipped_file():
    cache = os.environ[
        "OPEN_ENO_MODEL_CACHE"
    ]  # a folder; fsaverage is downloaded into it once
    run = subprocess.run(
        [
            "uv",
            "run",
            "--no-project",
            "--python",
            "3.12",
            "--with-requirements",
            str(ROOT / "scripts/model/requirements.txt"),
            "python",
            str(ROOT / "scripts/model/build_weights.py"),
            "--cache",
            cache,
            "--check",
        ],
        check=False,
        capture_output=True,
        text=True,
    )
    assert run.returncode == 0, run.stdout + run.stderr
