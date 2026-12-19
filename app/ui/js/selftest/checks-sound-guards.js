// Guards of the engine: no gain after the limiter can raise the level, a volume from a damaged
// file is repaired, the audio callback builds no table, a start that fails leaves no audio
// context open, and a stop soon after a pause still ends in silence.
import { CEILING, DEFAULT_VOLUME, volumeGain } from "../sound/limits.js";
import { defaultsFor } from "../sound/settings.js";
import { createSound } from "../sound/sound.js";
import { clickRatio, stats } from "./measure.js";
import { inBatches, renderEngine, renderLayers, stretch } from "./render.js";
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
    return info;
  },
  60000,
);

/** Record what passes `node` on `ctx`; `samples()` gives everything recorded so far. */
async function record(ctx, node) {
  await ctx.audioWorklet.addModule(new URL("./recorder-worklet.js", import.meta.url));
  const recorder = new AudioWorkletNode(ctx, "selftest-recorder", { numberOfInputs: 1, numberOfOutputs: 1 });
  const blocks = [];
  recorder.port.onmessage = (event) => blocks.push(event.data);
  node.connect(recorder);
  recorder.connect(ctx.destination); // it puts out silence; connected so that it is run
  return () => {
    const all = new Float32Array(blocks.reduce((n, b) => n + b.length, 0));
    let at = 0;
    for (const block of blocks) {
      all.set(block, at);
      at += block.length;
    }
    return all;
  };
}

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
    const sound = createSound();
    await sound.start({ kind: "focus", settings, volume: 0, seed: 7 });
    await until(() => sound.status() === "running" && sound.state() !== null, 3000);
    const ctx = sound.context();
    const sr = ctx.sampleRate;
    const samples = await record(ctx, sound.tap());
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
    return info;
  },
  40000,
);
