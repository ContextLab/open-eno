// Levels of the whole engine, measured from offline renders: no sample above the ceiling at any
// setting, the limiter by itself, the volume, the fade in, and whether the same seed gives the
// same samples.
import { CEILING, LOOKAHEAD_S } from "../sound/limits.js";
import { loadWorklets, processorReady } from "../sound/loader.js";
import { SHIPPED } from "../sound/presets.js";
import { defaultsFor, normalise } from "../sound/settings.js";
import { db, stats } from "./measure.js";
import {
  collect,
  framesToRender,
  inBatches,
  postsToExpect,
  renderEngine,
  renderLayers,
  stretch,
} from "./render.js";
import { expect, register } from "./run.js";

const SR = 48000;

/** Root mean square of both channels together. */
function rmsOfBoth(left, right) {
  const a = stats(left).rms;
  const b = stats(right).rms;
  return Math.sqrt((a * a + b * b) / 2);
}

const allFinite = (x) => x.every(Number.isFinite);

const WORST = {
  ...defaultsFor("focus"),
  palette: "pulse",
  pad_register: 1,
  tone: 1,
  width: 1,
  reverb: 1,
  melody_density: 1,
  melody_register: 1,
  pulse: "soft",
  tempo: 120,
  pulse_level: 1,
  beat_level: 1,
  bed: "white",
  bed_level: 1,
  follow: 1,
};

async function levelCase(name, settings, { seconds = 10, control = 0.5 } = {}) {
  const r = await renderEngine({ settings, control, seed: 7, volume: 1, seconds });
  const level = r.level;
  return {
    name,
    peak: Math.max(stats(r.left).peak, stats(r.right).peak),
    peak_dbfs: db(Math.max(stats(r.left).peak, stats(r.right).peak)),
    rms_dbfs_5_to_9s: db(rmsOfBoth(stretch(r.left, SR, 5, 9), stretch(r.right, SR, 5, 9))),
    reduction_db: level.most_reduction_db,
    clamped: level.clamped,
    not_finite: level.not_finite + (allFinite(r.left) && allFinite(r.right) ? 0 : 1),
    limiter_peak: level.most_peak,
  };
}

/** The limiter by itself, fed the probe's square wave and its stretch of non-numbers. */
async function limiterAlone() {
  const frames = framesToRender(1, SR);
  const ctx = new OfflineAudioContext(2, frames, SR);
  await loadWorklets(ctx);
  await ctx.audioWorklet.addModule("js/selftest/limiter-probe-worklet.js");
  const probe = new AudioWorkletNode(ctx, "limiter-probe", { numberOfInputs: 0, outputChannelCount: [2] });
  const limiter = new AudioWorkletNode(ctx, "eno-limiter", {
    outputChannelCount: [2],
    channelCount: 2,
    channelCountMode: "explicit",
  });
  const levels = collect(limiter.port, "level");
  probe.connect(limiter);
  limiter.connect(ctx.destination);
  await Promise.all([processorReady(probe), processorReady(limiter)]);
  const buffer = await ctx.startRendering();
  const left = buffer.getChannelData(0);
  const right = buffer.getChannelData(1);
  const level = (await levels.settled(postsToExpect(frames, SR))).at(-1);
  // The non-numbers went in from 0.5 to 0.6 s and come out one look-ahead later.
  const ahead = Math.round(LOOKAHEAD_S * SR);
  const inside = (x) => x.subarray(0.5 * SR + ahead, 0.6 * SR + ahead);
  const zeroInside = inside(left).every((v) => v === 0) && inside(right).every((v) => v === 0);
  return {
    peak: Math.max(stats(left).peak, stats(right).peak),
    peak_after_the_gap: stats(left.subarray(0.7 * SR, 0.95 * SR)).peak,
    every_sample_finite: allFinite(left) && allFinite(right),
    zero_while_not_finite_went_in: zeroInside,
    nan_in_gives_zero_out: allFinite(left) && allFinite(right) && zeroInside,
    not_finite_counted: level.not_finite,
    clamped: level.clamped,
    reduction_db: level.most_reduction_db,
  };
}

register(
  "levels",
  async () => {
    const jobs = [
      ...SHIPPED.map((preset) => () => levelCase(`preset_${preset.id}`, preset.settings)),
      () => levelCase("defaults_focus", defaultsFor("focus")),
      () => levelCase("defaults_meditation", defaultsFor("meditation")),
      () => levelCase("worst_case", WORST, { seconds: 20, control: 1 }),
      () => levelCase("damaged_numbers", { tone: NaN, beat_hz: 1e9 }),
      () => levelCase("damaged_null", null),
    ];
    const cases = await inBatches(jobs);
    const focus = defaultsFor("focus");
    const [quiet, silent, loud] = await inBatches([
      () => renderEngine({ settings: focus, seed: 7, volume: 0.4, seconds: 10 }),
      () => renderEngine({ settings: focus, seed: 7, volume: 0, seconds: 10 }),
      () => renderEngine({ settings: focus, seed: 7, volume: 1, seconds: 10 }),
    ]);
    const peak = (r) => Math.max(stats(r.left).peak, stats(r.right).peak);
    const info = {
      ceiling: CEILING,
      cases,
      limiter_alone: await limiterAlone(),
      volume_04: { peak: peak(quiet), limiter_peak: quiet.level.most_peak },
      volume_0: { peak: peak(silent) },
      fade_in: {
        rms_first_200ms: rmsOfBoth(stretch(loud.left, SR, 0, 0.2), stretch(loud.right, SR, 0, 0.2)),
        rms_4_to_5s: rmsOfBoth(stretch(loud.left, SR, 4, 5), stretch(loud.right, SR, 4, 5)),
      },
      shipped_presets_are_valid: SHIPPED.every(
        (p) => JSON.stringify(normalise(p.settings, p.kind)) === JSON.stringify(p.settings),
      ),
    };
    expect(info.shipped_presets_are_valid, "a shipped preset is changed by normalise", info);
    return info;
  },
  90000,
);

function largestDifference(a, b) {
  let most = 0;
  for (const side of ["left", "right"]) {
    for (let i = 0; i < a[side].length; i++) {
      const d = Math.abs(a[side][i] - b[side][i]);
      if (d > most) most = d;
    }
  }
  return most;
}

register(
  "determinism",
  async () => {
    const settings = defaultsFor("focus");
    const layers = (seed) => renderLayers({ settings, control: 0.5, seed, seconds: 10 });
    const engine = (seed) => renderEngine({ settings, control: 0.5, seed, seconds: 10 });
    const [l1, l2, l3, e1, e2, e3] = await inBatches([
      () => layers(7),
      () => layers(7),
      () => layers(8),
      () => engine(7),
      () => engine(7),
      () => engine(8),
    ]);
    return {
      layers_largest_difference: largestDifference(l1, l2),
      engine_largest_difference: largestDifference(e1, e2),
      other_seed_largest_difference: largestDifference(l1, l3),
      engine_other_seed_largest_difference: largestDifference(e1, e3),
      layers_peak: Math.max(stats(l1.left).peak, stats(l1.right).peak),
    };
  },
  60000,
);

/**
 * The same render many times over, six at a time: every one must be the same, sample for
 * sample. Reported for each kind: how many differ from the first, the longest run of exact
 * zeros at the start of any (a processor that began late leaves whole blocks of them), and the
 * times of the first state messages.
 */
register(
  "determinism_repeated",
  async () => {
    const settings = defaultsFor("focus");
    const RUNS = 30;
    const leadingZeros = (x) => {
      let i = 0;
      while (i < x.length && x[i] === 0) i += 1;
      return i;
    };
    const summary = (renders) => ({
      runs: renders.length,
      differ_from_the_first: renders.filter((r) => largestDifference(renders[0], r) !== 0).length,
      largest_difference: Math.max(...renders.map((r) => largestDifference(renders[0], r))),
      // Where each render that differs departs from the first, to tell a late start (whole
      // blocks, from the beginning) from a difference in rounding (small, somewhere inside).
      differences: renders.flatMap((r, run) =>
        ["left", "right"].flatMap((side) => {
          const a = renders[0][side];
          const b = r[side];
          let first = -1;
          let count = 0;
          let most = 0;
          for (let i = 0; i < a.length; i++) {
            const d = Math.abs(a[i] - b[i]);
            if (d === 0) continue;
            if (first < 0) first = i;
            count += 1;
            if (d > most) most = d;
          }
          return count ? [{ run, side, first_sample: first, samples_differing: count, largest: most }] : [];
        }),
      ),
      leading_zero_samples: [...new Set(renders.map((r) => leadingZeros(r.left)))].sort((a, b) => a - b),
      first_state_times: [...new Set(renders.map((r) => r.states[0].t))].sort((a, b) => a - b),
      processor_started_at_frame: [...new Set(renders.map((r) => r.states[0].started_frame))].sort((a, b) => a - b),
    });
    const layers = await inBatches(
      Array.from({ length: RUNS }, () => () => renderLayers({ settings, control: 0.5, seed: 7, seconds: 2 })),
    );
    const engine = await inBatches(
      Array.from({ length: RUNS }, () => () => renderEngine({ settings, control: 0.5, seed: 7, seconds: 2 })),
    );
    return { layers: summary(layers), engine: summary(engine) };
  },
  120000,
);
