// The background bed: white, pink or brown noise, rain (pink noise with random droplets) or
// ocean (filtered noise swelling every 7 to 12 s). A change of kind crosses from the old to the
// new over 1.5 s. Runs inside the layers worklet.

const HALF_PI = Math.PI / 2;
const KINDS = ["white", "pink", "brown", "rain", "ocean"];
const CROSS_S = 1.5;

function channelState() {
  return { pink: new Float64Array(7), brown: 0, lastPink: 0, drop: 0, dropSmooth: 0, ocean: 0 };
}

export class Bed {
  constructor(sampleRate, random) {
    this.sr = sampleRate;
    this.random = random;
    this.channels = [channelState(), channelState()];
    /** How far each kind is faded in, 0 to 1, and its amplitude at the end of the last block. */
    this.position = Object.fromEntries(KINDS.map((kind) => [kind, 0]));
    this.amplitude = Object.fromEntries(KINDS.map((kind) => [kind, 0]));
    this.started = false;
    // The kinds sounding in a block, filled in afresh each block without making anything.
    this.active = KINDS.map(() => ({ name: "", from: 0, step: 0 }));
    this.gain = null;
    this.swellPhase = 0;
    this.swellPeriod = 9;
    this.swell = 0;
    this.dropDecay = Math.exp(-1 / (0.0026 * sampleRate));
  }

  /** The swell of the ocean at `x` (0 to 1) of its period: a rise, then a fall back to zero. */
  static swellAt(x) {
    if (x < 0.4) return Math.sin((HALF_PI * x) / 0.4) ** 2;
    return Math.exp(-(x - 0.4) * 5) - Math.exp(-3) * ((x - 0.4) / 0.6);
  }

  /** Add `n` samples of the bed `kind` (or "none") to `left` and `right` at the eased `gain`. */
  render(left, right, n, kind, gain) {
    const seconds = n / this.sr;
    const gainFrom = this.gain ?? gain;
    this.gain = gain;
    // The chosen kind fades in and every other fades out; at the very start it is simply on.
    const active = this.active;
    let count = 0;
    for (let k = 0; k < KINDS.length; k++) {
      const name = KINDS[k];
      const to = name === kind ? 1 : 0;
      let x = this.position[name];
      if (!this.started) x = to;
      else if (x < to) x = Math.min(to, x + seconds / CROSS_S);
      else if (x > to) x = Math.max(to, x - seconds / CROSS_S);
      this.position[name] = x;
      const ampTo = Math.sin(HALF_PI * x);
      const ampFrom = this.started ? this.amplitude[name] : ampTo;
      this.amplitude[name] = ampTo;
      if (ampFrom > 0 || ampTo > 0) {
        const layer = active[count++];
        layer.name = name;
        layer.from = ampFrom;
        layer.step = (ampTo - ampFrom) / n;
      }
    }
    this.started = true;
    if (!count || (gainFrom <= 1e-7 && gain <= 1e-7)) return;

    const swellFrom = this.swell;
    if (this.position.ocean > 0) {
      this.swellPhase += seconds / this.swellPeriod;
      if (this.swellPhase >= 1) {
        this.swellPhase -= 1;
        this.swellPeriod = 7 + 5 * this.random();
      }
      this.swell = Bed.swellAt(this.swellPhase);
    }
    const swellStep = (this.swell - swellFrom) / n;
    const gainStep = (gain - gainFrom) / n;
    const random = this.random;
    const dropChance = 40 / this.sr;

    for (let ch = 0; ch < 2; ch++) {
      const state = this.channels[ch];
      const out = ch ? right : left;
      const b = state.pink;
      for (let i = 0; i < n; i++) {
        const w = random() * 2 - 1;
        b[0] = 0.99886 * b[0] + w * 0.0555179;
        b[1] = 0.99332 * b[1] + w * 0.0750759;
        b[2] = 0.969 * b[2] + w * 0.153852;
        b[3] = 0.8665 * b[3] + w * 0.3104856;
        b[4] = 0.55 * b[4] + w * 0.5329522;
        b[5] = -0.7616 * b[5] - w * 0.016898;
        const pink = (b[0] + b[1] + b[2] + b[3] + b[4] + b[5] + b[6] + w * 0.5362) * 0.11;
        b[6] = w * 0.115926;
        state.brown = (state.brown + 0.02 * w) / 1.02;
        let y = 0;
        for (let k = 0; k < count; k++) {
          const layer = active[k];
          const amp = layer.from + layer.step * i;
          switch (layer.name) {
            case "white":
              y += amp * w * 0.35;
              break;
            case "pink":
              y += amp * pink;
              break;
            case "brown":
              y += amp * state.brown * 3.5;
              break;
            case "rain": {
              const hiss = pink - state.lastPink * 0.6;
              if (random() < dropChance) state.drop = (0.3 + random()) * (random() < 0.5 ? 1 : -1);
              state.drop *= this.dropDecay;
              state.dropSmooth += (state.drop * w - state.dropSmooth) * 0.5;
              y += amp * (hiss * 0.7 + state.dropSmooth * 0.8);
              break;
            }
            default: {
              const swell = swellFrom + swellStep * i;
              state.ocean += (state.brown * 2.1 + pink * 0.6 - state.ocean) * (0.02 + 0.25 * swell);
              y += amp * state.ocean * (0.15 + 0.85 * swell) * 1.6;
            }
          }
        }
        state.lastPink = pink;
        out[i] += y * (gainFrom + gainStep * i);
      }
    }
  }
}
