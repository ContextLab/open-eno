// Presets: named sets of every sound choice. A preset carries the session kind it is for and
// never the volume, so loading one cannot make the sound louder.
import { WORDS } from "../wording.js";
import { KINDS, defaultsFor, normalise } from "./settings.js";

const shipped = (id, kind, changes) => ({
  id,
  name: WORDS.sound.presets[id],
  kind,
  settings: normalise({ ...defaultsFor(kind), ...changes }, kind),
});

/** The presets that ship with the app: each is its kind's defaults with a few changes. */
export const SHIPPED = [
  shipped("deep_work", "focus", {}),
  shipped("glass_study", "focus", {
    palette: "glass",
    key: 4,
    scale: "majpent",
    tone: 0.7,
    beat_hz: 18,
    bed: "none",
    melody_density: 0.55,
    melody_register: 1,
  }),
  shipped("light_pulse", "focus", {
    palette: "pulse",
    key: 7,
    scale: "mixolydian",
    pulse: "soft",
    tempo: 84,
    beat_mode: "isochronic",
    beat_hz: 12,
    bed: "rain",
    bed_level: 0.2,
    melody_density: 0.5,
  }),
  shipped("organ_morning", "meditation", {
    palette: "organ",
    key: 5,
    scale: "ionian",
    beat_hz: 10,
    bed: "none",
    tone: 0.45,
    pad_register: 0,
  }),
  shipped("singing_bowls", "meditation", {
    palette: "bowls",
    key: 9,
    scale: "minpent",
    beat_hz: 6,
    bed: "brown",
    bed_level: 0.25,
    melody_density: 0.3,
    melody_register: 0,
    chord_seconds: 40,
  }),
  shipped("night_rain", "meditation", {
    key: 0,
    scale: "aeolian",
    pad_register: -1,
    chord_seconds: 50,
    tone: 0.15,
    width: 0.85,
    reverb: 0.75,
    melody_density: 0.1,
    beat_hz: 3,
    beat_level: 0.4,
    bed: "rain",
    bed_level: 0.4,
    follow: 0.4,
  }),
];

// The user's own presets. `saved` is the array the settings file holds under `sound_presets`:
// `[{ id, name, kind, settings }]`. These functions never touch a file and never change the
// array they are given.

const NAME_MOST = 40;
const sameName = (a, b) => a.trim().toLowerCase() === b.trim().toLowerCase();
const isShippedName = (name) => SHIPPED.some((preset) => sameName(preset.name, name));
const userId = (name) => `user:${name}`;
const validName = (name) => typeof name === "string" && name.trim().length >= 1 && name.trim().length <= NAME_MOST;

/** The presets offered for a session kind: the shipped ones, then the user's. */
export function listPresets(saved, kind) {
  const own = Array.isArray(saved) ? saved : [];
  return [...SHIPPED, ...own].filter((preset) => preset.kind === kind);
}

/**
 * `saved` with `settings` kept under `name` (a new array). A name the user has used is
 * replaced; a shipped preset's name is refused; a name is 1 to 40 characters after trimming.
 */
export function savePreset(saved, name, settings) {
  if (!validName(name)) throw new Error(WORDS.sound.name_length);
  const trimmed = name.trim();
  if (isShippedName(trimmed)) throw new Error(WORDS.sound.shipped_name_taken);
  const kept = normalise(settings);
  const preset = { id: userId(trimmed), name: trimmed, kind: kept.kind, settings: kept };
  const own = Array.isArray(saved) ? saved : [];
  return [...own.filter((p) => !sameName(p.name, trimmed)), preset];
}

/** `saved` without the user's preset `id` (a new array). Shipped presets are not in `saved`. */
export function deletePreset(saved, id) {
  return (Array.isArray(saved) ? saved : []).filter((preset) => preset.id !== id);
}

/**
 * The user's presets from the text of a settings file. Anything unreadable gives `[]`; an entry
 * without a usable name is dropped; every preset's settings are repaired, so whatever comes
 * back can be played.
 */
export function parseSaved(json_text) {
  let list;
  try {
    list = JSON.parse(json_text);
  } catch {
    return [];
  }
  if (!Array.isArray(list)) return [];
  let saved = [];
  for (const entry of list) {
    if (entry === null || typeof entry !== "object" || !validName(entry.name)) continue;
    if (isShippedName(entry.name)) continue;
    const kind = KINDS.includes(entry.kind) ? entry.kind : undefined;
    saved = savePreset(saved, entry.name, normalise(entry.settings, kind));
  }
  return saved;
}
