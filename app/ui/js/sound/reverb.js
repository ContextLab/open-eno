// The reverb's impulse response: decaying noise made from a seed, a brighter early part and a
// darker tail, different in each ear. Nothing is recorded; every sample is computed.
import { rng } from "./rng.js";

/** A two-channel response of `seconds`, after 25 ms of silence, each channel of energy 1. */
export function impulse(ctx, seconds, seed) {
  const sr = ctx.sampleRate;
  const n = Math.floor(seconds * sr);
  const before = Math.floor(0.025 * sr);
  const buffer = ctx.createBuffer(2, n + before, sr);
  const random = rng(seed);
  for (let ch = 0; ch < 2; ch++) {
    const data = buffer.getChannelData(ch);
    let bright = 0;
    let dark = 0;
    let energy = 0;
    for (let i = 0; i < n; i++) {
      const w = random() * 2 - 1;
      const t = i / sr;
      bright += (w - bright) * 0.55;
      dark += (w - dark) * 0.12;
      const early = bright * 0.6 * Math.exp((-6.9 * t) / (seconds * 0.45));
      const tail = dark * 1.6 * Math.exp((-6.9 * t) / seconds);
      const v = (early + tail) * Math.min(1, i / (0.01 * sr));
      data[i + before] = v;
      energy += v * v;
    }
    const gain = 1 / Math.sqrt(energy);
    for (let i = 0; i < data.length; i++) data[i] *= gain;
  }
  return buffer;
}
