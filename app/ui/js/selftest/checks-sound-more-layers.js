// The melody, the pulse and the background bed, measured from offline renders of the layers
// processor (seed 7).
import { defaultsFor } from "../sound/settings.js";
import { SCALES } from "../sound/theory.js";
import { bandDb, beatLagS, centroidHz, db, shareAbove, stats } from "./measure.js";
import { inBatches, renderLayers, stretch } from "./render.js";
import { expect, register } from "./run.js";

const SR = 48000;
const focus = (changes = {}) => ({ ...defaultsFor("focus"), ...changes });
const quiet = (changes = {}) => focus({ melody_on: false, pulse: "off", bed: "none", ...changes });
const mid = (r, from, to) => {
  const left = stretch(r.left, SR, from, to);
  const right = stretch(r.right, SR, from, to);
  return Float32Array.from(left, (v, i) => (v + right[i]) / 2);
};
const allNotes = (r) => r.states.flatMap((state) => state.notes);

/** The mean time between the swells of a bed: the peaks of its level, smoothed over a second. */
function swellPeriod(x, sr) {
  const hop = Math.round(sr / 10);
  const level = [];
  for (let i = 0; i + hop <= x.length; i += hop) {
    let sum = 0;
    for (let j = 0; j < hop; j++) sum += Math.abs(x[i + j]);
    level.push(sum / hop);
  }
  const smooth = level.map((_, i) => {
    const part = level.slice(Math.max(0, i - 5), i + 6);
    return part.reduce((a, b) => a + b, 0) / part.length;
  });
  const peaks = [];
  for (let i = 30; i < smooth.length - 30; i++) {
    const around = smooth.slice(i - 30, i + 31);
    if (smooth[i] === Math.max(...around)) peaks.push(i / 10);
  }
  const gaps = peaks.slice(1).map((t, i) => t - peaks[i]);
  return { peaks, period: gaps.reduce((a, b) => a + b, 0) / Math.max(1, gaps.length) };
}

async function melody() {
  const long = (settings, control, extra = {}) =>
    renderLayers({ settings, control, seed: 7, seconds: 120, solo: "melody", keepNotes: true, ...extra });
  const bowls = { ...defaultsFor("meditation"), palette: "bowls", melody_density: 1, follow: 0 };
  const [follow0, off, c08, c02, dense, denseBowls] = await inBatches([
    () => long(focus({ follow: 0 }), 0.5),
    () => long(focus({ follow: 0, melody_on: false }), 0.5),
    () => long(focus(), 0.8),
    () => long(focus(), 0.2),
    () => long(focus({ follow: 0, melody_density: 1 }), 0.5),
    () => long(bowls, 0.5),
  ]);
  const inScale = (r, settings) =>
    allNotes(r).every((m) => SCALES[settings.scale].includes((((m - settings.key) % 12) + 12) % 12));
  const largestStep = (r) => {
    const notes = allNotes(r);
    return Math.max(0, ...notes.slice(1).map((m, i) => Math.abs(m - notes[i])));
  };
  const renders = [follow0, c08, c02, dense, denseBowls];
  return {
    notes_follow0: follow0.state.notes_started,
    notes_melody_off: off.state.notes_started,
    notes_c08: c08.state.notes_started,
    notes_c02: c02.state.notes_started,
    notes_kept_follow0: allNotes(follow0).length,
    every_note_in_the_scale:
      allNotes(follow0).length === follow0.state.notes_started &&
      [follow0, c08, c02, dense].every((r) => inScale(r, focus())) &&
      inScale(denseBowls, bowls),
    largest_step_semitones: Math.max(...renders.map(largestStep)),
    lowest_note: Math.min(...renders.flatMap(allNotes)),
    highest_note: Math.max(...renders.flatMap(allNotes)),
    notes_at_density_1: dense.state.notes_started,
    notes_at_density_1_bowls: denseBowls.state.notes_started,
    most_sounding_at_density_1: Math.max(dense.state.most_notes, denseBowls.state.most_notes),
    most_sounding_at_density_1_soft_voice: dense.state.most_notes,
    melody_rms_db: db(stats(mid(follow0, 0, 120)).rms),
    silent_when_off: stats(off.left).peak,
  };
}

async function pulse() {
  const render = (settings) => renderLayers({ settings, control: 0.5, seed: 7, seconds: 12 });
  const [at84, at60, on, off] = await inBatches([
    () => render(quiet({ pulse: "soft", tempo: 84, beat_level: 0 })),
    () => render(quiet({ pulse: "soft", tempo: 60, beat_level: 0 })),
    () => render(quiet({ pulse: "soft", beat_level: 0 })),
    () => render(quiet({ beat_level: 0 })),
  ]);
  return {
    lag_s_at_84: beatLagS(mid(at84, 2, 12), SR, 0.4, 1.1),
    lag_s_at_60: beatLagS(mid(at60, 2, 12), SR, 0.6, 1.5),
    low_band_db_on: bandDb(mid(on, 5, 9), SR, 30, 90),
    low_band_db_off: bandDb(mid(off, 5, 9), SR, 30, 90),
  };
}

async function bed() {
  const kinds = ["none", "white", "pink", "brown", "rain", "ocean"];
  const mixes = await inBatches(
    kinds.map((kind) => () => renderLayers({ settings: quiet({ bed: kind }), control: 0.5, seed: 7, seconds: 10 })),
  );
  const alone = (settings, seconds = 10) =>
    renderLayers({ settings, control: 0.5, seed: 7, seconds, solo: "bed" });
  const [level1, level0, ocean] = await inBatches([
    () => alone(focus({ bed: "pink", bed_level: 1 })),
    () => alone(focus({ bed: "pink", bed_level: 0 })),
    () => alone(focus({ bed: "ocean", bed_level: 1 }), 80),
  ]);
  const swells = swellPeriod(ocean.left, SR);
  return {
    share_above_4k: Object.fromEntries(kinds.map((kind, i) => [kind, shareAbove(mid(mixes[i], 5, 9), SR, 4000)])),
    centroid_hz: Object.fromEntries(kinds.map((kind, i) => [kind, centroidHz(mid(mixes[i], 5, 9), SR)])),
    rms_db: Object.fromEntries(kinds.map((kind, i) => [kind, db(stats(mid(mixes[i], 5, 9)).rms)])),
    alone_db: {
      pink_level_1: db(stats(stretch(level1.left, SR, 5, 9)).rms),
      pink_level_0: db(stats(stretch(level0.left, SR, 5, 9)).rms),
    },
    ocean_swell_period_s: swells.period,
    ocean_swell_peaks_s: swells.peaks,
  };
}

register(
  "layers_melody_pulse_bed",
  async () => {
    const info = { melody: await melody(), pulse: await pulse(), bed: await bed() };
    expect(info.melody.notes_follow0 > 0, "no melody note was started", info);
    return info;
  },
  120000,
);
