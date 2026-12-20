"""The meshes the app ships are measured as they are in the file."""

from __future__ import annotations

import importlib.util
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location(
    "check_meshes", ROOT / "scripts" / "meshes" / "check_meshes.py"
)
check_meshes = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(check_meshes)

FILE = json.loads((ROOT / "app" / "ui" / "assets" / "meshes.json").read_text())


def counts(name: str, crossings: bool) -> dict:
    vertices, faces = check_meshes.decode(FILE[name], FILE["scale"])
    return check_meshes.measure(vertices, faces, crossings=crossings)


def test_the_brain_is_two_closed_surfaces_that_cut_nothing() -> None:
    brain = counts("brain", crossings=True)
    assert brain["vertices"] == 20484
    assert brain["faces"] == 40960
    assert brain["pieces"] == [10242, 10242]
    assert brain["vertices_in_no_face"] == 0
    assert brain["vertices_at_a_place_already_taken"] == 0
    assert brain["faces_with_no_area"] == 0
    assert brain["faces_naming_a_vertex_twice"] == 0
    assert brain["faces_given_twice"] == 0
    assert brain["edges_with_one_face"] == 0
    assert brain["edges_with_more_than_two_faces"] == 0
    assert brain["edges_whose_two_faces_disagree_in_winding"] == 0
    assert brain["signed_volume_mm3_over_scale3"] > 0
    assert brain["pairs_of_faces_that_cut_each_other"] == 0, brain["cutting_pairs"]


def test_the_halves_of_the_brain_keep_to_their_sides() -> None:
    vertices, faces = check_meshes.decode(FILE["brain"], FILE["scale"])
    piece = check_meshes.pieces(len(vertices), faces)
    for k in (0, 1):
        x = vertices[piece == k, 0]
        left = x.mean() < 0
        assert (x.max() < 0) if left else (x.min() > 0), (k, int(x.min()), int(x.max()))


def test_the_head_has_no_broken_faces() -> None:
    # The head is an open surface (the scan with its inner surfaces removed): it has a rim,
    # and vertices that the scan's texture seams give twice. Its faces are whole.
    head = counts("head", crossings=False)
    assert head["vertices"] == 9203
    assert head["faces_with_no_area"] == 0
    assert head["faces_naming_a_vertex_twice"] == 0
    assert head["faces_given_twice"] == 0
    assert head["edges_with_more_than_two_faces"] == 0
    assert head["edges_whose_two_faces_disagree_in_winding"] == 0
    assert head["signed_volume_mm3_over_scale3"] > 0


def test_the_repair_of_the_file_as_it_was_gives_the_shipped_file(
    tmp_path: Path,
) -> None:
    import base64
    import hashlib
    import subprocess
    import sys

    import numpy as np

    shipped = (ROOT / "app" / "ui" / "assets" / "meshes.json").read_bytes()
    before = json.loads(
        (ROOT / "scripts" / "meshes" / "brain-before-repair.json").read_text()
    )
    file = json.loads(shipped)
    vertices = (
        np.frombuffer(base64.b64decode(file["brain"]["v"]), dtype="<i2")
        .reshape(-1, 3)
        .copy()
    )
    for index, x, y, z in before["vertices"]:
        vertices[index] = (x, y, z)
    file["brain"]["v"] = base64.b64encode(vertices.astype("<i2").tobytes()).decode(
        "ascii"
    )
    was = tmp_path / "meshes.json"
    was.write_text(json.dumps(file, separators=(",", ":")) + "\n")
    assert hashlib.sha256(was.read_bytes()).hexdigest() == before["sha256_before"]
    assert was.read_bytes() != shipped
    done = subprocess.run(
        [
            sys.executable,
            str(ROOT / "scripts" / "meshes" / "repair_meshes.py"),
            str(was),
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    assert done.returncode == 0, done.stdout + done.stderr
    assert (
        hashlib.sha256(was.read_bytes()).hexdigest()
        == hashlib.sha256(shipped).hexdigest()
    )
