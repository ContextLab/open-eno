// The live engine: the control value from the per-second numbers, the real sound on a live
// audio context (at volume 0: nothing is heard on the machine that runs this), and twenty
// minutes of rendered sound. Waits are by timer, never by animation frame.
import { controlFromMetrics } from "../sound/control.js";
import { loadWorklets } from "../sound/loader.js";
import { defaultsFor } from "../sound/settings.js";
import { createSound } from "../sound/sound.js";
import { db, stats } from "./measure.js";
import { collect, framesToRender, postsToExpect, stretch } from "./render.js";
import { expect, invoke, listen, register, sleep } from "./run.js";

register("control_from_metrics", async () => {
  const m = (changes) => ({ in_baseline: false, state: "neither", focus_z: 0, calm_z: 0, ...changes });
  return {
    focus_z_0: controlFromMetrics(m({ focus_z: 0 }), "focus"),
    focus_z_1_5: controlFromMetrics(m({ focus_z: 1.5 }), "focus"),
    focus_z_minus_9: controlFromMetrics(m({ focus_z: -9 }), "focus"),
    focus_z_25: controlFromMetrics(m({ focus_z: 25 }), "focus"),
    meditation_uses_calm_z_3: controlFromMetrics(m({ focus_z: -3, calm_z: 3 }), "meditation"),
    focus_ignores_calm_z: controlFromMetrics(m({ focus_z: 0, calm_z: 3 }), "focus"),
    in_baseline: controlFromMetrics(m({ in_baseline: true, focus_z: 1 }), "focus"),
    z_null: controlFromMetrics(m({ focus_z: null }), "focus"),
    state_no_reading: controlFromMetrics(m({ state: "no_reading", focus_z: 1 }), "focus"),
    z_nan: controlFromMetrics(m({ focus_z: NaN }), "focus"),
    empty_object: controlFromMetrics({}, "focus"),
    record_only: controlFromMetrics(m({ focus_z: 1, calm_z: 1 }), "record_only"),
    not_an_object: controlFromMetrics(null, "focus"),
  };
});

/** Wait until `test()` holds, for `ms` at most; returns whether it did. */
async function until(test, ms) {
  const started = performance.now();
  while (!test() && performance.now() - started < ms) await sleep(25);
  return test();
}

register(
  "live_sound",
  async () => {
    const info = {};
    try {
      await createSound().start({ kind: "record_only", settings: defaultsFor("focus"), volume: 0, seed: 7 });
      info.record_only_refused = false;
    } catch {
      info.record_only_refused = true;
    }

    const sound = createSound();
    const statuses = [];
    sound.onStatus((s) => statuses.push(s));
    info.status_before_start = sound.status();
    await sound.start({ kind: "focus", settings: defaultsFor("focus"), volume: 0, muted: false, seed: 7 });
    if (!(await until(() => sound.status() === "running" && sound.state() !== null, 3000))) {
      info.no_audio_device = true;
      info.context_state = sound.context()?.state ?? null;
      await sound.stop();
      return info;
    }
    info.status_after_start = sound.status();
    info.sample_rate = sound.context().sampleRate;

    // Ticks from a thread of the backend, each fed to the sound as a second's numbers.
    let ticks = 0;
    const stopListening = await listen("selftest-tick", () => {
      ticks += 1;
      sound.onMetrics({ in_baseline: false, state: "neither", focus_z: 3, calm_z: 0 });
    });
    await invoke("selftest_burst", { count: 40, perSecond: 5 });

    // 8 s by the clock: the audio clock and every level message in that time.
    const startedAt = performance.now();
    const audioAt = sound.state().t;
    const levels = new Map();
    while (performance.now() - startedAt < 8000) {
      const level = sound.level();
      if (level) levels.set(level.t, level);
      await sleep(40);
    }
    info.audio_seconds_in_8s = sound.state().t - audioAt;
    info.level_messages_in_8s = levels.size;
    info.quietest_quarter_second_rms = Math.min(...[...levels.values()].map((l) => l.rms));
    info.peak = Math.max(...[...levels.values()].map((l) => l.peak));
    info.clamped = sound.level().clamped;
    info.not_finite = sound.level().not_finite;

    // The sender sleeps between ticks, so a busy machine takes longer than the nominal 8 s.
    await until(() => ticks >= 40, 15000);
    await sleep(400);
    stopListening();
    info.ticks_received = ticks;
    info.control_after_high_ticks = sound.state().control;

    sound.pause();
    info.status_after_pause = sound.status();
    await until(() => sound.context().state === "suspended", 4000);
    info.context_state_after_pause = sound.context().state;
    await sound.resume();
    await until(() => sound.status() === "running", 3000);
    info.status_after_resume = sound.status();

    // The context stops running for a reason of its own, as when headphones are unplugged.
    await sound.context().suspend();
    info.status_after_outside_suspend = sound.status();
    const levelBefore = sound.level()?.t ?? 0;
    await sound.resume();
    await until(() => sound.status() === "running", 3000);
    info.status_after_second_resume = sound.status();
    info.level_messages_resumed = await until(() => (sound.level()?.t ?? 0) > levelBefore, 3000);

    await sound.stop();
    info.status_after_stop = sound.status();
    info.statuses_reported = statuses;
    return info;
  },
  60000,
);

const LONG_S = 1200;
const SR = 48000;

register(
  "long_render",
  async () => {
    const frames = framesToRender(LONG_S, SR);
    const ctx = new OfflineAudioContext(2, frames, SR);
    await loadWorklets(ctx);
    const layers = new AudioWorkletNode(ctx, "eno-layers", {
      numberOfInputs: 0,
      numberOfOutputs: 3,
      outputChannelCount: [2, 2, 2],
      processorOptions: { settings: { ...defaultsFor("focus"), melody_density: 1 }, control: 0.5, seed: 7 },
    });
    const limiter = new AudioWorkletNode(ctx, "eno-limiter", {
      outputChannelCount: [2],
      channelCount: 2,
      channelCountMode: "explicit",
    });
    const states = collect(layers.port, "state");
    const levels = collect(limiter.port, "level");
    layers.connect(limiter, 0);
    limiter.connect(ctx.destination);
    const started = performance.now();
    const buffer = await ctx.startRendering();
    const renderMs = performance.now() - started;
    const posts = postsToExpect(frames, SR);
    const state = (await states.settled(posts)).at(-1);
    const level = (await levels.settled(posts)).at(-1);
    const left = buffer.getChannelData(0).subarray(0, LONG_S * SR);
    const right = buffer.getChannelData(1).subarray(0, LONG_S * SR);
    const rmsDb = (from, to) =>
      db(Math.hypot(stats(stretch(left, SR, from, to)).rms, stats(stretch(right, SR, from, to)).rms) / Math.SQRT2);
    const everyFinite = left.every(Number.isFinite) && right.every(Number.isFinite);
    const info = {
      seconds: LONG_S,
      render_ms: Math.round(renderMs),
      times_faster_than_real: (LONG_S * 1000) / renderMs,
      most_chords_sounding: state.most_chords,
      most_notes_sounding: state.most_notes,
      notes_started: state.notes_started,
      rms_db_first_minute: rmsDb(0, 60),
      rms_db_last_minute: rmsDb(LONG_S - 60, LONG_S),
      rms_db_tenth_minute: rmsDb(540, 600),
      peak: Math.max(stats(left).peak, stats(right).peak),
      limiter_most_peak: level.most_peak,
      reduction_db: level.most_reduction_db,
      clamped: level.clamped,
      not_finite: level.not_finite + (everyFinite ? 0 : 1),
    };
    expect(state.t >= LONG_S, "the state messages stop before the end", info);
    return info;
  },
  240000,
);
