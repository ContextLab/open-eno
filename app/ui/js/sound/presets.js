// Presets: named sets of every sound choice. A preset carries the session kind it is for and
// never the volume, so loading one cannot make the sound louder.
import { WORDS } from "../wording.js";
import { defaultsFor, normalise } from "./settings.js";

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
