// The measuring functions on signals whose answer is known, and whether a worklet module may
// import another module in this web view.
import { beatLagS, centroidHz, clickRatio, envelopeDb, peakHz, stats } from "./measure.js";
import { processorReady } from "../sound/loader.js";
import { expect, register } from "./run.js";

const SR = 48000;
const SECONDS = 4;
const TAU = 2 * Math.PI;

/** 4 s of `fn(t, i)` at 48000 Hz. */
function signal(fn) {
  const x = new Float32Array(SR * SECONDS);
  for (let i = 0; i < x.length; i++) x[i] = fn(i / SR, i);
  return x;
}

register("measure_known_signals", async () => {
  const sine = signal((t) => 0.25 * Math.sin(TAU * 220 * t));
  const twoTone = signal((t) => 0.2 * Math.sin(TAU * 200 * t) + 0.2 * Math.sin(TAU * 600 * t));
  // The level dips by half ten times a second.
  const tremolo = signal((t) => 0.25 * (1 - 0.5 * (0.5 - 0.5 * Math.cos(TAU * 10 * t))) * Math.sin(TAU * 300 * t));
  // 20 ms bursts of a 60 Hz sine every 0.714 s.
  const pulses = signal((t) => {
    const since = t % 0.714;
    return since < 0.02 ? 0.5 * Math.sin(TAU * 60 * since) : 0;
  });
  const cut = 2 * SR;
  const step = signal((t, i) => (i < cut ? 0.25 * Math.cos(TAU * 220 * t) : 0));
  const fadeSamples = 0.05 * SR;
  const faded = signal((t, i) => {
    const gain = i < cut ? 1 : Math.max(0, 1 - (i - cut) / fadeSamples);
    return 0.25 * gain * Math.cos(TAU * 220 * t);
  });
  const info = {
    sine_hz: peakHz(sine, SR, 200, 240),
    sine_rms: stats(sine).rms,
    sine_peak: stats(sine).peak,
    two_tone_centroid_hz: centroidHz(twoTone, SR),
    tremolo_10hz_db: envelopeDb(tremolo, SR, 10),
    tremolo_at_7hz_db: envelopeDb(tremolo, SR, 7),
    pulses_lag_s: beatLagS(pulses, SR, 0.3, 1.2),
    planted_step_click_ratio: clickRatio(step, SR, 2.0),
    faded_step_click_ratio: clickRatio(faded, SR, 2.0),
    smooth_sine_click_ratio: clickRatio(sine, SR, 2.0),
  };
  expect(Object.values(info).every(Number.isFinite), "a measurement is not a number", info);
  return info;
});

register("worklet_import", async () => {
  const ctx = new OfflineAudioContext(1, 1024, SR);
  await ctx.audioWorklet.addModule("js/selftest/import-probe-worklet.js");
  const node = new AudioWorkletNode(ctx, "import-probe", { numberOfInputs: 0, outputChannelCount: [1] });
  node.connect(ctx.destination);
  await processorReady(node);
  const x = (await ctx.startRendering()).getChannelData(0);
  const info = { value_from_imported_module: x[0], value_in_second_block: x[128] };
  expect(info.value_from_imported_module === 42, "the imported value did not come through", info);
  return info;
});
