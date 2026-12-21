// Sound settings: what each key may hold, the defaults of each session kind, repair of anything
// read from a file, and the mapping from the control value to the properties of the sound.
// Pure functions, shared by the page and the worklet.
import { SCALES, mtof, pedalMidi } from "./theory.js";

export const KINDS = ["focus", "meditation"];
export const FOLLOW_TARGETS = ["brightness", "density", "width", "beat", "bed"];

/**
 * Every settings key and what it may hold. `choice`: one of `values`. `int`: a whole number from
 * `min` to `max`. `number`: any number from `min` to `max` (`step` is the panel's). `flag`: true
 * or false. `flags`: an object with a true or false for each of `values`.
 */
export const RANGES = {
  kind: { type: "choice", values: KINDS },
  palette: { type: "choice", values: ["warm", "glass", "organ", "bowls", "pulse"] },
  key: { type: "int", min: 0, max: 11 },
  scale: { type: "choice", values: Object.keys(SCALES) },
  pad_register: { type: "int", min: -1, max: 1 },
  chord_seconds: { type: "number", min: 8, max: 60, step: 1 },
  tone: { type: "number", min: 0, max: 1, step: 0.01 },
  width: { type: "number", min: 0, max: 1, step: 0.01 },
  reverb: { type: "number", min: 0, max: 1, step: 0.01 },
  melody_on: { type: "flag" },
  melody_density: { type: "number", min: 0, max: 1, step: 0.01 },
  melody_register: { type: "int", min: -1, max: 1 },
  pulse: { type: "choice", values: ["off", "soft"] },
  tempo: { type: "number", min: 50, max: 120, step: 1 },
  pulse_level: { type: "number", min: 0, max: 1, step: 0.01 },
  beat_mode: { type: "choice", values: ["off", "binaural", "isochronic"] },
  beat_hz: { type: "number", min: 1, max: 45, step: 0.5 },
  beat_level: { type: "number", min: 0, max: 1, step: 0.01 },
  bed: { type: "choice", values: ["none", "white", "pink", "brown", "rain", "ocean"] },
  bed_level: { type: "number", min: 0, max: 1, step: 0.01 },
  follow: { type: "number", min: 0, max: 1, step: 0.01 },
  follow_targets: { type: "flags", values: FOLLOW_TARGETS },
};

const allTargets = () => Object.fromEntries(FOLLOW_TARGETS.map((name) => [name, true]));

const DEFAULTS = {
  focus: {
    kind: "focus",
    palette: "warm",
    key: 2,
    scale: "lydian",
    pad_register: 0,
    chord_seconds: 24,
    tone: 0.6,
    width: 0.6,
    reverb: 0.45,
    melody_on: true,
    melody_density: 0.45,
    melody_register: 0,
    pulse: "off",
    tempo: 72,
    pulse_level: 0.4,
    beat_mode: "binaural",
    beat_hz: 16,
    beat_level: 0.5,
    bed: "pink",
    bed_level: 0.25,
    follow: 0.7,
  },
  meditation: {
    kind: "meditation",
    palette: "warm",
    key: 9,
    scale: "dorian",
    pad_register: -1,
    chord_seconds: 32,
    tone: 0.35,
    width: 0.8,
    reverb: 0.65,
    melody_on: true,
    melody_density: 0.25,
    melody_register: -1,
    pulse: "off",
    tempo: 60,
    pulse_level: 0.35,
    beat_mode: "binaural",
    beat_hz: 8,
    beat_level: 0.5,
    bed: "ocean",
    bed_level: 0.3,
    follow: 0.6,
  },
};

/** The default settings of a session kind (a fresh object each time); focus for any other kind. */
export function defaultsFor(kind) {
  const base = DEFAULTS[kind] ?? DEFAULTS.focus;
  return { ...base, follow_targets: allTargets() };
}

/** `value` if it fits `range`, the nearest value that does, or `fallback`. */
function repaired(value, range, fallback) {
  switch (range.type) {
    case "choice":
      return range.values.includes(value) ? value : fallback;
    case "flag":
      return typeof value === "boolean" ? value : fallback;
    case "int":
    case "number": {
      if (typeof value !== "number" || !Number.isFinite(value)) return fallback;
      const held = Math.max(range.min, Math.min(range.max, value));
      return range.type === "int" ? Math.floor(held) : held;
    }
    case "flags": {
      const from = value !== null && typeof value === "object" ? value : {};
      return Object.fromEntries(
        range.values.map((name) => [name, typeof from[name] === "boolean" ? from[name] : fallback[name]]),
      );
    }
    default:
      return fallback;
  }
}

/**
 * Settings that the engine can play, made from anything at all (a preset read from a file, for
 * example). A key that is missing or of the wrong type takes the kind's default; a number out of
 * range is held to the range; a number with a fraction where a whole number belongs is rounded
 * down; a key that is not a settings key is dropped.
 *
 * `kind`, when it is a session kind, is the kind of the result whatever the object says.
 * Without it the object's own kind is kept if valid, and is focus otherwise.
 */
export function normalise(anything, kind) {
  const from = anything !== null && typeof anything === "object" ? anything : {};
  const resultKind = KINDS.includes(kind) ? kind : KINDS.includes(from.kind) ? from.kind : "focus";
  const defaults = defaultsFor(resultKind);
  const out = {};
  for (const [name, range] of Object.entries(RANGES)) {
    out[name] = name === "kind" ? resultKind : repaired(from[name], range, defaults[name]);
  }
  return out;
}

const hold = (x, lo, hi) => Math.max(lo, Math.min(hi, x));

/**
 * The properties of the sound for `settings` at the smoothed control value `c` (0 to 1).
 *
 * `e = (c - 0.5) * follow` is how far the control value pushes; `dir` is +1 in a focus session
 * and -1 in a meditation session. A property moves only when its target is ticked.
 *
 * `targetsInto` writes them into the object `out`: the audio callback keeps one and makes none.
 */
export function targetsInto(out, settings, c) {
  const s = settings;
  const dir = s.kind === "focus" ? 1 : -1;
  const e = (c - 0.5) * s.follow;
  const t = s.follow_targets;
  const bedFactor = t.bed ? hold(1 - dir * e * 1.2, 0.1, 2) : 1;
  out.bright = hold(s.tone + (t.brightness ? dir * e * 0.9 : 0), 0, 1);
  out.density = hold(s.melody_density * (t.density ? 1 + dir * e * 1.6 : 1), 0, 1);
  out.reg_shift = t.brightness ? dir * e * 8 : 0;
  out.width = hold(s.width + (t.width ? e * 0.9 : 0), 0, 1);
  out.beat = hold(s.beat_hz * (t.beat ? 1 + dir * e * 0.25 : 1), 0.5, 50);
  out.bed_gain = s.bed === "none" ? 0 : 10 ** ((-46 + 34 * s.bed_level) / 20) * bedFactor;
  out.pedal_gain = s.beat_level * 0.07;
  out.pulse_gain = s.pulse === "soft" ? s.pulse_level * 0.22 : 0;
  out.f0 = mtof(pedalMidi(s.key));
  out.iso = s.beat_mode === "isochronic" ? 1 : 0;
  out.bin = s.beat_mode === "binaural" ? 1 : 0;
  return out;
}

export function targets(settings, c) {
  return targetsInto({}, settings, c);
}
