"""Repair the brain of the meshes the app ships (app/ui/assets/meshes.json), in place.

Two things are put right, and nothing else of the file is touched:

1. The two halves reach across the middle of the head into each other. Each half is kept
   to its own side: a vertex nearer the middle than GAP is moved out to GAP.
2. Triangles that cut through each other. The vertices of such triangles are moved towards
   the middle of their neighbours, a step at a time, until no pair is left.

No vertex or face is added or removed, so the order of the vertices (which the shading of
the areas goes by) stays. The script then measures the result with check_meshes.py and
writes the file only if the brain is clean. Run on a clean file it changes nothing.

Run:  python scripts/meshes/repair_meshes.py [path to meshes.json]
"""

from __future__ import annotations

import base64
import json
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check_meshes

# In the file's whole numbers (sixtieths of a millimetre): 0.25 mm on each side.
GAP = 15
ROUNDS = 40


def repair(vertices: np.ndarray, faces: np.ndarray) -> tuple[np.ndarray, dict]:
    """The repaired vertices and what was done."""
    out = vertices.copy()
    piece = check_meshes.pieces(len(out), faces)
    done = {
        "moved_out_from_the_middle": 0,
        "rounds_of_smoothing": 0,
        "vertices_smoothed": 0,
    }
    for k in np.unique(piece):
        mine = piece == k
        if out[mine, 0].mean() < 0:
            over = mine & (out[:, 0] > -GAP)
            out[over, 0] = -GAP
        else:
            over = mine & (out[:, 0] < GAP)
            out[over, 0] = GAP
        done["moved_out_from_the_middle"] += int(over.sum())
    neighbours: list[set[int]] = [set() for _ in range(len(out))]
    for a, b, c in faces.tolist():
        neighbours[a] |= {b, c}
        neighbours[b] |= {a, c}
        neighbours[c] |= {a, b}
    touched: set[int] = set()
    for _ in range(ROUNDS):
        pairs = check_meshes.crossing_pairs(out, faces)
        if not pairs:
            break
        done["rounds_of_smoothing"] += 1
        which = sorted({int(v) for pair in pairs for f in pair for v in faces[f]})
        touched |= set(which)
        moved = {
            v: np.rint(
                0.5 * out[v] + 0.5 * out[sorted(neighbours[v])].mean(axis=0)
            ).astype(np.int64)
            for v in which
        }
        for v, place in moved.items():
            side = -1 if out[piece == piece[v], 0].mean() < 0 else 1
            if side * place[0] < GAP:
                place[0] = side * GAP
            out[v] = place
    done["vertices_smoothed"] = len(touched)
    done["farthest_move_mm"] = float(np.linalg.norm(out - vertices, axis=1).max() / 60)
    done["vertices_moved"] = int((out != vertices).any(axis=1).sum())
    return out, done


def main() -> int:
    path = Path(sys.argv[1]) if len(sys.argv) > 1 else check_meshes.DEFAULT
    file = json.loads(path.read_text())
    vertices, faces = check_meshes.decode(file["brain"], file["scale"])
    fixed, done = repair(vertices, faces)
    after = check_meshes.measure(fixed, faces, crossings=True)
    clean = all(
        after[key] == 0
        for key in (
            "pairs_of_faces_that_cut_each_other",
            "faces_with_no_area",
            "vertices_at_a_place_already_taken",
            "edges_with_one_face",
            "edges_with_more_than_two_faces",
            "edges_whose_two_faces_disagree_in_winding",
        )
    )
    print(json.dumps(done))
    if not clean:
        print(
            "not clean after the repair; nothing written",
            {k: v for k, v in after.items() if k != "cutting_pairs"},
        )
        return 1
    if done["vertices_moved"] == 0:
        print("nothing to repair; nothing written")
        return 0
    assert fixed.min() >= -32768 and fixed.max() <= 32767
    file["brain"]["v"] = base64.b64encode(fixed.astype("<i2").tobytes()).decode("ascii")
    path.write_text(json.dumps(file, separators=(",", ":")) + "\n")
    print("written", path.name)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
