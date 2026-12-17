// The pad and the pedal tone, measured from offline renders of the layers processor: the
// frequencies in each ear, the beat between them, the chord's notes, and what the control value
// moves. Every render: 10 s, seed 7, melody off, pulse off, no bed, measured from 5 to 9 s.
import { PALETTES, rollOff } from "../sound/palettes.js";
import { defaultsFor } from "../sound/settings.js";
import { chordNotes, mtof, pedalMidi, progression } from "../sound/theory.js";
import { bandDb, centroidHz, envelopeDb, peakHz } from "./measure.js";
import { inBatches, renderLayers, stretch } from "./render.js";
import { expect, register } from "./run.js";

const plain = (kind, changes = {}) => ({
  ...defaultsFor(kind),
  melody_on: false,
  pulse: "off",
  bed: "none",
  ...changes,
});

const CASES = {
  focus_follow0: { settings: plain("focus", { follow: 0 }), control: 0.8 },
  focus_follow0_c02: { settings: plain("focus", { follow: 0 }), control: 0.2 },
  focus_c08: { settings: plain("focus"), control: 0.8 },
  focus_c02: { settings: plain("focus"), control: 0.2 },
  "beat_2.5": { settings: plain("focus", { beat_hz: 2.5 }), control: 0.5 },
  beat_40: { settings: plain("focus", { beat_hz: 40 }), control: 0.5 },
  meditation_follow0: { settings: plain("meditation", { follow: 0 }), control: 0.8 },
  meditation_c08: { settings: plain("meditation"), control: 0.8 },
  meditation_c02: { settings: plain("meditation"), control: 0.2 },
  isochronic10: { settings: plain("focus", { beat_mode: "isochronic", beat_hz: 10 }), control: 0.5 },
  binaural10: { settings: plain("focus", { beat_mode: "binaural", beat_hz: 10 }), control: 0.5 },
  beat_off: { settings: plain("focus", { beat_mode: "off" }), control: 0.5 },
  // The pedal tone by itself, where the pad's own slow beating is out of the measurement.
  isochronic10_pedal_alone: {
    settings: plain("focus", { beat_mode: "isochronic", beat_hz: 10 }),
    control: 0.5,
    solo: "pedal",
  },
  binaural10_pedal_alone: {
    settings: plain("focus", { beat_mode: "binaural", beat_hz: 10 }),
    control: 0.5,
    solo: "pedal",
  },
  focus_follow0_44100: { settings: plain("focus", { follow: 0 }), control: 0.8, sampleRate: 44100 },
};

const cents = (hz, c) => hz * 2 ** (c / 1200);

/** How far each note of the first chord stands above what lies 40 to 80 cents either side. */
function chordDb(x, sr, settings) {
  return chordNotes(settings, progression(settings.scale)[0]).map((midi) => {
    const hz = mtof(midi);
    const at = bandDb(x, sr, cents(hz, -9), cents(hz, 9));
    const below = bandDb(x, sr, cents(hz, -80), cents(hz, -40));
    const above = bandDb(x, sr, cents(hz, 40), cents(hz, 80));
    return at - (below + above) / 2;
  });
}

/**
 * The pad's power-weighted mean partial number at brightness `b`, straight from the rule for the
 * partial weights (not from the wavetables). Every chord note has the same shape, so the pad's
 * centroid at two brightnesses is in the ratio of these.
 */
function meanPartial(paletteName, b) {
  const slope = rollOff(b);
  let total = 0;
  let weighted = 0;
  PALETTES[paletteName].partials.forEach((weight, k) => {
    const power = (weight * Math.exp(-k * slope)) ** 2;
    total += power;
    weighted += (k + 1) * power;
  });
  return weighted / total;
}

async function measureCase({ settings, control, sampleRate = 48000, solo = null }) {
  const r = await renderLayers({ settings, control, seed: 7, seconds: 10, sampleRate, solo });
  const left = stretch(r.left, sampleRate, 5, 9);
  const right = stretch(r.right, sampleRate, 5, 9);
  const mid = Float32Array.from(left, (v, i) => (v + right[i]) / 2);
  const pedal = mtof(pedalMidi(settings.key));
  const lo = pedal - 3;
  const hi = pedal + 1.3 * settings.beat_hz + 3;
  return {
    sample_rate: sampleRate,
    left_hz: peakHz(left, sampleRate, lo, hi),
    right_hz: peakHz(right, sampleRate, lo, hi),
    centroid_hz: centroidHz(mid, sampleRate),
    chord_db: chordDb(mid, sampleRate, settings),
    envelope_db_at_10hz: envelopeDb(left, sampleRate, 10),
    // The level's modulation across the range the beat can be set in, in each ear.
    envelope_db: Object.fromEntries(
      [2.5, 5, 10, 20, 40].map((hz) => [
        String(hz),
        { left: envelopeDb(left, sampleRate, hz), right: envelopeDb(right, sampleRate, hz) },
      ]),
    ),
    bright: r.state.bright,
    beat: r.state.beat,
    control: r.state.control,
    chords: r.state.chords,
  };
}

register(
  "layers_pad_pedal",
  async () => {
    const names = Object.keys(CASES);
    const measured = await inBatches(names.map((name) => () => measureCase(CASES[name])));
    const info = Object.fromEntries(names.map((name, i) => [name, measured[i]]));
    // What the rule for the partials predicts for the pad alone between the two brightnesses.
    info.predicted_pad_centroid_ratio =
      meanPartial("warm", info.focus_c08.bright) / meanPartial("warm", info.focus_c02.bright);
    info.measured_centroid_ratio = info.focus_c08.centroid_hz / info.focus_c02.centroid_hz;
    expect(info.focus_follow0.chords === 1, "one chord should be sounding at the end", info);
    return info;
  },
  90000,
);
