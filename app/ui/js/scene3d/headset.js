// A plain headset, drawn in code: a band over the head, two cups and their cushions. It is
// this project's own drawing, sized to where assets/fit.json says the cushions and the band
// meet this head. It carries no wordmark and no logo.
import * as THREE from "../../vendor/three/build/three.module.js";

const SHELL = 0x2b3555;
const CUSHION = 0x414d75;
const BAND = 0x323d61;

const add = (a, b, s = 1) => [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s];

/** A closed strip of quads between rows of points that each go once around. */
function rowsGeometry(rows, capCentre = null) {
  const perRow = rows[0].length;
  const positions = [];
  for (const row of rows) for (const p of row) positions.push(...p);
  const index = [];
  for (let r = 0; r + 1 < rows.length; r += 1) {
    for (let i = 0; i < perRow; i += 1) {
      const a = r * perRow + i;
      const b = r * perRow + ((i + 1) % perRow);
      const c = a + perRow;
      const d = b + perRow;
      index.push(a, b, c, b, d, c);
    }
  }
  if (capCentre) {
    const centre = positions.length / 3;
    positions.push(...capCentre);
    const last = (rows.length - 1) * perRow;
    for (let i = 0; i < perRow; i += 1) index.push(last + i, last + ((i + 1) % perRow), centre);
  }
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute("position", new THREE.BufferAttribute(new Float32Array(positions), 3));
  geometry.setIndex(index);
  geometry.computeVertexNormals();
  return geometry;
}

/** One cup with its cushion, on the skin points of `ring` (each `{ p, n }`). */
function cup(ring, group) {
  const n = ring.length;
  const out = [0, 0, 0];
  const centre = [0, 0, 0];
  for (const { p, n: normal } of ring) {
    for (let k = 0; k < 3; k += 1) {
      out[k] += normal[k] / n;
      centre[k] += p[k] / n;
    }
  }
  const length = Math.hypot(...out);
  const outward = out.map((v) => v / length);
  // The cushion: a soft ring that follows the skin.
  const path = new THREE.CatmullRomCurve3(
    ring.map(({ p }) => new THREE.Vector3(...add(p, outward, 8))),
    true,
  );
  const cushion = new THREE.Mesh(
    new THREE.TubeGeometry(path, 96, 9, 10, true),
    new THREE.MeshStandardMaterial({ color: CUSHION, roughness: 0.9, metalness: 0 }),
  );
  group.add(cushion);
  // The shell: the ring's outline carried outwards and drawn in to a flat back.
  const flat = add(centre, outward, 0);
  const outline = ring.map(({ p }) => {
    // The ring's points pressed onto one plane, so that the shell is not warped by the skin.
    const d = [p[0] - flat[0], p[1] - flat[1], p[2] - flat[2]];
    const along = d[0] * outward[0] + d[1] * outward[1] + d[2] * outward[2];
    return add(d, outward, -along);
  });
  const steps = [
    [14, 1.12],
    [26, 1.14],
    [36, 1.0],
    [41, 0.72],
  ];
  const rows = steps.map(([offset, scale]) => outline.map((d) => add(add(flat, outward, offset), d, scale)));
  // Faces point outwards when the rows go round the right way for this side.
  const shellGeometry = rowsGeometry(outward[0] < 0 ? rows.map((row) => [...row].reverse()) : rows, add(flat, outward, 42));
  const shell = new THREE.Mesh(
    shellGeometry,
    new THREE.MeshStandardMaterial({ color: SHELL, roughness: 0.55, metalness: 0.15, side: THREE.DoubleSide }),
  );
  group.add(shell);
  return { top: add(add(flat, outward, 26), [0, 0, 1], 44), outward };
}

/** The band: a flat strip over the head, a little clear of the scalp, from cup to cup. */
function band(profile, origin, ends, group) {
  const lift = 9;
  const halfWidth = 15;
  const thick = 5;
  const rows = [];
  const usable = profile.filter(({ deg }) => Math.abs(deg) <= 62);
  const centres = usable.map(({ deg, r }) => {
    const a = (deg * Math.PI) / 180;
    return { c: [origin[0] + (r + lift) * Math.sin(a), origin[1], origin[2] + (r + lift) * Math.cos(a)], radial: [Math.sin(a), 0, Math.cos(a)] };
  });
  // The band runs on to the top of each cup.
  const [first, last] = ends;
  const all = [
    { c: first.top, radial: first.outward },
    ...centres,
    { c: last.top, radial: last.outward },
  ];
  const curve = new THREE.CatmullRomCurve3(all.map(({ c }) => new THREE.Vector3(...c)));
  const count = 72;
  for (let i = 0; i <= count; i += 1) {
    const t = i / count;
    const c = curve.getPoint(t).toArray();
    const at = all[Math.min(all.length - 1, Math.round(t * (all.length - 1)))];
    // Narrower where it comes down to the cups.
    const w = halfWidth * (0.55 + 0.45 * Math.sin(Math.PI * t));
    rows.push([
      add(add(c, at.radial, 0), [0, 1, 0], w),
      add(add(c, at.radial, thick), [0, 1, 0], w),
      add(add(c, at.radial, thick), [0, 1, 0], -w),
      add(add(c, at.radial, 0), [0, 1, 0], -w),
    ]);
  }
  group.add(
    new THREE.Mesh(
      rowsGeometry(rows),
      new THREE.MeshStandardMaterial({ color: BAND, roughness: 0.75, metalness: 0.05, side: THREE.DoubleSide }),
    ),
  );
}

/** Add the headset to the stage, placed by `fit` (assets/fit.json). Returns its group. */
export function createHeadset(stage, fit) {
  const group = new THREE.Group();
  const sides = [cup(fit.sides.L.ring, group), cup(fit.sides.R.ring, group)];
  band(fit.band.profile, fit.band.origin, sides, group);
  group.renderOrder = 3;
  stage.scene.add(group);
  return group;
}
