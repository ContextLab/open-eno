// The sound rules on cases whose answer is known: notes, the mapping from the control value,
// seeded random numbers, and the repair of damaged settings.
import { rng } from "../sound/rng.js";
import { RANGES, defaultsFor, normalise, targets } from "../sound/settings.js";
import { chordNotes, melodyPitches, mtof, pedalMidi, progression } from "../sound/theory.js";
import { expect, register } from "./run.js";

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

/** Whether every number in `settings` is finite and every key is a settings key. */
function wellFormed(settings) {
  const keys = Object.keys(settings);
  if (!same(keys, Object.keys(RANGES))) return false;
  return keys.every((k) => typeof settings[k] !== "number" || Number.isFinite(settings[k]));
}

/**
 * Whether `normalise(damaged, kind)` is the kind's defaults except for `expected` (the keys the
 * damage should have left with a value of their own).
 */
function repairedTo(damaged, kind, expected = {}) {
  const got = normalise(damaged, kind);
  return wellFormed(got) && same(got, { ...defaultsFor(kind), ...expected });
}

register("sound_rules", async () => {
  const focus = defaultsFor("focus");
  const meditation = defaultsFor("meditation");
  const a = rng(7);
  const b = rng(7);
  const c = rng(8);
  const first = Array.from({ length: 1000 }, () => a());
  const again = Array.from({ length: 1000 }, () => b());
  const other = Array.from({ length: 1000 }, () => c());
  const allOn = focus.follow_targets;

  // Each damaged object must come back as the defaults in the damaged keys, untouched elsewhere.
  const damaged = {};
  for (const kind of ["focus", "meditation"]) {
    damaged[`${kind}_null`] = repairedTo(null, kind);
    damaged[`${kind}_empty`] = repairedTo({}, kind);
    damaged[`${kind}_tone_nan`] = repairedTo({ reverb: 0.2, tone: NaN }, kind, { reverb: 0.2 });
    damaged[`${kind}_tone_string`] = repairedTo({ reverb: 0.2, tone: "bright" }, kind, { reverb: 0.2 });
    damaged[`${kind}_beat_hz_4000`] = repairedTo({ beat_hz: 4000 }, kind, { beat_hz: 45 });
    damaged[`${kind}_beat_hz_minus_1`] = repairedTo({ beat_hz: -1 }, kind, { beat_hz: 1 });
    damaged[`${kind}_palette_unknown`] = repairedTo({ palette: "trumpet", bed: "rain" }, kind, { bed: "rain" });
    damaged[`${kind}_follow_targets_string`] = repairedTo({ follow_targets: "all" }, kind);
    damaged[`${kind}_key_with_fraction`] = repairedTo({ key: 2.5 }, kind, { key: 2 });
    damaged[`${kind}_extra_key`] = repairedTo({ tone: 0.2, loudness: 11, volume: 1 }, kind, { tone: 0.2 });
    damaged[`${kind}_one_target_damaged`] = repairedTo({ follow_targets: { beat: false, bed: 3 } }, kind, {
      follow_targets: { ...allOn, beat: false },
    });
    damaged[`${kind}_infinite_number`] = repairedTo({ chord_seconds: Infinity, tempo: -Infinity }, kind);
    damaged[`${kind}_array`] = repairedTo([1, 2, 3], kind);
    damaged[`${kind}_number`] = repairedTo(7, kind);
  }
  // The kind asked for wins over the object's own; without one the object's kind is kept.
  damaged.kind_argument_wins = normalise({ kind: "meditation" }, "focus").kind === "focus";
  damaged.own_kind_kept = same(normalise({ kind: "meditation" }), meditation);
  damaged.unknown_kind_is_focus = same(normalise({ kind: "sleep" }), focus);

  const valid = {
    ...meditation,
    palette: "bowls",
    key: 11,
    scale: "minpent",
    pad_register: 1,
    chord_seconds: 8,
    tone: 0,
    width: 1,
    melody_on: false,
    pulse: "soft",
    tempo: 120,
    beat_mode: "isochronic",
    beat_hz: 45,
    bed: "none",
    follow: 0,
    follow_targets: { brightness: false, density: true, width: false, beat: true, bed: false },
  };

  const info = {
    a4_hz: mtof(69),
    focus_pedal_midi: pedalMidi(focus.key),
    meditation_pedal_midi: pedalMidi(meditation.key),
    focus_first_chord: chordNotes(focus, progression(focus.scale)[0]),
    meditation_first_chord: chordNotes(meditation, progression(meditation.scale)[0]),
    focus_second_chord: chordNotes(focus, progression(focus.scale)[1]),
    focus_melody_pitches: melodyPitches(focus).length,
    focus_beat_at_c08: targets(focus, 0.8).beat,
    focus_beat_at_c02: targets(focus, 0.2).beat,
    focus_bright_at_c08: targets(focus, 0.8).bright,
    meditation_bright_at_c08: targets(meditation, 0.8).bright,
    focus_beat_follow_0_at_c08: targets({ ...focus, follow: 0 }, 0.8).beat,
    focus_beat_target_off_at_c08: targets({ ...focus, follow_targets: { ...allOn, beat: false } }, 0.8).beat,
    focus_density_at_c08: targets(focus, 0.8).density,
    focus_targets_at_c05: targets(focus, 0.5),
    same_seed_same_numbers:
      same(first, again) && !same(first, other) && first.every((v) => v >= 0 && v < 1) && new Set(first).size > 990,
    damaged,
    damaged_settings_normalised: Object.values(damaged).every((ok) => ok === true),
    normalise_keeps_valid_settings:
      same(normalise(focus, "focus"), focus) &&
      same(normalise(meditation, "meditation"), meditation) &&
      same(normalise(valid, "meditation"), valid) &&
      same(normalise(valid), valid),
  };
  expect(info.a4_hz === 440, "A4 is not 440 Hz", info);
  return info;
});
