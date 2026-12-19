// The soft pulse: on each beat a low thump at half the pedal frequency, falling in pitch over
// 30 ms and in level over 180 ms; between beats a short brush of noise. Runs inside the layers
// worklet.

const TAU = 2 * Math.PI;
/** How long a thump and a brush are kept, in seconds; each ends in a short taper to zero. */
const THUMP_S = 1.2;
const BRUSH_S = 0.5;
const TAPER_S = 0.05;
const RISE_S = 0.004;
/** Hits in the pool. */
const MOST_HITS = 16;

export class Pulse {
  constructor(sampleRate, random) {
    this.sr = sampleRate;
    this.random = random;
    // A fixed pool: the hits in use in the first `hitCount` places, then the spare ones. A
    // thump lasts 1.2 s and the fastest beat comes every 0.5 s, so about five sound at once;
    // were all 16 in use, a new hit would be left out.
    this.hits = [];
    for (let i = 0; i < MOST_HITS; i++) this.hits.push({ age: 0, onBeat: false, phase: 0, hz: 0, before: 0 });
    this.hitCount = 0;
    /** Hits started, hits left out because the pool was full, and the most in use at once. */
    this.started = 0;
    this.skipped = 0;
    this.most = 0;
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
      if (this.hitCount >= MOST_HITS) {
        this.skipped += 1;
        continue;
      }
      const hit = this.hits[this.hitCount];
      hit.age = -offset;
      hit.onBeat = onBeat;
      hit.phase = 0;
      hit.hz = f0 / 2;
      hit.before = 0;
      this.hitCount += 1;
      this.started += 1;
      if (this.hitCount > this.most) this.most = this.hitCount;
    }
  }

  /** Add `n` samples to `left` and `right`; `gain` is the eased level of the pulse. */
  render(left, right, n, gain) {
    const from = this.gain ?? gain;
    this.gain = gain;
    if (!this.hitCount) return;
    const sr = this.sr;
    const gainStep = (gain - from) / n;
    for (let h = 0; h < this.hitCount; h++) {
      const hit = this.hits[h];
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
    // A hit that has ended goes back among the spare ones: the two change places.
    const hits = this.hits;
    let kept = 0;
    for (let i = 0; i < this.hitCount; i++) {
      const hit = hits[i];
      if (hit.age < (hit.onBeat ? THUMP_S : BRUSH_S) * sr) {
        hits[i] = hits[kept];
        hits[kept] = hit;
        kept += 1;
      }
    }
    this.hitCount = kept;
  }
}
