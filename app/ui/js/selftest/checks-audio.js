// Checks that generated audio works in this web view: an AudioWorklet rendered offline and
// measured, the same worklet loaded from a Blob URL, and what a live context does with no click.
import { processorReady } from "../sound/loader.js";
import { expect, register } from "./run.js";

const SAMPLE_RATE = 48000;
const SECONDS = 4;
const MODULE = "js/selftest/probe-worklet.js";

/** Render the probe tones offline from the worklet module at `url`. */
async function render(url) {
  const ctx = new OfflineAudioContext(2, SAMPLE_RATE * SECONDS, SAMPLE_RATE);
  await ctx.audioWorklet.addModule(url);
  const node = new AudioWorkletNode(ctx, "probe-tones", { numberOfOutputs: 1, outputChannelCount: [2] });
  node.connect(ctx.destination);
  await processorReady(node);
  return ctx.startRendering();
}

/** Level and frequency of one channel; frequency from its upward zero crossings. */
function measure(samples, sampleRate) {
  let sum = 0;
  let peak = 0;
  let first = null;
  let last = null;
  let crossings = 0;
  for (let i = 0; i < samples.length; i++) {
    const v = samples[i];
    sum += v * v;
    peak = Math.max(peak, Math.abs(v));
    if (i > 0 && samples[i - 1] < 0 && v >= 0) {
      // Where the line between the two samples crosses zero.
      const at = i - 1 + samples[i - 1] / (samples[i - 1] - v);
      if (first === null) first = at;
      last = at;
      crossings += 1;
    }
  }
  const hz = crossings > 1 ? ((crossings - 1) * sampleRate) / (last - first) : 0;
  const round = (x, digits) => Math.round(x * 10 ** digits) / 10 ** digits;
  return { rms: round(Math.sqrt(sum / samples.length), 5), peak: round(peak, 5), hz: round(hz, 3) };
}

register("worklet_offline_render", async () => {
  const buffer = await render(MODULE);
  const info = {
    sample_rate: buffer.sampleRate,
    seconds: buffer.length / buffer.sampleRate,
    left: measure(buffer.getChannelData(0), buffer.sampleRate),
    right: measure(buffer.getChannelData(1), buffer.sampleRate),
  };
  expect(info.left.rms > 0.01 && info.right.rms > 0.01, "the render is silent", info);
  return info;
});

register("worklet_from_blob", async () => {
  const text = await (await fetch(MODULE)).text();
  const url = URL.createObjectURL(new Blob([text], { type: "text/javascript" }));
  try {
    const buffer = await render(url);
    const info = { left: measure(buffer.getChannelData(0), buffer.sampleRate) };
    expect(info.left.rms > 0.01, "the render from a Blob URL is silent", info);
    return info;
  } finally {
    URL.revokeObjectURL(url);
  }
});

// Always passes: it records whether sound can start before the user has clicked anything.
register("live_context_without_gesture", async () => {
  const ctx = new AudioContext();
  const info = { state_before: ctx.state, sample_rate: ctx.sampleRate, base_latency: ctx.baseLatency ?? null };
  await Promise.race([ctx.resume(), new Promise((done) => setTimeout(done, 2000))]);
  info.state_after_resume = ctx.state;
  await ctx.close();
  return info;
});
