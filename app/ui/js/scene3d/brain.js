// The brain: a solid surface that can be shaded by area, and a test of whether a point lies
// inside it, which the links use to stay inside.
import * as THREE from "../../vendor/three/build/three.module.js";
import { geometryOf } from "./meshes.js";

const BASE = [0.33, 0.4, 0.64];
/** The side of one cell of the inside test, in millimetres. */
const CELL = 2;
/** How many cells the folds of the surface are closed over. */
const CLOSE = 3;

/**
 * Which cells of a grid over the brain are inside its surface. Each line of cells along x is
 * cut by the surface an even number of times; the cells between an odd and the next even
 * crossing are inside. The folds of each half are closed over; the cleft between the two
 * halves stays outside except where the halves touch, so a link from one half to the other
 * can only cross where they do.
 */
function insideGrid({ positions, index }) {
  const min = [Infinity, Infinity, Infinity];
  const max = [-Infinity, -Infinity, -Infinity];
  for (let i = 0; i < positions.length; i += 3) {
    for (let k = 0; k < 3; k += 1) {
      if (positions[i + k] < min[k]) min[k] = positions[i + k];
      if (positions[i + k] > max[k]) max[k] = positions[i + k];
    }
  }
  const origin = min.map((v) => v - CELL * (CLOSE + 2));
  const n = max.map((v, k) => Math.ceil((v - origin[k]) / CELL) + CLOSE + 3);
  const crossings = new Array(n[1] * n[2]);
  // Each triangle, seen along x: the lines of cells it covers, and where it cuts each.
  for (let t = 0; t < index.length; t += 3) {
    const a = index[t] * 3;
    const b = index[t + 1] * 3;
    const c = index[t + 2] * 3;
    const [ay, az, by, bz, cy, cz] = [positions[a + 1], positions[a + 2], positions[b + 1], positions[b + 2], positions[c + 1], positions[c + 2]];
    const det = (by - ay) * (cz - az) - (cy - ay) * (bz - az);
    if (Math.abs(det) < 1e-9) continue;
    const j0 = Math.max(0, Math.floor((Math.min(ay, by, cy) - origin[1]) / CELL));
    const j1 = Math.min(n[1] - 1, Math.ceil((Math.max(ay, by, cy) - origin[1]) / CELL));
    const k0 = Math.max(0, Math.floor((Math.min(az, bz, cz) - origin[2]) / CELL));
    const k1 = Math.min(n[2] - 1, Math.ceil((Math.max(az, bz, cz) - origin[2]) / CELL));
    for (let j = j0; j <= j1; j += 1) {
      const y = origin[1] + (j + 0.5) * CELL;
      for (let k = k0; k <= k1; k += 1) {
        const z = origin[2] + (k + 0.5) * CELL;
        const u = ((y - ay) * (cz - az) - (cy - ay) * (z - az)) / det;
        const v = ((by - ay) * (z - az) - (y - ay) * (bz - az)) / det;
        // Half-open, so that a line through an edge shared by two triangles counts once.
        if (u < 0 || v < 0 || u + v >= 1) continue;
        const x = positions[a] + u * (positions[b] - positions[a]) + v * (positions[c] - positions[a]);
        (crossings[j * n[2] + k] ??= []).push(x);
      }
    }
  }
  const cells = new Uint8Array(n[0] * n[1] * n[2]);
  const at = (i, j, k) => (i * n[1] + j) * n[2] + k;
  for (let j = 0; j < n[1]; j += 1) {
    for (let k = 0; k < n[2]; k += 1) {
      const xs = crossings[j * n[2] + k];
      if (!xs || xs.length < 2) continue;
      xs.sort((p, q) => p - q);
      for (let s = 0; s + 1 < xs.length; s += 2) {
        const i0 = Math.max(0, Math.ceil((xs[s] - origin[0]) / CELL - 0.5));
        const i1 = Math.min(n[0] - 1, Math.floor((xs[s + 1] - origin[0]) / CELL - 0.5));
        for (let i = i0; i <= i1; i += 1) cells[at(i, j, k)] = 1;
      }
    }
  }
  // The folds of the surface are closed, so that inside means inside the brain's outline and
  // not only inside its grey and white matter: cells are spread by CLOSE cells along each
  // axis and then drawn back by as many.
  const pass = (wanted) => {
    const strides = [n[1] * n[2], n[2], 1];
    for (let axis = 0; axis < 3; axis += 1) {
      const from = cells.slice();
      const stride = strides[axis];
      const length = n[axis];
      for (let c = 0; c < cells.length; c += 1) {
        if (from[c] === wanted) continue;
        const place = Math.floor(c / stride) % length;
        for (let d = 1; d <= CLOSE; d += 1) {
          if ((place - d >= 0 && from[c - d * stride] === wanted) || (place + d < length && from[c + d * stride] === wanted)) {
            cells[c] = wanted;
            break;
          }
        }
      }
    }
  };
  const raw = cells.slice();
  pass(1);
  pass(0);
  // Closing also fills the cleft between the two halves of the brain, which is open to the
  // outside. It is opened again wherever the halves do not touch: on each line across the
  // head, when the cells nearest the middle on either side are not next to each other.
  const centre = Math.round((0 - origin[0]) / CELL - 0.5);
  const reach = Math.ceil(16 / CELL);
  for (let j = 0; j < n[1]; j += 1) {
    for (let k = 0; k < n[2]; k += 1) {
      let below = -1;
      let above = -1;
      for (let i = centre; i >= Math.max(0, centre - reach); i -= 1) {
        if (raw[at(i, j, k)]) {
          below = i;
          break;
        }
      }
      for (let i = centre + 1; i <= Math.min(n[0] - 1, centre + reach); i += 1) {
        if (raw[at(i, j, k)]) {
          above = i;
          break;
        }
      }
      if (below >= 0 && above >= 0 && above - below <= 1) continue;
      const from = below >= 0 ? below + 1 : centre - reach;
      const to = above >= 0 ? above - 1 : centre + reach;
      for (let i = Math.max(0, from); i <= Math.min(n[0] - 1, to); i += 1) cells[at(i, j, k)] = 0;
    }
  }
  const cellAt = (x, y, z) => {
    const i = Math.floor((x - origin[0]) / CELL);
    const j = Math.floor((y - origin[1]) / CELL);
    const k = Math.floor((z - origin[2]) / CELL);
    if (i < 0 || j < 0 || k < 0 || i >= n[0] || j >= n[1] || k >= n[2]) return 0;
    return cells[at(i, j, k)];
  };
  return cellAt;
}

const AROUND = [
  [1, 0, 0],
  [-1, 0, 0],
  [0, 1, 0],
  [0, -1, 0],
  [0, 0, 1],
  [0, 0, -1],
];

/** Add the brain to the stage. */
export function createBrain(stage, meshes) {
  const geometry = geometryOf(meshes.brain);
  const count = meshes.brain.positions.length / 3;
  const colours = new Float32Array(count * 3);
  for (let v = 0; v < count; v += 1) colours.set(BASE, v * 3);
  geometry.setAttribute("color", new THREE.BufferAttribute(colours, 3));
  const material = new THREE.MeshPhongMaterial({
    vertexColors: true,
    shininess: 12,
    specular: new THREE.Color(0x141a2c),
  });
  const mesh = new THREE.Mesh(geometry, material);
  mesh.renderOrder = 2;
  stage.scene.add(mesh);
  // The same surface drawn into the depth buffer only, before anything see-through. With it,
  // a see-through brain shows the nearest part of its surface at each point and nothing of
  // the folds behind. Without it the triangles blend in the order of the file, and a fold
  // behind shows through wherever it happens to be drawn first: patches of another shade.
  // It lies a hair behind the surface so that the surface itself always passes.
  const nearest = new THREE.Mesh(
    geometry,
    new THREE.MeshBasicMaterial({ colorWrite: false, transparent: true, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 }),
  );
  // Marked see-through so that it is drawn with the see-through things, after every solid
  // one: the headset of the fit view, where it lies behind the brain, is then already drawn
  // and shows faintly through it. Among the see-through things it is the first.
  nearest.renderOrder = 1;
  nearest.visible = false;
  stage.scene.add(nearest);
  let cellAt = null;
  return {
    mesh,
    /** Draw the brain see-through (`opacity` below 1) or solid (1), or not at all. */
    setLook(opacity, visible = true) {
      material.transparent = opacity < 1;
      material.opacity = opacity;
      material.depthWrite = true;
      material.needsUpdate = true;
      mesh.visible = visible;
      nearest.visible = visible && opacity < 1;
    },
    /**
     * Whether a point is inside the brain with `room_mm` to spare in every direction along
     * the three axes.
     */
    inside([x, y, z], room_mm = 0) {
      cellAt ??= insideGrid(meshes.brain);
      if (!cellAt(x, y, z)) return false;
      if (room_mm > 0) {
        for (const [dx, dy, dz] of AROUND) {
          if (!cellAt(x + dx * room_mm, y + dy * room_mm, z + dz * room_mm)) return false;
        }
      }
      return true;
    },
    /**
     * Shade the surface: `weights` is one byte for each vertex and area (vertex by vertex),
     * `colours` one [r, g, b] (0 to 1) and `strengths` one number (0 to 1) for each area. A
     * vertex takes the base colour mixed towards each area's colour by its weight.
     */
    shade(weights, colours_, strengths = null) {
      const areas = colours_.length;
      for (let v = 0; v < count; v += 1) {
        let r = BASE[0];
        let g = BASE[1];
        let b = BASE[2];
        for (let a = 0; a < areas; a += 1) {
          const w = (weights[v * areas + a] / 255) * 0.75 * (strengths ? strengths[a] : 1);
          if (w <= 0) continue;
          r += (colours_[a][0] - r) * w;
          g += (colours_[a][1] - g) * w;
          b += (colours_[a][2] - b) * w;
        }
        colours[v * 3] = r;
        colours[v * 3 + 1] = g;
        colours[v * 3 + 2] = b;
      }
      geometry.attributes.color.needsUpdate = true;
      stage.invalidate();
    },
    /** Take the shading off again. */
    plain() {
      for (let v = 0; v < count; v += 1) colours.set(BASE, v * 3);
      geometry.attributes.color.needsUpdate = true;
      stage.invalidate();
    },
  };
}
