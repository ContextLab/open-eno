// Offline renders of the sound engine for the checks: the same processors and graph as the app
// plays, rendered by the web view faster than real time into samples that can be measured.
import { createEngine } from "../sound/engine.js";
import { loadWorklets, processorReady } from "../sound/loader.js";
import { sleep } from "./run.js";

/** Frames between two state messages of a processor at `sampleRate` (as the processors count). */
const framesPerPost = (sampleRate) => 128 * Math.max(1, Math.round(sampleRate / 128 / 4));

/**
 * The number of frames to render for `seconds`: enough message periods to cover them, and one
 * more. A message posted in the very last block of a render was seen not to arrive (once in
 * about ten runs), so the renders never rely on it: the messages before it already describe
 * everything that is kept.
 */
export function framesToRender(seconds, sampleRate) {
  const per = framesPerPost(sampleRate);
  return (Math.ceil(Math.round(seconds * sampleRate) / per) + 1) * per;
}

/** How many messages a render of `frames` is sure to deliver: all but the last. */
export const postsToExpect = (frames, sampleRate) => frames / framesPerPost(sampleRate) - 1;

/** Collect a port's messages of `type`; `settled(count)` waits until `count` have arrived. */
export function collect(port, type) {
  const messages = [];
  port.addEventListener("message", (event) => {
    if (event.data?.type === type) messages.push(event.data);
  });
  port.start();
  const settled = async (count) => {
    for (let waited = 0; messages.length < count && waited < 5000; waited += 20) await sleep(20);
    if (messages.length < count) {
      throw new Error(`${messages.length} of ${count} "${type}" messages arrived from the processor`);
    }
    return messages.slice(0, count);
  };
  return { messages, settled };
}

/** A render whose processor began after the context's first frame is not one to measure. */
export function fromTheFirstFrame(message) {
  if (message.started_frame !== 0) {
    throw new Error(`a processor made its first block at frame ${message.started_frame}, not 0`);
  }
}

/** The first `seconds` of each channel of a rendered buffer. */
export function channels(buffer, seconds) {
  const keep = Math.round(seconds * buffer.sampleRate);
  return {
    left: buffer.getChannelData(0).subarray(0, keep),
    right: buffer.getChannelData(1).subarray(0, keep),
  };
}

/**
 * Render the layers processor's dry output alone, straight to an offline destination.
 * `script` is `[{ at_s, settings?, control? }]`. `solo` and `keepNotes` are the processor's test
 * aids. Returns the samples, every state message (`states`) and the last one (`state`).
 */
export async function renderLayers({
  settings,
  control = 0.5,
  seed = 1,
  seconds,
  script = [],
  sampleRate = 48000,
  solo = null,
  keepNotes = false,
}) {
  const frames = framesToRender(seconds, sampleRate);
  const ctx = new OfflineAudioContext(2, frames, sampleRate);
  await loadWorklets(ctx);
  const node = new AudioWorkletNode(ctx, "eno-layers", {
    numberOfInputs: 0,
    numberOfOutputs: 3,
    outputChannelCount: [2, 2, 2],
    processorOptions: { settings, control, seed, script, solo, keep_notes: keepNotes },
  });
  const states = collect(node.port, "state");
  node.connect(ctx.destination, 0);
  await processorReady(node);
  const buffer = await ctx.startRendering();
  const kept = await states.settled(postsToExpect(frames, sampleRate));
  fromTheFirstFrame(kept[0]);
  return { ...channels(buffer, seconds), states: kept, state: kept.at(-1), sampleRate };
}

/**
 * Render the whole engine (layers, delay, reverb, limiter, fade, mute, volume) offline.
 * `script` is `[{ at_s, settings?, control?, volume?, muted?, fade? }]`. Returns the samples,
 * every state message of the layers and level message of the limiter, and the last of each.
 */
export async function renderEngine({
  settings,
  control = 0.5,
  seed = 1,
  volume = 1,
  seconds,
  script = [],
  sampleRate = 48000,
  raw = null,
}) {
  const frames = framesToRender(seconds, sampleRate);
  const ctx = new OfflineAudioContext(2, frames, sampleRate);
  // `raw` hands the engine exactly what the caller gave, a missing volume included.
  const engine = await createEngine(ctx, raw ? { settings, control, seed, script, ...raw } : { settings, control, seed, volume, script });
  const states = collect(engine.nodes.layers.port, "state");
  const levels = collect(engine.nodes.limiter.port, "level");
  const buffer = await ctx.startRendering();
  const posts = postsToExpect(frames, sampleRate);
  const keptStates = await states.settled(posts);
  const keptLevels = await levels.settled(posts);
  fromTheFirstFrame(keptStates[0]);
  fromTheFirstFrame(keptLevels[0]);
  return {
    ...channels(buffer, seconds),
    states: keptStates,
    state: keptStates.at(-1),
    levels: keptLevels,
    level: keptLevels.at(-1),
    sampleRate,
  };
}

/** The first message at or after `t` seconds (the last one if none is that late). */
export const messageAt = (messages, t) => messages.find((m) => m.t >= t - 1e-6) ?? messages.at(-1);

/** The part of `x` from `from_s` to `to_s`. */
export const stretch = (x, sampleRate, from_s, to_s) =>
  x.subarray(Math.round(from_s * sampleRate), Math.round(to_s * sampleRate));

/** Run `jobs` (functions returning promises) a few at a time; returns their results in order. */
export async function inBatches(jobs, size = 6) {
  const results = [];
  for (let i = 0; i < jobs.length; i += size) {
    results.push(...(await Promise.all(jobs.slice(i, i + size).map((job) => job()))));
  }
  return results;
}

/** Record what passes `node` on `ctx`; `samples()` gives everything recorded so far. */
export async function record(ctx, node) {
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

