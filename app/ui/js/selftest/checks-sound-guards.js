// Guards of the engine: no gain after the limiter can raise the level, a volume from a damaged
// file is repaired, the audio callback builds no table, a start that fails leaves no audio
// context open, and a stop soon after a pause still ends in silence.
import { CEILING, DEFAULT_VOLUME, volumeGain } from "../sound/limits.js";
import { defaultsFor } from "../sound/settings.js";
import { createSound } from "../sound/sound.js";
import { clickRatio, stats } from "./measure.js";
import { createEngine } from "../sound/engine.js";
import { processorReady } from "../sound/loader.js";
import { collect, framesToRender, inBatches, postsToExpect, record, renderEngine, renderLayers, stretch } from "./render.js";
import { register, sleep } from "./run.js";

const SR = 48000;
const peakOf = (r) => Math.max(stats(r.left).peak, stats(r.right).peak);
const finite = (r) => r.left.every(Number.isFinite) && r.right.every(Number.isFinite);

function largestDifference(a, b) {
  let most = 0;
  for (const side of ["left", "right"]) {
    for (let i = 0; i < a[side].length; i++) most = Math.max(most, Math.abs(a[side][i] - b[side][i]));
  }
  return most;
}

register(
  "engine_guards",
  async () => {
    const info = {};
    const settings = defaultsFor("focus");
    const run = (options) => renderEngine({ settings, control: 0.5, seed: 7, seconds: 5, ...options });

    // A fade level, a volume or a length that no caller should send, sent anyway by a script.
    const scripts = {
      fade_to_3_at_once: [{ at_s: 1, fade: [3, 0] }],
      fade_to_3_over_1s: [{ at_s: 1, fade: [3, 1] }],
      fade_to_minus_2: [{ at_s: 1, fade: [-2, 0] }, { at_s: 2, fade: [1, 0.5] }],
      fade_to_nan: [{ at_s: 1, fade: [NaN, 0] }],
      fade_over_negative_seconds: [{ at_s: 1, fade: [1, -5] }],
      volume_9: [{ at_s: 1, volume: 9 }],
      volume_nan: [{ at_s: 1, volume: NaN }],
      volume_minus_1_then_fade_3: [{ at_s: 1, volume: -1 }, { at_s: 2, volume: 1, fade: [3, 0] }],
    };
    const names = Object.keys(scripts);
    const renders = await inBatches(names.map((name) => () => run({ volume: 1, script: scripts[name] })));
    info.scripts = {};
    names.forEach((name, i) => {
      info.scripts[name] = { peak: peakOf(renders[i]), finite: finite(renders[i]) };
    });
    // Without the hold, a fade to 3 would put out three times this.
    info.peak_with_no_script = peakOf(await run({ volume: 1 }));
    info.largest_peak_of_any_script = Math.max(...names.map((name) => info.scripts[name].peak));
    info.every_script_finite = names.every((name) => info.scripts[name].finite);
    info.ceiling = CEILING;

    // Volumes as a damaged settings file could hold them.
    info.default_volume = DEFAULT_VOLUME;
    const odd = { null: null, undefined, nan: NaN, string: "loud", negative: -0.5, above_one: 7, object: {} };
    info.volume_gain = Object.fromEntries(Object.entries(odd).map(([name, v]) => [name, volumeGain(v)]));
    info.volume_gain_default = volumeGain(DEFAULT_VOLUME);
    const [atDefault, atOne, ...others] = await inBatches(
      [DEFAULT_VOLUME, 1, ...Object.values(odd)].map((volume) => () => run({ raw: { volume } })),
    );
    info.volume_render = {};
    Object.keys(odd).forEach((name, i) => {
      info.volume_render[name] = {
        peak: peakOf(others[i]),
        finite: finite(others[i]),
        difference_from_default: largestDifference(others[i], atDefault),
        difference_from_volume_1: largestDifference(others[i], atOne),
      };
    });
    info.peak_at_default_volume = peakOf(atDefault);

    // Palette and register changes: the pad needs other tables at each.
    const changes = ["glass", "organ", "bowls", "pulse", "warm"].map((palette, i) => ({
      at_s: 2 + 2 * i,
      settings: { ...settings, palette, pad_register: (i % 3) - 1, key: (i * 5) % 12 },
    }));
    const pad = await renderLayers({ settings, seed: 7, seconds: 13, script: changes });
    info.tables_ready = pad.state.tables_ready;
    info.tables_built_in_process = pad.state.tables_built_in_process;
    info.pad_render_peak = peakOf(pad);

    // The pad's pool of chords filled: the harmony changed every 0.4 s for 16 s, while each
    // change takes 4 s to cross. A chord that finds the pool full waits; nothing is cut short.
    const burst = [];
    for (let i = 0; i < 40; i++) burst.push({ at_s: 5 + 0.4 * i, settings: { ...settings, key: (i * 5) % 12 } });
    const crowded = await renderLayers({ settings, seed: 7, seconds: 30, script: burst, solo: "pad" });
    let roughest = 0;
    for (let t = 4; t <= 28; t += 0.05) {
      roughest = Math.max(roughest, clickRatio(crowded.left, SR, t), clickRatio(crowded.right, SR, t));
    }
    info.pool_full = {
      most_chords: crowded.state.most_chords,
      chord_starts_that_waited: crowded.state.chords_waited,
      largest_click_ratio_4_to_28s: roughest,
      peak: peakOf(crowded),
    };
    return info;
  },
  60000,
);

/**
 * Two minutes of the whole engine with everything it can do going on, while a counter in the
 * audio worklet's scope counts every call that makes or may grow an array, a typed array, a set
 * or a map (see alloc-count-worklet.js). Start-up is everything before the first block.
 */
register(
  "allocations",
  async () => {
    const seconds = 120;
    const frames = framesToRender(seconds, SR);
    const ctx = new OfflineAudioContext(2, frames, SR);
    const busy = { ...defaultsFor("focus"), palette: "bowls", melody_density: 1, pulse: "soft", tempo: 120, follow: 1 };
    const palettes = ["glass", "organ", "pulse", "warm", "bowls"];
    const beds = ["white", "brown", "rain", "ocean", "none", "pink"];
    const scales = ["lydian", "minpent", "dorian", "majpent", "aeolian", "ionian", "mixolydian"];
    const script = [];
    for (let i = 0; i < 46; i++) {
      // A change every 2.5 s: palette, key, scale, registers, bed, beat mode, tempo; and the
      // control value. From 60 s a burst of harmony changes every 0.4 s fills the pad's pool.
      script.push({
        at_s: 2.5 * (i + 1),
        control: i % 5 === 4 ? null : (i % 4) / 3,
        settings: {
          ...busy,
          palette: palettes[i % palettes.length],
          key: (i * 7) % 12,
          scale: scales[i % scales.length],
          pad_register: (i % 3) - 1,
          melody_register: ((i + 1) % 3) - 1,
          bed: beds[i % beds.length],
          beat_mode: ["binaural", "isochronic", "off"][i % 3],
          tempo: 60 + ((i * 13) % 60),
          chord_seconds: 8 + (i % 4) * 6,
          melody_on: i % 9 !== 8,
          pulse: i % 7 === 6 ? "off" : "soft",
        },
      });
    }
    for (let i = 0; i < 40; i++) script.push({ at_s: 60.1 + 0.4 * i, settings: { ...busy, key: i % 12 } });
    const engine = await createEngine(ctx, { settings: busy, control: 0.5, seed: 7, volume: 1, script });
    await ctx.audioWorklet.addModule(new URL("./alloc-count-worklet.js", import.meta.url));
    const reader = new AudioWorkletNode(ctx, "selftest-alloc-reader", { numberOfInputs: 0, numberOfOutputs: 1 });
    reader.connect(ctx.destination);
    const reports = collect(reader.port, "allocations");
    const states = collect(engine.nodes.layers.port, "state");
    await processorReady(reader);
    // How long the render itself takes: the cost of a block of 128 samples, whose share of the
    // 2.67 ms a block lasts is the share of one processor core the engine needs to keep up.
    const renderStarted = performance.now();
    const buffer = await ctx.startRendering();
    const renderMs = performance.now() - renderStarted;
    const posts = postsToExpect(frames, SR);
    const seen = await reports.settled(posts);
    const state = (await states.settled(posts)).at(-1);
    const last = seen.at(-1);
    const left = buffer.getChannelData(0);
    return {
      seconds,
      render_ms: renderMs,
      ms_for_a_block: renderMs / (frames / 128),
      share_of_real_time: renderMs / (seconds * 1000),
      changes_of_settings: script.length,
      counted_before_the_first_block: last.at_start,
      counted_at_the_end: last.total,
      counted_after_start_up: last.total - last.at_start,
      counted_by_kind_at_the_end: last.counts,
      counted_at_1s: seen.find((m) => m.t >= 1).total - last.at_start,
      notes_started: state.notes_started,
      most_notes: state.most_notes,
      most_chords: state.most_chords,
      chord_starts_that_waited: state.chords_waited ?? null,
      notes_skipped_for_a_full_pool: state.notes_skipped ?? null,
      peak: stats(left).peak,
      finite: left.every(Number.isFinite),
    };
  },
  120000,
);

/** Render the pool driver offline with the allocation counter beside it. */
async function drivePool(seconds, options) {
  const frames = framesToRender(seconds, SR);
  const ctx = new OfflineAudioContext(2, frames, SR);
  await ctx.audioWorklet.addModule(new URL("./pool-driver-worklet.js", import.meta.url));
  await ctx.audioWorklet.addModule(new URL("./alloc-count-worklet.js", import.meta.url));
  const driver = new AudioWorkletNode(ctx, "selftest-pool-driver", {
    numberOfInputs: 0,
    numberOfOutputs: 1,
    outputChannelCount: [2],
    processorOptions: options,
  });
  driver.connect(ctx.destination);
  const reader = new AudioWorkletNode(ctx, "selftest-alloc-reader", { numberOfInputs: 0, numberOfOutputs: 1 });
  reader.connect(ctx.destination);
  const counts = collect(reader.port, "allocations");
  const pools = collect(driver.port, "pool");
  await Promise.all([processorReady(driver), processorReady(reader)]);
  const buffer = await ctx.startRendering();
  const posts = postsToExpect(frames, SR);
  const count = (await counts.settled(posts)).at(-1);
  const pool = (await pools.settled(posts)).at(-1);
  const left = buffer.getChannelData(0);
  const right = buffer.getChannelData(1);
  return {
    left,
    right,
    info: {
      asked: pool.asked,
      started: pool.started,
      skipped_for_a_full_pool: pool.skipped,
      most_sounding: pool.most,
      most_of_the_pool_in_use: pool.in_use,
      counted_after_start_up: count.total - count.at_start,
      counted_by_kind: count.counts,
      peak: Math.max(stats(left).peak, stats(right).peak),
      finite: left.every(Number.isFinite) && right.every(Number.isFinite),
    },
  };
}

/**
 * The pools of the melody and the pulse filled, which no settings can do: the engine's own
 * classes driven by a processor of the self-test (pool-driver-worklet.js).
 */
register(
  "pool_full_paths",
  async () => {
    const info = {};
    const clickAt = (r, t) => Math.max(clickRatio(r.left, SR, t), clickRatio(r.right, SR, t));

    // Melody: a bowl note of 18 s every quarter second. From 6 s on, 24 sound and each new note
    // makes the oldest fade over 10 ms. At 9 s twelve more are asked for in one block.
    const melody = await drivePool(12, { what: "melody", every_s: 0.25, burst_at_s: 9, burst: 12 });
    info.melody = melody.info;
    let steal = 0;
    for (let t = 6.25; t < 8.9; t += 0.25) steal = Math.max(steal, clickAt(melody, t), clickAt(melody, t + 0.01));
    // For comparison: the same measure where a note starts and none is taken, before 6 s.
    let plain = 0;
    for (let t = 3; t < 5.9; t += 0.25) plain = Math.max(plain, clickAt(melody, t));
    info.melody.largest_click_ratio_where_the_oldest_fades = steal;
    info.melody.largest_click_ratio_at_a_plain_note_start = plain;
    info.melody.click_ratio_at_the_burst = Math.max(clickAt(melody, 9), clickAt(melody, 9.01));

    // Pulse: a hit every 12.5 ms, twenty times the fastest the settings allow.
    const pulse = await drivePool(4, { what: "pulse" });
    info.pulse = pulse.info;
    return info;
  },
  60000,
);

async function until(test, ms) {
  const started = performance.now();
  while (!test() && performance.now() - started < ms) await sleep(25);
  return test();
}

register(
  "live_guards",
  async () => {
    const info = {};
    const settings = defaultsFor("focus");

    // A start that fails after its audio context was made: reading one of the settings throws,
    // so the engine is never built.
    const unreadable = Object.defineProperty({ ...settings }, "tone", {
      enumerable: true,
      get() {
        throw new Error("this setting cannot be read");
      },
    });
    const failing = createSound();
    try {
      await failing.start({ kind: "focus", settings: unreadable, volume: 0, seed: 7 });
      info.failed_start_rejected = false;
    } catch (error) {
      info.failed_start_rejected = true;
      info.failed_start_error = String(error?.message ?? error);
    }
    info.context_state_after_failed_start = failing.lastContextState();
    info.status_after_failed_start = failing.status();
    await failing.stop(); // nothing to stop when the start failed as it should

    // A volume that is not a number (muted, so that nothing is heard here).
    const odd = createSound();
    try {
      await odd.start({ kind: "focus", settings, volume: "loud", muted: true, seed: 7 });
      info.start_with_a_string_volume = (await until(() => odd.status() === "running", 3000)) ? "running" : odd.status();
    } catch (error) {
      info.start_with_a_string_volume = `rejected: ${error?.message ?? error}`;
    }
    info.context_state_with_a_string_volume = odd.lastContextState();
    await odd.stop();
    if (info.context_state_with_a_string_volume !== "running") {
      info.no_audio_device = true;
      return info;
    }

    // Pause, and half a second later stop: the level is then partly faded.
    // The measurement is of what the engine puts out as the audio clock goes on. A machine
    // that holds its audio for a while (GitHub's Macs do: 0.57 s of sound was recorded in
    // 4.9 s there once) gives a recording that ends before the fade does, which says
    // nothing about the fade. Such a recording is thrown away and the measurement made
    // again, three times at most; the last one is judged whatever it holds.
    for (let attempt = 1; attempt <= 3; attempt += 1) {
      const sound = createSound();
      await sound.start({ kind: "focus", settings, volume: 0, seed: 7 });
      await until(() => sound.status() === "running" && sound.state() !== null, 3000);
      const ctx = sound.context();
      const sr = ctx.sampleRate;
      const samples = await record(ctx, sound.tap());
      const joined = performance.now();
      await sleep(3600); // past the fade in
      const beforePause = samples().length;
      sound.pause();
      await sleep(500);
      const beforeStop = samples().length;
      const started = performance.now();
      await sound.stop();
      info.stop_after_pause_took_ms = Math.round(performance.now() - started);
      await sleep(100);
      const heard = samples();
      const wall = (performance.now() - joined) / 1000;
      info.status_after_stop = sound.status();
      info.context_state_after_stop = sound.lastContextState();
      info.sample_rate = sr;
      info.recorded_s = heard.length / sr;
      info.rms_half_second_before_pause = stats(heard.subarray(beforePause - sr / 2, beforePause)).rms;
      info.rms_at_stop = stats(heard.subarray(Math.max(0, beforeStop - sr / 10), beforeStop)).rms;
      info.rms_last_20ms = stats(heard.subarray(heard.length - Math.round(0.02 * sr))).rms;
      info.peak_last_20ms = stats(heard.subarray(heard.length - Math.round(0.02 * sr))).peak;
      // After the context is closed nothing more comes out: silence follows the last sample.
      const padded = new Float32Array(heard.length + sr);
      padded.set(heard);
      info.click_ratio_at_the_end = clickRatio(padded, sr, heard.length / sr);
      info.rms_in_the_last_second = stats(stretch(heard, sr, heard.length / sr - 1, heard.length / sr)).rms;
      info.attempts = attempt;
      info.recorded_over_wall = heard.length / sr / wall;
      if (info.recorded_over_wall >= 0.8) break;
    }
    return info;
  },
  60000,
);

/**
 * The counter beside a live engine, where messages do reach the processor while it runs: how
 * many counted calls two seconds of sound make with no message, and how many each control
 * message (one a second in a session) and each settings message (one for each move of a
 * control in the panel) makes.
 */
register(
  "live_message_allocations",
  async () => {
    const info = {};
    const settings = defaultsFor("focus");
    const sound = createSound();
    await sound.start({ kind: "focus", settings, volume: 0, seed: 7 });
    if (!(await until(() => sound.status() === "running" && sound.state() !== null, 3000))) {
      info.no_audio_device = true;
      await sound.stop();
      return info;
    }
    const ctx = sound.context();
    await ctx.audioWorklet.addModule(new URL("./alloc-count-worklet.js", import.meta.url));
    const reader = new AudioWorkletNode(ctx, "selftest-alloc-reader", { numberOfInputs: 0, numberOfOutputs: 1 });
    reader.connect(ctx.destination); // it puts out silence; connected so that it is run
    let last = null;
    reader.port.onmessage = (event) => (last = event.data);
    // A report is posted four times a second: after 700 ms the last one covers what came before.
    const counted = async () => {
      await sleep(700);
      return { total: last.total, counts: last.counts };
    };
    const since = (a, b) => {
      const kinds = {};
      for (const [name, n] of Object.entries(b.counts)) if (n !== (a.counts[name] ?? 0)) kinds[name] = n - (a.counts[name] ?? 0);
      return { calls: b.total - a.total, kinds };
    };
    await until(() => last !== null, 3000);
    const start = await counted();
    await sleep(2000);
    const idle = await counted();
    for (let i = 0; i < 40; i++) {
      sound.onMetrics({ in_baseline: false, state: "neither", focus_z: (i % 7) - 3, calm_z: 0 });
      // Few waits: a hidden window's timers come about once a second.
      if (i % 10 === 9) await sleep(40);
    }
    const afterControl = await counted();
    for (let i = 0; i < 20; i++) {
      sound.apply({ ...settings, tone: 0.3 + i / 50, key: i % 5 === 4 ? (i % 12) : settings.key });
      if (i % 5 === 4) await sleep(80);
    }
    const afterSettings = await counted();
    info.seconds_with_no_message = 2.7;
    info.counted_with_no_message = since(start, idle);
    info.control_messages = 40;
    info.counted_for_the_control_messages = since(idle, afterControl);
    info.settings_messages = 20;
    info.counted_for_the_settings_messages = since(afterControl, afterSettings);
    info.counted_per_settings_message = info.counted_for_the_settings_messages.calls / 20;
    info.notes_started = sound.state().notes_started;
    await sound.stop();
    return info;
  },
  90000,
);
