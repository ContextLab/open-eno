// The sound graph on an audio context, live or offline:
//
//   layers (dry, melody, pad) -> delay on the melody -> reverb -> sum -> high-pass at 35 Hz
//   -> limiter -> session fade -> mute -> volume -> output
//
// Everything after the limiter only lowers the level, so the limiter's ceiling holds at the
// output whatever the settings. The three gains there are each at most 1 by construction:
// the fade and the mute move through `line`, which holds every target to 0 to 1, and the
// volume is only ever set from `volumeGain`, which is at most 1.
import { DEFAULT_VOLUME, FADE_IN_S, FLOOR_GAIN, volumeGain } from "./limits.js";
import { loadWorklets, processorReady } from "./loader.js";
import { impulse } from "./reverb.js";
import { normalise } from "./settings.js";

const REVERB_S = 4.5;
const REVERB_SEED = 99;
const MUTE_S = 0.05;
/** Time constants with which the volume, the reverb level and the delay time move. */
const VOLUME_S = 0.03;
const REVERB_MOVE_S = 0.5;
const DELAY_MOVE_S = 0.3;

/** The delay time for the settings: three steps of the melody's grid. */
function delaySeconds(s) {
  const step = s.pulse === "soft" ? 30 / s.tempo : s.kind === "focus" ? 0.25 : 0.5;
  return Math.min(2.5, 3 * step);
}

/** `x` held to 0 to 1, or null when it is not a finite number. */
const unit = (x) => (typeof x === "number" && Number.isFinite(x) ? Math.max(0, Math.min(1, x)) : null);

/**
 * A gain from 0 to 1 that moves along straight lines. It remembers its last move, so a new
 * move starts from where the gain is at that moment, wherever the last one had got to. A
 * target outside 0 to 1 is held to that range and one that is not a number is ignored, so
 * no caller can make this gain raise the level.
 */
function line(param, start) {
  const value = unit(start) ?? 0;
  let move = { t0: 0, t1: 0, from: value, to: value };
  param.value = value;
  const at = (t) => {
    if (t >= move.t1) return move.to;
    if (t <= move.t0) return move.from;
    return move.from + ((move.to - move.from) * (t - move.t0)) / (move.t1 - move.t0);
  };
  return {
    at,
    /** Move to `to`, starting at time `t` and taking `seconds`. */
    to(target, t, length) {
      const to = unit(target);
      if (to === null) return;
      const seconds = Number.isFinite(length) && length > 0 ? length : 0;
      const from = at(t);
      param.cancelScheduledValues(t);
      param.setValueAtTime(from, t);
      if (seconds > 0) param.linearRampToValueAtTime(to, t + seconds);
      else param.setValueAtTime(to, t);
      move = { t0: t, t1: t + seconds, from, to };
    },
  };
}

/**
 * Build the engine on `ctx`. It starts silent and fades in over FADE_IN_S.
 *
 * `settings` may be anything; it is repaired first. `script` is for renders that must be
 * repeatable: `[{ at_s, settings?, control?, volume?, muted?, fade?: [level, seconds] }]`, each
 * applied at `at_s` of the context's clock.
 */
export async function createEngine(
  ctx,
  { settings, control = 0.5, seed = 1, volume = DEFAULT_VOLUME, script = [], floor = 0 } = {},
) {
  await loadWorklets(ctx);
  let current = normalise(settings);
  const entries = (Array.isArray(script) ? script : []).filter((e) => e && Number.isFinite(e.at_s));

  const layers = new AudioWorkletNode(ctx, "eno-layers", {
    numberOfInputs: 0,
    numberOfOutputs: 3,
    outputChannelCount: [2, 2, 2],
    processorOptions: {
      settings: current,
      control,
      seed,
      script: entries
        .filter((e) => e.settings !== undefined || e.control !== undefined)
        .map((e) => ({
          at_s: e.at_s,
          ...(e.settings !== undefined ? { settings: normalise(e.settings) } : {}),
          ...(e.control !== undefined ? { control: e.control } : {}),
        })),
    },
  });
  const limiter = new AudioWorkletNode(ctx, "eno-limiter", {
    numberOfInputs: 1,
    numberOfOutputs: 1,
    outputChannelCount: [2],
    channelCount: 2,
    channelCountMode: "explicit",
    channelInterpretation: "speakers",
  });
  // Both processors exist before the graph is joined and the fade begins.
  await Promise.all([processorReady(layers), processorReady(limiter)]);

  // The delay: the melody, summed to one channel, bounces between the ears, darker each time.
  const split = ctx.createChannelSplitter(2);
  const delayIn = ctx.createGain();
  delayIn.gain.value = 0.5;
  const delayA = ctx.createDelay(3);
  const delayB = ctx.createDelay(3);
  const darkA = ctx.createBiquadFilter();
  const darkB = ctx.createBiquadFilter();
  darkA.type = darkB.type = "lowpass";
  darkA.frequency.value = 3200;
  darkB.frequency.value = 2600;
  const backA = ctx.createGain();
  const backB = ctx.createGain();
  backA.gain.value = backB.gain.value = 0.42;
  const merge = ctx.createChannelMerger(2);
  const delayOut = ctx.createGain();
  delayOut.gain.value = 0.35;
  delayA.delayTime.value = delayB.delayTime.value = delaySeconds(current);
  layers.connect(split, 1);
  split.connect(delayIn, 0);
  split.connect(delayIn, 1);
  delayIn.connect(delayA);
  delayA.connect(darkA);
  darkA.connect(backA);
  backA.connect(delayB);
  delayB.connect(darkB);
  darkB.connect(backB);
  backB.connect(delayA);
  darkA.connect(merge, 0, 0);
  darkB.connect(merge, 0, 1);
  merge.connect(delayOut);

  // The reverb: fed by the melody, the delay and some of the pad.
  const reverbIn = ctx.createGain();
  const melodySend = ctx.createGain();
  melodySend.gain.value = 0.9;
  const padSend = ctx.createGain();
  padSend.gain.value = 0.3;
  const convolver = ctx.createConvolver();
  convolver.normalize = false;
  convolver.buffer = impulse(ctx, REVERB_S, REVERB_SEED);
  const reverbOut = ctx.createGain();
  reverbOut.gain.value = 0.9 * current.reverb;
  layers.connect(melodySend, 1);
  layers.connect(padSend, 2);
  melodySend.connect(reverbIn);
  padSend.connect(reverbIn);
  delayOut.connect(reverbIn);
  reverbIn.connect(convolver);
  convolver.connect(reverbOut);

  // The sum (gain 1: the limiter is a guard, not part of the sound), then the way out.
  const sum = ctx.createGain();
  sum.gain.value = 1;
  layers.connect(sum, 0);
  delayOut.connect(sum);
  reverbOut.connect(sum);
  const highPass = ctx.createBiquadFilter();
  highPass.type = "highpass";
  highPass.frequency.value = 35;
  highPass.Q.value = 0.6;
  // The floor a session asks for (see FLOOR_GAIN): never more than that constant, whoever asks,
  // and none by default. The volume leaves room for it, so the two together never pass 1.
  const floorValue = Number.isFinite(floor) ? Math.min(Math.max(floor, 0), FLOOR_GAIN) : 0;
  const room = 1 - floorValue;
  const fadeGain = ctx.createGain();
  const muteGain = ctx.createGain();
  const volumeNode = ctx.createGain();
  sum.connect(highPass);
  highPass.connect(limiter);
  limiter.connect(fadeGain);
  fadeGain.connect(muteGain);
  muteGain.connect(volumeNode);
  volumeNode.connect(ctx.destination);
  // Muted or at volume 0, the output is then the floor and not digital zero.
  if (floorValue > 0) {
    const floorGain = ctx.createGain();
    floorGain.gain.value = floorValue;
    limiter.connect(floorGain);
    floorGain.connect(ctx.destination);
  }

  const start = ctx.currentTime;
  const fade = line(fadeGain.gain, 0);
  fade.to(1, start, FADE_IN_S);
  const mute = line(muteGain.gain, 1);
  volumeNode.gain.value = volumeGain(volume) * room;

  const graphFollows = (s, t) => {
    reverbOut.gain.setTargetAtTime(0.9 * s.reverb, t, REVERB_MOVE_S);
    const seconds = delaySeconds(s);
    delayA.delayTime.setTargetAtTime(seconds, t, DELAY_MOVE_S);
    delayB.delayTime.setTargetAtTime(seconds, t, DELAY_MOVE_S);
  };
  const volumeAt = (v, t) => volumeNode.gain.setTargetAtTime(volumeGain(v) * room, t, VOLUME_S);
  const mutedAt = (on, t) => mute.to(on ? 0 : 1, t, MUTE_S);

  for (const e of [...entries].sort((a, b) => a.at_s - b.at_s)) {
    if (e.settings !== undefined) graphFollows(normalise(e.settings), e.at_s);
    if (e.volume !== undefined) volumeAt(e.volume, e.at_s);
    if (typeof e.muted === "boolean") mutedAt(e.muted, e.at_s);
    if (Array.isArray(e.fade)) fade.to(e.fade[0], e.at_s, e.fade[1]);
  }

  let lastState = null;
  let pings = 0;
  let lastLevel = null;
  layers.port.addEventListener("message", (event) => {
    if (event.data?.type === "state") lastState = event.data;
  });
  limiter.port.addEventListener("message", (event) => {
    if (event.data?.type === "level") lastLevel = event.data;
  });
  layers.port.start();
  limiter.port.start();

  const nodes = [
    layers, limiter, split, delayIn, delayA, delayB, darkA, darkB, backA, backB, merge, delayOut,
    reverbIn, melodySend, padSend, convolver, reverbOut, sum, highPass, fadeGain, muteGain, volumeNode,
  ];

  return {
    /**
     * The two processors, and the last node before the volume control (after the fade and the
     * mute), for meters and for the checks.
     */
    nodes: { layers, limiter, beforeVolume: muteGain },
    /** The settings in force, repaired. */
    settings: () => current,
    apply(next) {
      current = normalise(next);
      layers.port.postMessage({ type: "settings", settings: current });
      graphFollows(current, ctx.currentTime);
    },
    /** A control value from 0 to 1, or null when there is no reading. */
    /** Resolves when the processor has applied every message sent to it so far. */
    settled(ms = 20000) {
      return new Promise((resolve, reject) => {
        const id = (pings += 1);
        const timer = setTimeout(() => {
          layers.port.removeEventListener("message", heard);
          reject(new Error("the audio processor did not answer in time"));
        }, ms);
        function heard(event) {
          if (event.data?.type !== "ping" || event.data.id !== id) return;
          clearTimeout(timer);
          layers.port.removeEventListener("message", heard);
          resolve();
        }
        layers.port.addEventListener("message", heard);
        layers.port.postMessage({ type: "ping", id });
      });
    },
    setControl(value) {
      layers.port.postMessage({ type: "control", value });
    },
    setVolume(v) {
      volumeAt(v, ctx.currentTime);
    },
    setMuted(on) {
      mutedAt(Boolean(on), ctx.currentTime);
    },
    /** Move the session's own gain (0 to 1, apart from the volume) to `level` over `seconds`. */
    fadeTo(level, seconds) {
      fade.to(level, ctx.currentTime, seconds);
    },
    /** Where the session's own gain is now, 0 to 1. */
    fadeLevel: () => fade.at(ctx.currentTime),
    /** The last state message of the layers and level message of the limiter, or null. */
    state: () => lastState,
    level: () => lastLevel,
    dispose() {
      layers.port.postMessage({ type: "stop" });
      limiter.port.postMessage({ type: "stop" });
      for (const node of nodes) node.disconnect();
    },
  };
}
