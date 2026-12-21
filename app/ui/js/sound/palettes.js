// The five palettes: what the pad is made of and which voice plays the melody.
// Shared by the page (the panel lists them) and the worklet.

/** Number of partials a pad wavetable is built from. */
export const PARTIALS = 20;

/**
 * How fast the pad's partials fall away at brightness `b` (0 to 1): partial n has its palette
 * weight times exp(-(n - 1) * rollOff(b)).
 *
 * Up to b = 0.6 this is the line 0.95 - 0.8 b of the sound the owner heard, so both kinds'
 * default tones are unchanged. Above 0.6 it falls faster, 0.47 exp(-6.5 (b - 0.6)), so that a
 * control value that raises the brightness is plainly heard in the pad by itself: the plan asks
 * for a spectral centroid at least 1.15 times higher at control 0.8 than at 0.2 with the melody
 * off, and the straight line could give no more than 1.11.
 */
export function rollOff(b) {
  return b <= 0.6 ? 0.95 - 0.8 * b : 0.47 * Math.exp(-6.5 * (b - 0.6));
}

/**
 * How far apart the voices of one pad note are, in Hz for each unit of a palette's `detune`.
 *
 * The voices are spread by a fixed number of Hz, not by cents: with warm's detune of 7 the
 * three voices sit at -0.07, 0 and +0.07 Hz (each moved by up to 0.01 Hz at random), on every
 * note. Their fundamentals then drift against each other at under 0.25 Hz, and partial n at n
 * times that, which stays under 1 Hz for every partial of any weight. A spread in cents made
 * the voices beat at rates of 2 to 40 Hz on the higher partials, which is the range the beat
 * between the ears is set in, and one ear then carried a level modulation that the binaural
 * mode must not have.
 */
export const DETUNE_HZ = 0.01;

/** Weights of partials 1 to 20, from a rule for the general partial and a list of exceptions. */
function weights(rule, listed = []) {
  const w = new Float64Array(PARTIALS);
  for (let n = 1; n <= PARTIALS; n++) w[n - 1] = rule(n);
  for (const [n, a] of listed) w[n - 1] = a;
  return w;
}

/**
 * Per palette: the pad's partial weights, the spread between its voices (`detune`, in units of
 * DETUNE_HZ), the number of
 * voices on each chord note, the depth of its slow tremolo, its level, and the melody's voice
 * and level.
 */
export const PALETTES = {
  warm: {
    partials: weights((n) => 1 / n),
    detune: 7,
    voices: 3,
    tremolo: 0,
    pad_level: 1.0,
    melody_voice: "soft",
    melody_level: 1.0,
  },
  glass: {
    partials: weights((n) => 0.06 / n, [
      [1, 1],
      [2, 0.45],
      [3, 0.12],
      [4, 0.3],
      [8, 0.18],
      [12, 0.08],
    ]),
    detune: 4,
    voices: 3,
    tremolo: 0,
    pad_level: 0.9,
    melody_voice: "bell",
    melody_level: 0.85,
  },
  organ: {
    partials: weights(() => 0, [
      [1, 1],
      [2, 0.75],
      [3, 0.45],
      [4, 0.35],
      [6, 0.18],
      [8, 0.12],
    ]),
    detune: 2.5,
    voices: 2,
    tremolo: 0.05,
    pad_level: 0.85,
    melody_voice: "piano",
    melody_level: 0.9,
  },
  bowls: {
    partials: weights((n) => 0.01 / n, [
      [1, 1],
      [2, 0.22],
      [3, 0.07],
    ]),
    detune: 3,
    voices: 2,
    tremolo: 0,
    pad_level: 0.55,
    melody_voice: "bowl",
    melody_level: 0.55,
  },
  pulse: {
    partials: weights((n) => (n % 2 ? 1 : 0.45) / n),
    detune: 9,
    voices: 3,
    tremolo: 0,
    pad_level: 0.8,
    melody_voice: "muted",
    melody_level: 1.0,
  },
};
