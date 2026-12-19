// The limiter: the last thing before the volume control, and the reason no sample leaves the
// engine above CEILING.
//
// The signal is delayed by the look-ahead. For every sample coming in, the gain it would need
// to stay under the ceiling is worked out; the gain applied is never above the smallest such
// gain among the samples still inside the delay, and it moves there along a straight line as
// long as the look-ahead, so that it has arrived by the time the loud sample comes out. It
// recovers with the release time. Both channels share one gain. After that the output is
// clamped at the ceiling all the same, and a sample that is not a finite number becomes 0.
import { CEILING, LOOKAHEAD_S, RELEASE_S } from "../limits.js";

/** The limiter aims a hair under the ceiling, so that rounding never reaches the clamp. */
const AIM = CEILING * 0.9999;
/** Level messages a second. */
const POSTS_A_SECOND = 4;

class Limiter extends AudioWorkletProcessor {
  constructor() {
    super();
    const ahead = Math.max(1, Math.round(LOOKAHEAD_S * sampleRate));
    this.ahead = ahead;
    this.window = ahead + 1;
    this.delayLeft = new Float32Array(ahead);
    this.delayRight = new Float32Array(ahead);
    this.delayAt = 0;
    // The smallest needed gain among the last `window` samples: a queue whose values rise.
    this.queueValue = new Float64Array(this.window + 1);
    this.queueIndex = new Float64Array(this.window + 1);
    this.queueHead = 0;
    this.queueSize = 0;
    this.index = 0;
    this.held = 1;
    this.release = 1 - Math.exp(-1 / (RELEASE_S * sampleRate));
    // The mean of the last `window` held gains: the straight-line move.
    this.recent = new Float64Array(this.window).fill(1);
    this.recentAt = 0;

    this.blocks = 0;
    /** The level message: one object, filled in afresh each time (the port copies it). */
    this.report = {
      type: "level",
      t: 0,
      peak: 0,
      rms: 0,
      reduction_db: 0,
      most_peak: 0,
      most_reduction_db: 0,
      clamped: 0,
      not_finite: 0,
      started_frame: 0,
    };
    /** The context's frame at the first block this processor was asked for. */
    this.startedFrame = -1;
    this.postEvery = Math.max(1, Math.round(sampleRate / 128 / POSTS_A_SECOND));
    this.peak = 0;
    this.squares = 0;
    this.counted = 0;
    this.lowestGain = 1;
    this.mostPeak = 0;
    this.lowestGainEver = 1;
    this.clamped = 0;
    this.notFinite = 0;
    this.stopped = false;
    this.port.onmessage = (event) => {
      if (event.data?.type === "stop") this.stopped = true;
    };
    // The node waits for this before any sound is asked for: see `processorReady`.
    this.port.postMessage({ type: "ready" });
  }

  process(inputs, outputs) {
    if (this.stopped) return false;
    if (this.startedFrame < 0) this.startedFrame = currentFrame;
    const input = inputs[0];
    const output = outputs[0];
    const outLeft = output[0];
    const outRight = output[1] ?? output[0];
    const n = outLeft.length;
    const inLeft = input?.[0];
    const inRight = input?.[1] ?? inLeft;
    const { ahead, window, delayLeft, delayRight, queueValue, queueIndex, recent } = this;
    const capacity = window + 1;
    let recentSum = 0;
    for (let i = 0; i < window; i++) recentSum += recent[i];

    for (let i = 0; i < n; i++) {
      let l = inLeft ? inLeft[i] : 0;
      let r = inRight ? inRight[i] : 0;
      if (!Number.isFinite(l)) {
        l = 0;
        this.notFinite += 1;
      }
      if (!Number.isFinite(r)) {
        r = 0;
        this.notFinite += 1;
      }
      const size = Math.max(Math.abs(l), Math.abs(r));
      const needed = size > AIM ? AIM / size : 1;

      // Add this sample's needed gain to the queue and drop what has left the window.
      while (this.queueSize > 0) {
        const back = (this.queueHead + this.queueSize - 1) % capacity;
        if (queueValue[back] < needed) break;
        this.queueSize -= 1;
      }
      const back = (this.queueHead + this.queueSize) % capacity;
      queueValue[back] = needed;
      queueIndex[back] = this.index;
      this.queueSize += 1;
      if (queueIndex[this.queueHead] <= this.index - window) {
        this.queueHead = (this.queueHead + 1) % capacity;
        this.queueSize -= 1;
      }
      const smallest = queueValue[this.queueHead];
      this.index += 1;

      // Down at once, back up slowly; then the straight-line move over the look-ahead.
      const recovered = this.held + (1 - this.held) * this.release;
      this.held = smallest < recovered ? smallest : recovered;
      recentSum += this.held - recent[this.recentAt];
      recent[this.recentAt] = this.held;
      this.recentAt = (this.recentAt + 1) % window;
      const gain = recentSum / window;

      let yl = delayLeft[this.delayAt] * gain;
      let yr = delayRight[this.delayAt] * gain;
      delayLeft[this.delayAt] = l;
      delayRight[this.delayAt] = r;
      this.delayAt = (this.delayAt + 1) % ahead;

      if (yl > CEILING || yl < -CEILING) {
        yl = yl > 0 ? CEILING : -CEILING;
        this.clamped += 1;
      }
      if (yr > CEILING || yr < -CEILING) {
        yr = yr > 0 ? CEILING : -CEILING;
        this.clamped += 1;
      }
      outLeft[i] = yl;
      outRight[i] = yr;

      const top = Math.max(Math.abs(yl), Math.abs(yr));
      if (top > this.peak) this.peak = top;
      this.squares += yl * yl + yr * yr;
      if (gain < this.lowestGain) this.lowestGain = gain;
    }
    this.counted += 2 * n;

    this.blocks += 1;
    if (this.blocks % this.postEvery === 0) {
      this.mostPeak = Math.max(this.mostPeak, this.peak);
      this.lowestGainEver = Math.min(this.lowestGainEver, this.lowestGain);
      // One object, filled in afresh: the port copies it when it is posted.
      const report = this.report;
      report.t = (currentFrame + n) / sampleRate;
      // Of the output since the last message.
      report.peak = this.peak;
      report.rms = Math.sqrt(this.squares / this.counted);
      report.reduction_db = -20 * Math.log10(this.lowestGain);
      // Since the start.
      report.most_peak = this.mostPeak;
      report.most_reduction_db = -20 * Math.log10(this.lowestGainEver);
      report.clamped = this.clamped;
      report.not_finite = this.notFinite;
      report.started_frame = this.startedFrame;
      this.port.postMessage(report);
      this.peak = 0;
      this.squares = 0;
      this.counted = 0;
      this.lowestGain = 1;
    }
    return true;
  }
}

registerProcessor("eno-limiter", Limiter);
