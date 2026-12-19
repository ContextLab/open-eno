// Self-test only: drives the melody or the pulse of the sound engine harder than any settings
// allow, so that their pools of notes and hits fill. The classes are the engine's own; only the
// caller is different.
import { rng } from "../sound/rng.js";
import { Melody } from "../sound/worklet/melody.js";
import { Pulse } from "../sound/worklet/pulse.js";

/** Notes of a D lydian scale, low to high and back, so that the notes differ. */
const MIDI = [62, 64, 66, 69, 71, 74, 76, 78, 81, 78, 76, 74, 71, 69, 66, 64];
/** For the pulse: 2400 beats a minute, twenty times the most the settings allow. */
const FAST = { tempo: 2400, pulse: "soft" };

class PoolDriver extends AudioWorkletProcessor {
  constructor(options) {
    super();
    this.port.postMessage({ type: "ready" });
    const given = options?.processorOptions ?? {};
    this.what = given.what === "pulse" ? "pulse" : "melody";
    this.melody = new Melody(sampleRate, rng(11));
    this.pulse = new Pulse(sampleRate, rng(12));
    // The melody: one bowl note (18 s long) every `every_s`, and at `burst_at_s` `burst` notes in
    // one block.
    this.every = Math.round((given.every_s ?? 0.25) * sampleRate);
    this.burstAt = Math.round((given.burst_at_s ?? 9) * sampleRate);
    this.burst = given.burst ?? 12;
    this.next = this.every;
    this.asked = 0;
    this.mostInUse = 0;
    this.blocks = 0;
    this.postEvery = Math.max(1, Math.round(sampleRate / 128 / 4));
    this.report = { type: "pool", t: 0, asked: 0, started: 0, skipped: 0, most: 0, in_use: 0 };
  }

  note(offset) {
    const pan = (this.asked % 5) * 0.3 - 0.6;
    this.melody.start(MIDI[this.asked % MIDI.length], 0.8, pan, 0.6, "bowls", offset);
    this.asked += 1;
    if (this.melody.noteCount > this.mostInUse) this.mostInUse = this.melody.noteCount;
  }

  process(inputs, outputs) {
    const left = outputs[0][0];
    const right = outputs[0][1] ?? left;
    const n = left.length;
    if (this.what === "melody") {
      while (this.next < currentFrame + n) {
        this.note(Math.max(0, this.next - currentFrame));
        this.next += this.every;
      }
      if (this.burstAt >= currentFrame && this.burstAt < currentFrame + n) {
        for (let i = 0; i < this.burst; i++) this.note(this.burstAt - currentFrame);
      }
      this.melody.render(left, right, n);
    } else {
      this.pulse.schedule(currentFrame, n, FAST, 110);
      this.pulse.render(left, right, n, 0.5);
    }
    this.blocks += 1;
    if (this.blocks % this.postEvery === 0) {
      const report = this.report;
      report.t = (currentFrame + n) / sampleRate;
      if (this.what === "melody") {
        report.asked = this.asked;
        report.started = this.melody.started;
        report.skipped = this.melody.skipped;
        report.most = this.melody.most;
        report.in_use = this.mostInUse;
      } else {
        report.asked = this.pulse.started + this.pulse.skipped;
        report.started = this.pulse.started;
        report.skipped = this.pulse.skipped;
        report.most = this.pulse.most;
        report.in_use = this.pulse.most;
      }
      this.port.postMessage(report);
    }
    return true;
  }
}

registerProcessor("selftest-pool-driver", PoolDriver);
