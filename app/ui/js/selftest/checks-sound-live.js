// The live engine: the control value from the per-second numbers, the real sound on a live
// audio context (at volume 0: nothing is heard on the machine that runs this), and twenty
// minutes of rendered sound. Waits are by timer, never by animation frame.
import { controlFromMetrics } from "../sound/control.js";
import { loadWorklets, processorReady } from "../sound/loader.js";
import { defaultsFor } from "../sound/settings.js";
import { createSound } from "../sound/sound.js";
import { FLOOR_GAIN } from "../sound/limits.js";
import { clickRatio, db, stats } from "./measure.js";
import { collect, framesToRender, postsToExpect, record, renderEngine, stretch } from "./render.js";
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
/** The limiter's output: the engine's sound before the fade, the mute and the volume. */
const engineOut = (sound) => sound.limiterNode();

/**
 * A context of the page's own that the engine has no part in, sounding at the floor: what the
 * machine's audio clock itself does while a check reads the engine's. `mark()` beside the
 * engine's own reading, then `seconds()` since.
 */
async function bareClock() {
  const context = new AudioContext();
  const tone = new OscillatorNode(context, { frequency: 220 });
  tone.connect(new GainNode(context, { gain: FLOOR_GAIN })).connect(context.destination);
  tone.start();
  await context.resume().catch(() => {});
  let at = context.currentTime;
  return {
    mark: () => void (at = context.currentTime),
    seconds: () => context.currentTime - at,
    state: () => context.state,
    close: async () => {
      tone.stop();
      await context.close().catch(() => {});
    },
  };
}

async function until(test, ms) {
  const started = performance.now();
  while (!test() && performance.now() - started < ms) await sleep(25);
  return test();
}

/**
 * The volume the live check plays at: a gain of one millionth (`volumeGain(1e-4)`), 120 dB below
 * the engine's level, which no ear and no 16-bit output can tell from silence. It is not 0
 * because the web view treats a page whose output is exactly silent differently: hidden, on a
 * busy Mac, it lets that page's audio clock fall behind (measured; see docs/app/sound.md),
 * which it does not do to a page that sounds. A session sounds, so the check does too.
 */
const QUIET = 1e-4;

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
    await sound.start({ kind: "focus", settings: defaultsFor("focus"), volume: QUIET, muted: false, seed: 7 });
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

    // 8 s by the clock: the audio clock and every level message in that time. Beside it, the
    // machine's own audio clock (see `bareClock`): on a CI runner the audio clock of a hidden
    // page stood still for 0.7 s in these 8 s and then kept pace.
    const bare = await bareClock();
    bare.mark();
    const startedAt = performance.now();
    const audioAt = sound.state().t;
    // The context's own clock, read in the same turn as the wall clock. A state message is up
    // to a quarter of a second old when it is read, and older when the page is slow to be given
    // its messages; the context's clock is not.
    const contextAt = sound.context().currentTime;
    const levels = new Map();
    let longestStep = 0;
    let stepAt = startedAt;
    // The two clocks read together at every step, to tell a clock that runs slow (sound lost)
    // from one that is only read a little late.
    const pairs = [[0, 0, 0]];
    while (performance.now() - startedAt < 8000) {
      const level = sound.level();
      if (level) levels.set(level.t, level);
      await sleep(40);
      longestStep = Math.max(longestStep, performance.now() - stepAt);
      stepAt = performance.now();
      pairs.push([
        Math.round(stepAt - startedAt),
        Math.round((sound.context().currentTime - contextAt) * 1000),
        Math.round((sound.state().t - audioAt) * 1000),
      ]);
    }
    const wallMs = performance.now() - startedAt;
    const contextSeconds = sound.context().currentTime - contextAt;
    info.bare_context_state = bare.state();
    info.bare_audio_seconds_in_8s = (bare.seconds() * 8000) / wallMs;
    await bare.close();
    info.clock = {
      wall_ms: wallMs,
      context_seconds: contextSeconds,
      context_seconds_per_8s_of_wall: (contextSeconds * 8000) / wallMs,
      state_message_seconds: sound.state().t - audioAt,
      age_of_the_state_message_at_the_start_s: contextAt - audioAt,
      age_of_the_state_message_at_the_end_s: sound.context().currentTime - sound.state().t,
      longest_step_of_the_page_ms: longestStep,
      // At each step: milliseconds of wall clock, of the context's clock, of the state messages.
      steps: pairs.length > 60 ? pairs.filter((_, i) => i % Math.ceil(pairs.length / 60) === 0) : pairs,
      context_behind_the_wall_clock_ms: {
        least: Math.min(...pairs.slice(1).map((p) => p[0] - p[1])),
        most: Math.max(...pairs.slice(1).map((p) => p[0] - p[1])),
        at_the_end: pairs.at(-1)[0] - pairs.at(-1)[1],
      },
    };
    // By the context's own clock, read with the wall clock at both ends. The state messages
    // would do, but each is up to a quarter of a second old when read (`state_message_seconds`).
    info.audio_seconds_in_8s = (contextSeconds * 8000) / wallMs;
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

/**
 * A muted session. Muted, the output is the floor and not digital zero, so the web view keeps a
 * hidden page's audio running: the context's clock is read beside the wall clock for 8 s. Then
 * the context is stopped for 3 s, which is what a stall is to the engine (its callback is not
 * called), and started again with the mute taken off: the engine must go on from where it was,
 * not make up the time it missed. A hidden page with no audio running can be held back whole,
 * its timers too, so the backend is asked beforehand to show the window after 3.5 s: that is
 * the return the engine must recover on. The window is hidden again afterwards if it was.
 */
register(
  "muted_session",
  async () => {
    const info = {};
    const settings = { ...defaultsFor("focus"), melody_density: 1 };

    // What a muted engine puts out, from offline renders: nothing without the floor a session
    // asks for, and with it the floor alone. A floor asked above the constant is held to it.
    const muted = await renderEngine({ settings, seed: 7, seconds: 6, script: [{ at_s: 0, muted: true }], raw: { volume: 1, floor: FLOOR_GAIN } });
    const noFloor = await renderEngine({ settings, seed: 7, volume: 1, seconds: 6, script: [{ at_s: 0, muted: true }] });
    const tooMuch = await renderEngine({ settings, seed: 7, seconds: 6, script: [{ at_s: 0, muted: true }], raw: { volume: 1, floor: 0.5 } });
    const sounding = await renderEngine({ settings, seed: 7, volume: 1, seconds: 6 });
    // From 1 s on: the mute takes a moment to close at the very start.
    const late = (x) => stats(x.subarray(SR)).peak;
    info.muted_output_peak = Math.max(late(muted.left), late(muted.right));
    info.muted_output_peak_without_the_floor = Math.max(late(noFloor.left), late(noFloor.right));
    info.muted_output_peak_with_a_floor_of_half_asked = Math.max(late(tooMuch.left), late(tooMuch.right));
    info.muted_output_peak_db = db(info.muted_output_peak);
    info.unmuted_output_peak = Math.max(stats(sounding.left).peak, stats(sounding.right).peak);
    info.floor_gain = FLOOR_GAIN;

    const sound = createSound();
    await sound.start({ kind: "focus", settings, volume: QUIET, muted: true, seed: 7 });
    if (!(await until(() => sound.status() === "running" && sound.state() !== null, 3000))) {
      info.no_audio_device = true;
      await sound.stop();
      return info;
    }
    const ctx = sound.context();
    const sr = ctx.sampleRate;
    // The engine's own signal, taken before the fade and the mute.
    const samples = await record(ctx, engineOut(sound));

    // 8 s muted: the two clocks. On two CI runners the audio clock ended these 8 s 0.5 and
    // 0.8 s behind. The recorder has just been joined to the graph, and it is supposed, not
    // shown, that this held the clock once: so the 8 s begin a second later, and how far
    // behind the audio clock was at the end of each second is kept, which tells one hold
    // from a clock that runs slow if it happens again.
    // Beside it, a context of the page's own that the engine has no part in, sounding at the
    // same floor: what the machine's audio clock itself does in the same 8 s. (On a CI
    // runner it lost a tenth of every second with the window in front.)
    const bare = await bareClock();
    await sleep(1000);
    const startedAt = performance.now();
    const contextAt = ctx.currentTime;
    bare.mark();
    let behind = 0;
    info.muted_behind_ms_by_second = [];
    while (performance.now() - startedAt < 8000) {
      await sleep(40);
      const now = performance.now() - startedAt - (ctx.currentTime - contextAt) * 1000;
      behind = Math.max(behind, now);
      if (performance.now() - startedAt >= 1000 * (info.muted_behind_ms_by_second.length + 1)) info.muted_behind_ms_by_second.push(Math.round(now));
    }
    const wallMs = performance.now() - startedAt;
    info.muted_audio_seconds_in_8s = ((ctx.currentTime - contextAt) * 8000) / wallMs;
    info.bare_context_state = bare.state();
    info.bare_audio_seconds_in_8s = (bare.seconds() * 8000) / wallMs;
    await bare.close();
    info.muted_context_most_behind_ms = behind;

    // The stall: 3 s in which the engine's callback is not called.
    await sleep(300);
    // One state message gives both the context's time and the music's own time, so the
    // difference of the two does not depend on how old the message is when the page reads it.
    const read = () => {
      const m = sound.state();
      return { t: m.t, music: m.music_t, notes: m.notes_started };
    };
    const before = { ...read(), recorded: samples().length };
    const wasVisible = await invoke("selftest_window", { shown: true, afterMs: 3500 });
    info.window_was_hidden = !wasVisible;
    await ctx.suspend();
    const suspendedAt = performance.now();
    await sleep(3000);
    info.stalled_for_ms = performance.now() - suspendedAt;
    // How long the page itself was held beyond the 3 s it asked to wait.
    info.page_held_beyond_its_timer_ms = info.stalled_for_ms - 3000;
    const resumeAt = performance.now();
    await sound.resume();
    sound.setMuted(false);
    info.running_again = await until(() => ctx.state === "running" && sound.state().t > before.t, 3000);
    info.running_again_after_ms = performance.now() - resumeAt;
    await sleep(2000);
    const after = { ...read(), wall: performance.now() - resumeAt };
    // Music time gained across the stall, less the context time gained: zero when the music
    // went on from where it was, about 3 s if the missed time were made up.
    info.context_seconds_between_the_two_messages = after.t - before.t;
    info.music_seconds_between_the_two_messages = after.music - before.music;
    info.engine_seconds_made_up = after.music - before.music - (after.t - before.t);
    info.wall_seconds_running_since = after.wall / 1000;
    info.notes_started_after_the_stall = after.notes - before.notes;
    // One note at most on each quarter-second step of the grid.
    info.most_notes_the_grid_allows = Math.ceil((after.music - before.music) / 0.25) + 1;
    const heard = samples();
    info.recorded_s = heard.length / sr;
    info.finite = heard.every(Number.isFinite);
    info.peak_recorded = stats(heard).peak;
    // Where the recording was cut by the stall and joined again.
    info.click_ratio_at_the_resumption = clickRatio(heard, sr, before.recorded / sr);
    info.status_at_the_end = sound.status();
    await sound.stop();
    if (!wasVisible) await invoke("selftest_window", { shown: false, afterMs: 0 });
    return info;
  },
  90000,
);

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
    await Promise.all([processorReady(layers), processorReady(limiter)]);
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
