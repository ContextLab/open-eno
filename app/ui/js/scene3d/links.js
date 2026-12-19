// The six links between sensors, drawn as bundles of thin strands that stay inside the
// brain. A link is measured between two sensors; it is drawn between the two areas those
// sensors stand for in the view.

/** The sensors of each pair, in the order of the `links` of a per-second line. */
export const LINK_PAIRS = [
  ["A2", "A1"],
  ["A2", "C4"],
  ["A2", "C3"],
  ["A1", "C4"],
  ["A1", "C3"],
  ["C4", "C3"],
];

/** The pair of area ids each link is drawn between, by the `sensor` of the areas given. */
export function linkEnds(areas) {
  const bySensor = Object.fromEntries(areas.filter((a) => a.sensor).map((a) => [a.sensor, a.id]));
  return LINK_PAIRS.map(([a, b]) => [bySensor[a], bySensor[b]]);
}

/** The same for the areas the app ships with (the middle area has no sensor and is in none). */
export const LINK_ENDS = [
  ["right_lower", "left_lower"],
  ["right_lower", "right_upper"],
  ["right_lower", "left_upper"],
  ["left_lower", "right_upper"],
  ["left_lower", "left_upper"],
  ["right_upper", "left_upper"],
];

const STRANDS = 16;
const PER_STRAND = 25;
const CENTRE = [0, -18, 8];
const BENDS = [0, 6, 12, 18, 24, 30, 36, 42, 50];

const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const add = (a, b, s = 1) => [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const unit = (a) => {
  const n = Math.hypot(...a) || 1;
  return [a[0] / n, a[1] / n, a[2] / n];
};
/** `a` without its part along the unit vector `along`. */
const across = (a, along) => add(a, along, -dot(a, along));

const bezier = (from, control, to, t) => {
  const u = 1 - t;
  return [0, 1, 2].map((k) => u * u * from[k] + 2 * u * t * control[k] + t * t * to[k]);
};

/** A number from 0 to 1 that depends only on `n`, so that a bundle is the same each time. */
const scatter = (n) => {
  const x = Math.sin(n * 127.1 + 311.7) * 43758.5453;
  return x - Math.floor(x);
};

/**
 * A bundle of strands from `from` to `to` inside `brain` (which gives `inside(point, room)`).
 * The centre line is the least bent of a set of bends that stays inside; the bundle is
 * narrowed until at most 3 in 100 of its points are outside, and those are moved onto the
 * centre line. Returns the points (`strands` runs of `per` points, three numbers each), the
 * number that were outside before they were moved, and the bend chosen in millimetres.
 */
export function fibres(from, to, brain) {
  const along = unit(sub(to, from));
  const middle = add(from, sub(to, from), 0.5);
  // Directions to bend in: towards the middle of the brain first, then the others.
  const inward = unit(across(sub(CENTRE, middle), along));
  const side = unit(cross(along, inward));
  const directions = [inward, side, [-side[0], -side[1], -side[2]], [-inward[0], -inward[1], -inward[2]]];
  const samples = 41;
  const outsideOf = (control) => {
    let outside = 0;
    for (let i = 0; i < samples; i += 1) {
      const t = i / (samples - 1);
      // Room is asked for away from the two ends, which sit close under the surface.
      const room = t > 0.1 && t < 0.9 ? 3 : 0;
      if (!brain.inside(bezier(from, control, to, t), room)) outside += 1;
    }
    return outside;
  };
  let best = null;
  search: for (const bend of BENDS) {
    for (const direction of bend === 0 ? [inward] : directions) {
      // The control point of a curve whose middle lies `bend` from the straight line.
      const control = add(middle, direction, bend * 2);
      const outside = outsideOf(control);
      if (!best || outside < best.outside) best = { control, outside, bend };
      if (outside === 0) break search;
    }
  }
  const centreLine = (t) => bezier(from, best.control, to, t);
  const u = inward;
  const v = side;
  const build = (radius) => {
    const points = new Float32Array(STRANDS * PER_STRAND * 3);
    const out = [];
    for (let s = 0; s < STRANDS; s += 1) {
      const angle = (s / STRANDS) * Math.PI * 2 + scatter(s) * 0.8;
      const reach = radius * (0.35 + 0.65 * scatter(s + 40));
      const wave = scatter(s + 80) * Math.PI * 2;
      for (let i = 0; i < PER_STRAND; i += 1) {
        const t = i / (PER_STRAND - 1);
        const c = centreLine(t);
        // Strands meet at both ends and spread in between, each with a slight wave of its own.
        const spread = Math.sin(Math.PI * t) ** 0.8 * reach * (1 + 0.18 * Math.sin(t * 9 + wave));
        const a = angle + 0.9 * Math.sin(t * 3 + wave);
        const p = add(add(c, u, Math.cos(a) * spread), v, Math.sin(a) * spread);
        const at = (s * PER_STRAND + i) * 3;
        if (!brain.inside(p, 0)) {
          out.push(at);
          // The centre line may itself be outside here; the count says so.
        }
        points.set(p, at);
        if (out[out.length - 1] === at) points.set(c, at);
      }
    }
    return { points, outside: out.length };
  };
  let radius = 5;
  let bundle = build(radius);
  while (bundle.outside / (STRANDS * PER_STRAND) > 0.03 && radius > 0.4) {
    radius *= 0.7;
    bundle = build(radius);
  }
  return { points: bundle.points, strands: STRANDS, per: PER_STRAND, outside: bundle.outside, bend: best.bend, centre_outside: best.outside, radius };
}
