// The pedal tone and the beat between the ears: a sine at the pedal with a quarter-level second
// harmonic. Binaural: the right ear's tone is higher by the beat frequency. Isochronic: both
// ears carry one frequency and the level dips at the beat frequency. Runs inside the layers
// worklet.

const TAU = 2 * Math.PI;
/** How far the level dips in isochronic mode. */
const DIP = 0.85;
/** A slow rise and fall of the tone's level: its period in seconds and its depth. */
const BREATH_S = 13;
const BREATH_DEPTH = 0.12;

export class Pedal {
  constructor(sampleRate) {
    this.sr = sampleRate;
    this.left = 0;
    this.right = 0;
    this.dipPhase = 0;
    this.breath = 0;
    this.gain = null;
    this.depth = null;
  }

  /**
   * Add `n` samples of the tone to `left` and `right`. `p` holds the eased properties: `f0`
   * (Hz), `beat` (Hz), `bin` and `iso` (0 to 1, how far each mode is on) and `pedal_gain`.
   */
  render(left, right, n, p) {
    this.breath += n / this.sr / BREATH_S;
    const gainTo = p.pedal_gain * (1 + BREATH_DEPTH * Math.sin(TAU * this.breath));
    const depthTo = DIP * p.iso;
    let gain = this.gain ?? gainTo;
    let depth = this.depth ?? depthTo;
    const gainStep = (gainTo - gain) / n;
    const depthStep = (depthTo - depth) / n;
    const stepL = p.f0 / this.sr;
    const stepR = (p.f0 + p.beat * p.bin) / this.sr;
    const stepDip = p.beat / this.sr;
    let phL = this.left;
    let phR = this.right;
    let phDip = this.dipPhase;
    for (let i = 0; i < n; i++) {
      const g = gain * (1 - depth * (0.5 - 0.5 * Math.cos(TAU * phDip)));
      left[i] += g * (Math.sin(TAU * phL) + 0.25 * Math.sin(2 * TAU * phL));
      // The harmonic is the same in both ears, at twice the pedal. Shifted with the right ear's
      // tone it would sit a few Hz from the pad's notes an octave above the pedal and beat with
      // them inside that ear, at the very rate the two ears are meant to differ by.
      right[i] += g * (Math.sin(TAU * phR) + 0.25 * Math.sin(2 * TAU * phL));
      gain += gainStep;
      depth += depthStep;
      phL += stepL;
      phR += stepR;
      phDip += stepDip;
      if (phL >= 1) phL -= 1;
      if (phR >= 1) phR -= 1;
      if (phDip >= 1) phDip -= 1;
    }
    this.left = phL;
    this.right = phR;
    this.dipPhase = phDip;
    this.gain = gainTo;
    this.depth = depthTo;
  }
}
