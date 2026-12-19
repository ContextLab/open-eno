// The colour ramp of the brain view: from a smaller share to a larger one.

const STOPS = [
  [0x4a, 0x6f, 0xe0],
  [0x3e, 0xd6, 0xc8],
  [0xf2, 0xb3, 0x3d],
];

/** The share at which the ramp ends: a band holding six tenths of an area's power, or more. */
export const FULL_SHARE = 0.6;

/** A share (0 to 1) as a place on the ramp (0 to 1). */
export const shareOnRamp = (share) => Math.max(0, Math.min(1, share / FULL_SHARE));

/** The ramp's colour at `v` (0 to 1) as `[r, g, b]` in whole numbers from 0 to 255. */
export function rampColour(v) {
  const x = Math.max(0, Math.min(1, Number.isFinite(v) ? v : 0)) * (STOPS.length - 1);
  const i = Math.min(STOPS.length - 2, Math.floor(x));
  const f = x - i;
  return STOPS[i].map((c, k) => Math.round(c + (STOPS[i + 1][k] - c) * f));
}

/** The ramp as a CSS gradient, for the legend. */
export const rampCss = () => `linear-gradient(to right, ${STOPS.map((c) => `rgb(${c.join(", ")})`).join(", ")})`;
