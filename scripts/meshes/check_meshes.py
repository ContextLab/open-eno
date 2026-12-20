"""Measure the meshes the app ships (app/ui/assets/meshes.json).

For the brain (each connected piece, which is each half) and the head it counts: vertices
at the same place, triangles with no area, triangles given twice, edges with one triangle
(the rim of a hole), edges with more than two triangles, pairs of neighbouring triangles
whose winding disagrees, and, for the brain, triangles of one half that cut through a
triangle of the other half or of their own half.

Run:  python scripts/meshes/check_meshes.py [path to meshes.json] [--json]
It reads the file and writes nothing.
"""

from __future__ import annotations

import base64
import json
import sys
from collections import defaultdict
from pathlib import Path

import numpy as np
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components
from scipy.spatial import cKDTree

DEFAULT = Path(__file__).resolve().parents[2] / "app" / "ui" / "assets" / "meshes.json"


def decode(mesh: dict, scale: float) -> tuple[np.ndarray, np.ndarray]:
    """The whole-number vertices (as stored) and the faces of one mesh of the file."""
    whole = np.frombuffer(base64.b64decode(mesh["v"]), dtype="<i2").reshape(-1, 3)
    kind = "<u4" if mesh.get("wide") else "<u2"
    faces = (
        np.frombuffer(base64.b64decode(mesh["f"]), dtype=kind)
        .reshape(-1, 3)
        .astype(np.int64)
    )
    del scale
    return whole.astype(np.int64), faces


def pieces(n_vertices: int, faces: np.ndarray) -> np.ndarray:
    """For each vertex, the number of the connected piece it is in."""
    rows = np.concatenate([faces[:, 0], faces[:, 1], faces[:, 2]])
    cols = np.concatenate([faces[:, 1], faces[:, 2], faces[:, 0]])
    graph = coo_matrix(
        (np.ones(len(rows)), (rows, cols)), shape=(n_vertices, n_vertices)
    )
    return connected_components(graph, directed=False)[1]


def edge_counts(faces: np.ndarray) -> tuple[dict, dict]:
    """Undirected edges with their triangles, and directed edges with how often they occur."""
    undirected: dict[tuple[int, int], list[int]] = defaultdict(list)
    directed: dict[tuple[int, int], int] = defaultdict(int)
    for i, (a, b, c) in enumerate(faces.tolist()):
        for u, v in ((a, b), (b, c), (c, a)):
            undirected[(min(u, v), max(u, v))].append(i)
            directed[(u, v)] += 1
    return undirected, directed


def crossing_pairs(vertices: np.ndarray, faces: np.ndarray) -> list[tuple[int, int]]:
    """Pairs of triangles that share no vertex and cut through each other."""
    tri = vertices[faces].astype(float)
    centres = tri.mean(axis=1)
    reach = np.linalg.norm(tri - centres[:, None, :], axis=2).max(axis=1)
    tree = cKDTree(centres)
    found = []
    for i, j in tree.query_pairs(2 * reach.max()):
        if np.linalg.norm(centres[i] - centres[j]) > reach[i] + reach[j]:
            continue
        if set(faces[i].tolist()) & set(faces[j].tolist()):
            continue
        if cuts(tri[i], tri[j]) or cuts(tri[j], tri[i]):
            found.append((int(i), int(j)))
    return found


def cuts(a: np.ndarray, b: np.ndarray) -> bool:
    """Whether an edge of triangle `a` passes through the inside of triangle `b`."""
    normal = np.cross(b[1] - b[0], b[2] - b[0])
    size = np.linalg.norm(normal)
    if size == 0:
        return False
    for k in range(3):
        p, q = a[k], a[(k + 1) % 3]
        dp, dq = np.dot(p - b[0], normal), np.dot(q - b[0], normal)
        if dp * dq >= 0:
            continue
        x = p + (q - p) * (dp / (dp - dq))
        inside = True
        for m in range(3):
            edge = b[(m + 1) % 3] - b[m]
            if np.dot(np.cross(edge, x - b[m]), normal) <= 1e-9 * size * size:
                inside = False
                break
        if inside:
            return True
    return False


def measure(vertices: np.ndarray, faces: np.ndarray, crossings: bool) -> dict:
    """The counts for one mesh, and for each connected piece of it."""
    out: dict = {"vertices": len(vertices), "faces": len(faces)}
    used = np.zeros(len(vertices), dtype=bool)
    used[faces.ravel()] = True
    out["vertices_in_no_face"] = int((~used).sum())
    _, counts = np.unique(vertices, axis=0, return_counts=True)
    out["vertices_at_a_place_already_taken"] = int((counts - 1).sum())
    tri = vertices[faces].astype(float)
    area2 = np.linalg.norm(
        np.cross(tri[:, 1] - tri[:, 0], tri[:, 2] - tri[:, 0]), axis=1
    )
    out["faces_with_no_area"] = int((area2 == 0).sum())
    out["faces_naming_a_vertex_twice"] = int(
        (
            (faces[:, 0] == faces[:, 1])
            | (faces[:, 1] == faces[:, 2])
            | (faces[:, 0] == faces[:, 2])
        ).sum()
    )
    out["faces_given_twice"] = int(
        len(faces) - len(np.unique(np.sort(faces, axis=1), axis=0))
    )
    undirected, directed = edge_counts(faces)
    out["edges"] = len(undirected)
    out["edges_with_one_face"] = sum(1 for f in undirected.values() if len(f) == 1)
    out["edges_with_more_than_two_faces"] = sum(
        1 for f in undirected.values() if len(f) > 2
    )
    # Two neighbours wound the same way run along their shared edge in opposite directions.
    out["edges_whose_two_faces_disagree_in_winding"] = sum(
        1
        for (u, v), f in undirected.items()
        if len(f) == 2
        and (directed.get((u, v), 0) != 1 or directed.get((v, u), 0) != 1)
    )
    label = pieces(len(vertices), faces)
    sizes = np.bincount(label[used])
    out["pieces"] = [int(s) for s in sorted(sizes[sizes > 0], reverse=True)]
    # The volume says which way the faces look: positive when they look outwards.
    out["signed_volume_mm3_over_scale3"] = float(
        np.einsum("ij,ij->i", tri[:, 0], np.cross(tri[:, 1], tri[:, 2])).sum() / 6
    )
    if crossings:
        pairs = crossing_pairs(vertices, faces)
        face_piece = label[faces[:, 0]]
        out["pairs_of_faces_that_cut_each_other"] = len(pairs)
        out["of_them_between_two_pieces"] = sum(
            1 for i, j in pairs if face_piece[i] != face_piece[j]
        )
        out["faces_in_a_cutting_pair"] = len({f for pair in pairs for f in pair})
        out["cutting_pairs"] = pairs
    return out


def main() -> int:
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    path = Path(args[0]) if args else DEFAULT
    file = json.loads(path.read_text())
    report = {}
    for name in ("brain", "head"):
        vertices, faces = decode(file[name], file["scale"])
        report[name] = measure(vertices, faces, crossings=name == "brain")
    if "--json" in sys.argv:
        print(json.dumps(report))
    else:
        for name, counts in report.items():
            print(name)
            for key, value in counts.items():
                if key != "cutting_pairs":
                    print(f"  {key}: {value}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
