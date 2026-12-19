// The soft pulse: on each beat a low thump at half the pedal frequency, falling in pitch over
// 30 ms and in level over 180 ms; between beats a short brush of noise. Runs inside the layers
// worklet.

const TAU = 2 * Math.PI;
/** How long a thump and a brush are kept, in seconds; each ends in a short taper to zero. */
const THUMP_S = 1.2;
const BRUSH_S = 0.5;
const TAPER_S = 0.05;
const RISE_S = 0.004;

export class Pulse {
  constructor(sampleRate, random) {
    this.sr = sampleRate;
    this.random = random;
    this.hits = [];
    // Hits that have ended, kept to be used again: a beat makes no new object.
    this.spare = [];
    for (let i = 0; i < 16; i++) this.spare.push({ age: 0, onBeat: false, phase: 0, hz: 0, before: 0 });
    this.nextHalf = 0.25 * sampleRate;
    this.halves = 0;
    this.gain = null;
  }

  /** Start the thumps and brushes that fall in the block of `n` samples beginning at `frame`. */
  schedule(frame, n, settings, f0) {
    const half = (30 / settings.tempo) * this.sr;
    while (this.nextHalf < frame + n) {
      const offset = Math.max(0, Math.floor(this.nextHalf - frame));
      const onBeat = this.halves % 2 === 0;
      this.nextHalf += half;
      this.halves += 1;
      if (settings.pulse !== "soft") continue;
      const hit = this.spare.pop() ?? { age: 0, onBeat: false, phase: 0, hz: 0, before: 0 };
      hit.age = -offset;
      hit.onBeat = onBeat;
      hit.phase = 0;
      hit.hz = f0 / 2;
      hit.before = 0;
      this.hits.push(hit);
    }
  }

  release(hit) {
    this.spare.push(hit);
  }

  /** Add `n` samples to `left` and `right`; `gain` is the eased level of the pulse. */
  render(left, right, n, gain) {
    const from = this.gain ?? gain;
    this.gain = gain;
    if (!this.hits.length) return;
    const sr = this.sr;
    const gainStep = (gain - from) / n;
    for (const hit of this.hits) {
      const life = hit.onBeat ? THUMP_S : BRUSH_S;
      let g = from;
      for (let i = 0; i < n; i++, g += gainStep) {
        const age = hit.age + i;
        if (age < 0) continue;
        const a = age / sr;
        if (a >= life) break;
        const shape = Math.min(1, a / RISE_S) * Math.min(1, (life - a) / TAPER_S);
        let y;
        if (hit.onBeat) {
          hit.phase += (hit.hz * (1 + 0.6 * Math.exp(-a / 0.03))) / sr;
          if (hit.phase >= 1) hit.phase -= 1;
          y = Math.sin(TAU * hit.phase) * Math.exp(-a / 0.18);
        } else {
          const w = this.random() * 2 - 1;
          y = (w - hit.before) * 0.35 * Math.exp(-a / 0.05);
          hit.before = w;
        }
        y *= shape * g;
        left[i] += y;
        right[i] += y;
      }
      hit.age += n;
    }
    // A hit that has ended goes back to the spares, in place.
    const hits = this.hits;
    let kept = 0;
    for (let i = 0; i < hits.length; i++) {
      const hit = hits[i];
      if (hit.age < (hit.onBeat ? THUMP_S : BRUSH_S) * sr) hits[kept++] = hit;
      else this.release(hit);
    }
    hits.length = kept;
  }
}
