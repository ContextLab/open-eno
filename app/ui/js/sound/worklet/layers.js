// The layers processor: it makes every layer of the sound (pad, pedal tone, melody, pulse, bed)
// from the settings and a control value, and eases every change so that nothing jumps.
//
// Three stereo outputs: everything dry; the melody alone; the pad alone (the last two feed the
// delay and the reverb of the graph in engine.js).
import { rng } from "../rng.js";
import { normalise, targets, targetsInto } from "../settings.js";
import { chordNotesInto, progression } from "../theory.js";
import { Bed } from "./bed.js";
import { Melody } from "./melody.js";
import { Pad, markProcess, tableCounts } from "./pad.js";
import { Pedal } from "./pedal.js";
import { Pulse } from "./pulse.js";

/** How much of the melody goes into the dry output. */
const MELODY_DRY = 0.8;

/** Time constant of the control value toward a new reading, in seconds. */
const CONTROL_S = 2;
/** Time constant of the control value back to the middle when there is no reading. */
const NO_READING_S = 6;
/** Time constant with which the sound's properties follow their targets. */
const EASE_S = 1.5;
/** Time constant of a move between beat modes. */
const MODE_S = 0.6;
/** The first chord's fade in, and the cross when the harmony changes at once, in seconds. */
const FIRST_FADE_S = 3;
const CHANGE_CROSS_S = 4;
/** Shortest time between two chords started by changes of the settings. */
const CHANGE_GAP_S = 0.5;
/** A change of any of these starts a new chord at once. */
const HARMONY_KEYS = ["key", "scale", "pad_register", "palette", "kind"];
/** State messages a second. */
const POSTS_A_SECOND = 4;

/** A control value from a message: a number held to 0 to 1, or null for no reading. */
function asControl(value) {
  return typeof value === "number" && Number.isFinite(value) ? Math.max(0, Math.min(1, value)) : null;
}

class Layers extends AudioWorkletProcessor {
  constructor(options) {
    super();
    const given = options?.processorOptions ?? {};
    const seed = Number.isFinite(given.seed) ? given.seed : 1;
    this.settings = normalise(given.settings);
    this.reading = asControl(given.control === undefined ? 0.5 : given.control);
    this.control = this.reading ?? 0.5;
    this.now = targets(this.settings, this.control);
    // What the settings and the control value ask for, written afresh each block.
    this.want = targets(this.settings, this.control);
    // Changes to apply at a set time, for renders that must be repeatable.
    this.script = (Array.isArray(given.script) ? given.script : [])
      .filter((entry) => entry && Number.isFinite(entry.at_s))
      // Repaired here, at the start, so that applying one in the audio callback makes nothing.
      .map((entry) => ({
        frame: Math.ceil(entry.at_s * sampleRate - 1e-6),
        settings: entry.settings === undefined ? undefined : normalise(entry.settings),
        control: entry.control,
      }))
      .sort((a, b) => a.frame - b.frame);
    // Test aids, off in the app: `solo` names the one layer to sound.
    this.solo = typeof given.solo === "string" ? given.solo : null;

    this.pad = new Pad(sampleRate, rng(seed));
    this.pedal = new Pedal(sampleRate);
    // Each layer has its own sequence of random numbers, so that switching one layer on or
    // off leaves the others as they were. `keep_notes` is the second test aid.
    this.melody = new Melody(sampleRate, rng(seed + 101), given.keep_notes === true);
    this.pulse = new Pulse(sampleRate, rng(seed + 202));
    this.bed = new Bed(sampleRate, rng(seed + 303));
    this.melodyLeft = new Float32Array(128);
    this.melodyRight = new Float32Array(128);
    this.padLeft = new Float32Array(128);
    this.padRight = new Float32Array(128);

    this.frames = 0;
    this.blocks = 0;
    this.postEvery = Math.max(1, Math.round(sampleRate / 128 / POSTS_A_SECOND));
    this.chordIndex = 0;
    this.chordStarted = 0;
    this.nextChord = 0;
    this.scriptAt = 0;
    /** The sounding chord: `chordCount` MIDI notes. */
    this.chord = new Float64Array(5);
    this.chordCount = 0;
    /** How often a chord could not start at once because every chord of the pad's pool was in use. */
    this.chordsWaited = 0;
    this.chordWaiting = false;
    /** The state message: one object, filled in afresh each time (the port copies it). */
    this.state = {
      type: "state",
      t: 0,
      control: 0,
      bright: 0,
      density: 0,
      width: 0,
      beat: 0,
      f0: 0,
      chords: 0,
      most_chords: 0,
      chords_waited: 0,
      notes_sounding: 0,
      most_notes: 0,
      notes_started: 0,
      notes_skipped: 0,
      notes: null,
      tables_ready: 0,
      tables_built_in_process: 0,
      started_frame: 0,
      music_t: 0,
    };
    /** The context's frame at the first block this processor was asked for. */
    this.startedFrame = -1;
    this.harmonyChanged = false;
    this.mostChords = 0;
    this.stopped = false;
    this.port.onmessage = (event) => this.message(event.data);
    // The node waits for this before any sound is asked for: see `processorReady`.
    this.port.postMessage({ type: "ready" });
  }

  message(data) {
    if (data?.type === "settings") this.apply(normalise(data.settings));
    else if (data?.type === "control") this.reading = asControl(data.value);
    else if (data?.type === "stop") this.stopped = true;
    // Sent back as it came: the sender then knows every earlier message has been applied.
    else if (data?.type === "ping") this.port.postMessage(data);
  }

  apply(next) {
    const old = this.settings;
    this.settings = next;
    for (let i = 0; i < HARMONY_KEYS.length; i++) {
      if (old[HARMONY_KEYS[i]] !== next[HARMONY_KEYS[i]]) this.harmonyChanged = true;
    }
    if (old.chord_seconds !== next.chord_seconds) {
      this.nextChord = this.chordStarted + Math.round(next.chord_seconds * sampleRate);
    }
  }

  runScript() {
    while (this.scriptAt < this.script.length && currentFrame >= this.script[this.scriptAt].frame) {
      const entry = this.script[this.scriptAt];
      this.scriptAt += 1;
      if (entry.settings !== undefined) this.apply(entry.settings);
      if (entry.control !== undefined) this.reading = asControl(entry.control);
    }
  }

  /**
   * Start the next chord, unless every chord of the pad's pool is in use: then nothing is
   * started and the caller tries again in the next block. Returns whether it started.
   */
  startChord(crossSeconds) {
    if (this.pad.full) {
      if (!this.chordWaiting) this.chordsWaited += 1;
      this.chordWaiting = true;
      return false;
    }
    this.chordWaiting = false;
    const s = this.settings;
    const order = progression(s.scale);
    this.chordCount = chordNotesInto(this.chord, s, order[this.chordIndex % order.length]);
    this.pad.start(this.chord, this.chordCount, s.palette, crossSeconds);
    this.chordIndex += 1;
    this.chordStarted = this.frames;
    this.nextChord = this.frames + Math.round(s.chord_seconds * sampleRate);
    return true;
  }

  /** Buffers for blocks of `n` samples: only ever called if a block is not 128 long. */
  resize(n) {
    this.padLeft = new Float32Array(n);
    this.padRight = new Float32Array(n);
    this.melodyLeft = new Float32Array(n);
    this.melodyRight = new Float32Array(n);
    this.melody.resize(n);
  }

  sounds(layer) {
    return this.solo === null || this.solo === layer;
  }

  process(_inputs, outputs) {
    if (this.stopped) return false;
    markProcess(true);
    if (this.startedFrame < 0) this.startedFrame = currentFrame;
    const dry = outputs[0];
    const melodyOut = outputs[1];
    const padOut = outputs[2];
    const left = dry[0];
    const right = dry[1] ?? dry[0];
    const n = left.length;
    this.runScript();

    // The control value eases toward the reading, or back to the middle when there is none.
    const seconds = n / sampleRate;
    const toward = this.reading ?? 0.5;
    const controlS = this.reading === null ? NO_READING_S : CONTROL_S;
    this.control += (toward - this.control) * (1 - Math.exp(-seconds / controlS));

    // The properties of the sound ease toward what the settings and the control value ask.
    const want = targetsInto(this.want, this.settings, this.control);
    const ease = 1 - Math.exp(-seconds / EASE_S);
    const easeMode = 1 - Math.exp(-seconds / MODE_S);
    const p = this.now;
    for (const name in want) {
      p[name] += (want[name] - p[name]) * (name === "iso" || name === "bin" ? easeMode : ease);
    }

    // Chords: the first fades in; each later one crosses with the one before.
    const s = this.settings;
    if (this.harmonyChanged && this.frames >= this.chordStarted + CHANGE_GAP_S * sampleRate) {
      if (this.startChord(CHANGE_CROSS_S)) this.harmonyChanged = false;
    } else if (this.frames >= this.nextChord) {
      this.startChord(this.pad.count ? Math.min(0.45 * s.chord_seconds, 14) : FIRST_FADE_S);
    }
    this.mostChords = Math.max(this.mostChords, this.pad.count);

    if (this.padLeft.length !== n) this.resize(n);
    const padLeft = this.padLeft;
    const padRight = this.padRight;
    padLeft.fill(0);
    padRight.fill(0);
    this.pad.render(padLeft, padRight, n, p.bright, p.width);
    if (this.sounds("pad")) {
      for (let i = 0; i < n; i++) {
        left[i] += padLeft[i];
        right[i] += padRight[i];
      }
      if (padOut?.length) {
        padOut[0].set(padLeft);
        (padOut[1] ?? padOut[0]).set(padRight);
      }
    }
    if (this.sounds("pedal")) this.pedal.render(left, right, n, p);

    const melodyLeft = this.melodyLeft;
    const melodyRight = this.melodyRight;
    melodyLeft.fill(0);
    melodyRight.fill(0);
    this.melody.schedule(this.frames, n, s, p, this.chord, this.chordCount);
    this.melody.render(melodyLeft, melodyRight, n);
    if (this.sounds("melody")) {
      for (let i = 0; i < n; i++) {
        left[i] += melodyLeft[i] * MELODY_DRY;
        right[i] += melodyRight[i] * MELODY_DRY;
      }
      if (melodyOut?.length) {
        melodyOut[0].set(melodyLeft);
        (melodyOut[1] ?? melodyOut[0]).set(melodyRight);
      }
    }

    this.pulse.schedule(this.frames, n, s, p.f0);
    if (this.sounds("pulse")) this.pulse.render(left, right, n, p.pulse_gain);
    if (this.sounds("bed")) this.bed.render(left, right, n, s.bed, p.bed_gain);

    this.frames += n;
    this.blocks += 1;
    if (this.blocks % this.postEvery === 0) {
      const state = this.state;
      state.t = (currentFrame + n) / sampleRate;
      state.control = this.control;
      state.bright = p.bright;
      state.density = p.density;
      state.width = p.width;
      state.beat = p.beat;
      state.f0 = p.f0;
      state.chords = this.pad.count;
      state.most_chords = this.mostChords;
      state.notes_sounding = this.melody.count;
      state.most_notes = this.melody.most;
      state.notes_started = this.melody.started;
      state.notes = this.melody.takeKept();
      state.tables_ready = tableCounts.ready;
      state.tables_built_in_process = tableCounts.built_in_process;
      state.started_frame = this.startedFrame;
      // The music's own time: the frames this processor has made.
      state.music_t = this.frames / sampleRate;
      state.chords_waited = this.chordsWaited;
      state.notes_skipped = this.melody.skipped;
      this.port.postMessage(state);
    }
    markProcess(false);
    return true;
  }
}

registerProcessor("eno-layers", Layers);
