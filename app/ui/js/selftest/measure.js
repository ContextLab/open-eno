// Measurements on rendered sound. Every function takes samples (a Float32Array) and, where it
// matters, the sample rate. Nothing here knows about the engine: each is checked on signals
// whose answer is known (checks-measure.js).

const TAU = 2 * Math.PI;

/** Largest absolute sample and root mean square. */
export function stats(x) {
  let peak = 0;
  let sum = 0;
  for (let i = 0; i < x.length; i++) {
    const v = x[i];
    const a = v < 0 ? -v : v;
    if (a > peak) peak = a;
    sum += v * v;
  }
  return { peak, rms: x.length ? Math.sqrt(sum / x.length) : 0 };
}

/** A level as decibels; silence is -240. */
export const db = (v) => 20 * Math.log10(Math.max(v, 1e-12));

function hann(n) {
  const w = new Float64Array(n);
  for (let i = 0; i < n; i++) w[i] = 0.5 - 0.5 * Math.cos((TAU * i) / (n - 1));
  return w;
}

/** Magnitude of the transform of `xw` (already windowed) at `hz`. */
function magnitudeAt(xw, sr, hz) {
  const w = (TAU * hz) / sr;
  const cw = Math.cos(w);
  const sw = Math.sin(w);
  let c = 1;
  let s = 0;
  let re = 0;
  let im = 0;
  for (let i = 0; i < xw.length; i++) {
    const v = xw[i];
    re += v * c;
    im -= v * s;
    const next = c * cw - s * sw;
    s = c * sw + s * cw;
    c = next;
  }
  return Math.hypot(re, im);
}

/**
 * The frequency between `lo` and `hi` with the largest Hann-windowed transform magnitude:
 * searched every 0.1 Hz, then every 0.005 Hz around the best.
 */
export function peakHz(x, sr, lo, hi) {
  const w = hann(x.length);
  const xw = new Float64Array(x.length);
  for (let i = 0; i < x.length; i++) xw[i] = x[i] * w[i];
  let best = lo;
  let most = -1;
  for (let f = lo; f <= hi + 1e-9; f += 0.1) {
    const m = magnitudeAt(xw, sr, f);
    if (m > most) {
      most = m;
      best = f;
    }
  }
  let fine = best;
  for (let f = best - 0.15; f <= best + 0.15 + 1e-9; f += 0.005) {
    const m = magnitudeAt(xw, sr, f);
    if (m > most) {
      most = m;
      fine = f;
    }
  }
  return fine;
}

const FFT_SIZE = 16384;

/** In-place radix-2 transform of `re`, `im` (a power of two long). */
function fft(re, im) {
  const n = re.length;
  for (let i = 1, j = 0; i < n; i++) {
    let bit = n >> 1;
    for (; j & bit; bit >>= 1) j ^= bit;
    j ^= bit;
    if (i < j) {
      const tr = re[i];
      re[i] = re[j];
      re[j] = tr;
      const ti = im[i];
      im[i] = im[j];
      im[j] = ti;
    }
  }
  for (let len = 2; len <= n; len <<= 1) {
    const half = len >> 1;
    const angle = -TAU / len;
    const wr = Math.cos(angle);
    const wi = Math.sin(angle);
    for (let i = 0; i < n; i += len) {
      let cr = 1;
      let ci = 0;
      for (let j = 0; j < half; j++) {
        const a = i + j;
        const b = a + half;
        const vr = re[b] * cr - im[b] * ci;
        const vi = re[b] * ci + im[b] * cr;
        re[b] = re[a] - vr;
        im[b] = im[a] - vi;
        re[a] += vr;
        im[a] += vi;
        const t = cr * wr - ci * wi;
        ci = cr * wi + ci * wr;
        cr = t;
      }
    }
  }
}

const spectra = new WeakMap();
let window16k = null;

/**
 * Power in each frequency bin, averaged over Hann-windowed 16384-point transforms at half
 * overlap, scaled so that the bins of a sine of amplitude A add up to A²/2. A signal shorter
 * than one transform is padded with zeros. The result is kept for the same array.
 */
function spectrum(x, sr) {
  const cached = spectra.get(x);
  if (cached && cached.sr === sr) return cached;
  const n = FFT_SIZE;
  window16k ??= hann(n);
  const w = window16k;
  let w2 = 0;
  for (let i = 0; i < n; i++) w2 += w[i] * w[i];
  const power = new Float64Array(n / 2 + 1);
  const re = new Float64Array(n);
  const im = new Float64Array(n);
  let frames = 0;
  for (let start = 0; start === 0 || start + n <= x.length; start += n / 2) {
    for (let i = 0; i < n; i++) {
      re[i] = start + i < x.length ? x[start + i] * w[i] : 0;
      im[i] = 0;
    }
    fft(re, im);
    for (let k = 0; k <= n / 2; k++) power[k] += re[k] * re[k] + im[k] * im[k];
    frames += 1;
  }
  for (let k = 0; k <= n / 2; k++) {
    power[k] *= (k === 0 || k === n / 2 ? 1 : 2) / (frames * n * w2);
  }
  const result = { sr, power, hzPerBin: sr / n };
  spectra.set(x, result);
  return result;
}

/**
 * Power between two frequencies, in dB (0 dB is a mean square of 1). When no bin's centre lies
 * between them, the bin nearest their middle is used.
 */
export function bandDb(x, sr, lo, hi) {
  const { power, hzPerBin } = spectrum(x, sr);
  const first = Math.max(0, Math.ceil(lo / hzPerBin - 1e-9));
  const last = Math.min(power.length - 1, Math.floor(hi / hzPerBin + 1e-9));
  let sum = 0;
  if (first > last) {
    sum = power[Math.min(power.length - 1, Math.max(0, Math.round((lo + hi) / 2 / hzPerBin)))];
  } else {
    for (let k = first; k <= last; k++) sum += power[k];
  }
  return 10 * Math.log10(Math.max(sum, 1e-30));
}

/** The power-weighted mean frequency. */
export function centroidHz(x, sr) {
  const { power, hzPerBin } = spectrum(x, sr);
  let total = 0;
  let weighted = 0;
  for (let k = 1; k < power.length; k++) {
    total += power[k];
    weighted += k * hzPerBin * power[k];
  }
  return total > 0 ? weighted / total : 0;
}

/** The share of the power that lies above `hz`, 0 to 1. */
export function shareAbove(x, sr, hz) {
  const { power, hzPerBin } = spectrum(x, sr);
  let total = 0;
  let above = 0;
  for (let k = 1; k < power.length; k++) {
    total += power[k];
    if (k * hzPerBin > hz) above += power[k];
  }
  return total > 0 ? above / total : 0;
}

/** Mean absolute value in bins of 2 ms; returns the bins and how many there are a second. */
function envelope(x, sr) {
  const hop = Math.round(sr * 0.002);
  const n = Math.floor(x.length / hop);
  const env = new Float64Array(n);
  for (let i = 0; i < n; i++) {
    let sum = 0;
    for (let j = 0; j < hop; j++) sum += Math.abs(x[i * hop + j]);
    env[i] = sum / hop;
  }
  return { env, rate: sr / hop };
}

function removeMean(v) {
  let mean = 0;
  for (let i = 0; i < v.length; i++) mean += v[i];
  mean /= v.length || 1;
  for (let i = 0; i < v.length; i++) v[i] -= mean;
}

/**
 * How far the level's modulation at `hz` stands above the modulation near it: the envelope's
 * transform magnitude at `hz` over the mean of the magnitudes at `hz` ± 1.5, 2.2 and 3, in dB.
 */
export function envelopeDb(x, sr, hz) {
  const { env, rate } = envelope(x, sr);
  removeMean(env);
  const w = hann(env.length);
  for (let i = 0; i < env.length; i++) env[i] *= w[i];
  const at = magnitudeAt(env, rate, hz);
  let near = 0;
  const offsets = [-3, -2.2, -1.5, 1.5, 2.2, 3];
  for (const d of offsets) near += magnitudeAt(env, rate, hz + d);
  return 20 * Math.log10(Math.max(at, 1e-30) / Math.max(near / offsets.length, 1e-30));
}

/** A second-order Butterworth low-pass at `hz`, run twice. */
function lowPass(x, sr, hz) {
  const k = Math.tan((Math.PI * hz) / sr);
  const norm = 1 / (1 + Math.SQRT2 * k + k * k);
  const b0 = k * k * norm;
  const b1 = 2 * b0;
  const a1 = 2 * (k * k - 1) * norm;
  const a2 = (1 - Math.SQRT2 * k + k * k) * norm;
  let y = Float64Array.from(x);
  for (let pass = 0; pass < 2; pass++) {
    const out = new Float64Array(y.length);
    let x1 = 0;
    let x2 = 0;
    let y1 = 0;
    let y2 = 0;
    for (let i = 0; i < y.length; i++) {
      const v = b0 * y[i] + b1 * x1 + b0 * x2 - a1 * y1 - a2 * y2;
      x2 = x1;
      x1 = y[i];
      y2 = y1;
      y1 = v;
      out[i] = v;
    }
    y = out;
  }
  return y;
}

/**
 * The time between repeating low thumps: the lag, between `lo_s` and `hi_s`, at which the
 * envelope of the sound below 90 Hz is most like itself. The lag is refined between envelope
 * bins by fitting a parabola through the largest value and its neighbours.
 */
export function beatLagS(x, sr, lo_s, hi_s) {
  const { env, rate } = envelope(lowPass(x, sr, 90), sr);
  removeMean(env);
  const n = env.length;
  const first = Math.max(1, Math.round(lo_s * rate));
  const last = Math.min(n - 2, Math.round(hi_s * rate));
  const at = (lag) => {
    let sum = 0;
    for (let i = 0; i + lag < n; i++) sum += env[i] * env[i + lag];
    return sum / n;
  };
  let best = first;
  let most = -Infinity;
  for (let lag = first; lag <= last; lag++) {
    const v = at(lag);
    if (v > most) {
      most = v;
      best = lag;
    }
  }
  const before = at(best - 1);
  const after = at(best + 1);
  const curve = before - 2 * most + after;
  const shift = curve < 0 ? (0.5 * (before - after)) / curve : 0;
  return (best + Math.max(-0.5, Math.min(0.5, shift))) / rate;
}

/**
 * How rough the sound is at the moment `at_s` against the sound around it.
 *
 * e[i] = x[i] - 2 x[i-1] + x[i-2] is near zero for a smooth sound and large at a step. A is the
 * largest |e| from 2 samples before `at_s` to 130 after (a change takes effect at the edge of a
 * 128-sample block). B is the larger of the largest |e| in the half second ending 3 samples
 * before `at_s` and in the half second starting 50 ms after it. The result is A / B.
 */
export function clickRatio(x, sr, at_s) {
  const at = Math.round(at_s * sr);
  const largest = (from, to) => {
    let most = 0;
    for (let i = Math.max(2, from); i <= Math.min(x.length - 1, to); i++) {
      const e = Math.abs(x[i] - 2 * x[i - 1] + x[i - 2]);
      if (e > most) most = e;
    }
    return most;
  };
  const half = Math.round(0.5 * sr);
  const a = largest(at - 2, at + 130);
  const before = largest(at - 3 - half + 1, at - 3);
  const afterStart = at + Math.round(0.05 * sr);
  const after = largest(afterStart, afterStart + half - 1);
  return a / Math.max(before, after, 1e-9);
}
