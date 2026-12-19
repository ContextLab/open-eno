// The pad: each chord note is a few slightly detuned oscillators read from wavetables. A chord
// crosses into the next with equal power. Runs inside the layers worklet.
import { DETUNE_HZ, PALETTES, PARTIALS, rollOff } from "../palettes.js";
import { mtof } from "../theory.js";

const TAU = 2 * Math.PI;
const HALF_PI = Math.PI / 2;
/** Samples in one cycle of a wavetable. */
const TABLE = 2048;
/** Wavetables per palette, from dull (brightness 0) to bright (1). */
const BRIGHTNESSES = 16;
/** Level of the pad in the mix. */
const LEVEL = 0.11;
/** How many partials a table may hold; a high note uses a table whose partials all fit. */
const PARTIAL_LIMITS = [20, 14, 10, 7, 5, 3, 2, 1];

const SINE = new Float64Array(TABLE);
for (let i = 0; i < TABLE; i++) SINE[i] = Math.sin((TAU * i) / TABLE);

const hold = (x, lo, hi) => Math.max(lo, Math.min(hi, x));

/** How many tables exist, and how many of them were built while a block was being made. */
export const tableCounts = { ready: 0, built_in_process: 0 };
let inProcess = false;
/** The layers processor says when it is inside its audio callback. */
export const markProcess = (on) => {
  inProcess = on;
};

/**
 * The 16 tables of a palette using its first `limit` partials. Partial n has the palette's
 * weight times exp(-(n - 1) rollOff(b)) at brightness b; each table has RMS 0.5.
 */
function buildTables(partials, limit) {
  tableCounts.ready += BRIGHTNESSES;
  if (inProcess) tableCounts.built_in_process += BRIGHTNESSES;
  const tables = [];
  for (let b = 0; b < BRIGHTNESSES; b++) {
    const slope = rollOff(b / (BRIGHTNESSES - 1));
    const table = new Float32Array(TABLE + 1);
    const wave = new Float64Array(TABLE);
    let squares = 0;
    for (let i = 0; i < TABLE; i++) {
      let x = 0;
      for (let k = 0; k < Math.min(limit, PARTIALS); k++) {
        if (partials[k] > 0) x += partials[k] * Math.exp(-k * slope) * SINE[((k + 1) * i) % TABLE];
      }
      wave[i] = x;
      squares += x * x;
    }
    const gain = 0.5 / Math.sqrt(squares / TABLE);
    for (let i = 0; i < TABLE; i++) table[i] = wave[i] * gain;
    table[TABLE] = table[0];
    tables.push(table);
  }
  return tables;
}

/**
 * Every table the pad can ask for, built when the module is loaded (before the processor
 * exists, so never inside the audio callback): for each palette, one set of 16 for each
 * partial limit.
 */
const TABLES = {};
for (const name of Object.keys(PALETTES)) {
  TABLES[name] = PARTIAL_LIMITS.map((limit) => buildTables(PALETTES[name].partials, limit));
}

export class Pad {
  /** `random` supplies the detune, the phases and the slow movements of each voice. */
  constructor(sampleRate, random) {
    this.sr = sampleRate;
    this.random = random;
    this.chords = [];
    /** Where between the tables the pad reads now, 0 to 7; follows the brightness. */
    this.position = null;
  }

  /** How many chords are sounding (two while one crosses into the next). */
  get count() {
    return this.chords.length;
  }

  tablesFor(paletteName, hz) {
    let index = PARTIAL_LIMITS.length - 1;
    for (let i = 0; i < PARTIAL_LIMITS.length; i++) {
      if (PARTIAL_LIMITS[i] * hz <= 0.45 * this.sr) {
        index = i;
        break;
      }
    }
    return TABLES[paletteName][index];
  }

  /**
   * Start a chord of the MIDI `notes`, rising over `crossSeconds` while every chord already
   * sounding falls over the same time.
   */
  start(notes, paletteName, crossSeconds) {
    const palette = PALETTES[paletteName];
    const random = this.random;
    const voices = [];
    notes.forEach((midi, j) => {
      const hz = mtof(midi);
      for (let v = 0; v < palette.voices; v++) {
        const offset = v - (palette.voices - 1) / 2;
        // A spread in Hz, the same on every note: see DETUNE_HZ.
        const voiceHz = hz + DETUNE_HZ * (palette.detune * offset + (random() - 0.5) * 2);
        voices.push({
          tables: this.tablesFor(paletteName, voiceHz),
          phase: random(),
          step: voiceHz / this.sr,
          // A slow pitch wobble, 0.07 to 0.2 Hz, depth 0.06 %.
          wobblePhase: random(),
          wobbleHz: 0.07 + 0.13 * random(),
          // A slow swell, period 9 to 17 s, depth 18 %.
          swellPhase: random(),
          swellHz: 1 / (9 + 8 * random()),
          tremoloPhase: random(),
          pan: (j / Math.max(1, notes.length - 1)) * 1.2 - 0.6 + offset * 0.5,
          loud: (330 / hz) ** 0.25 / Math.sqrt(notes.length * palette.voices),
          left: 0,
          right: 0,
        });
      }
    });
    const cross = Math.max(1, Math.round(crossSeconds * this.sr));
    for (const chord of this.chords) {
      if (chord.outLength === 0) chord.outLength = cross;
    }
    this.chords.push({ voices, palette, age: 0, inLength: cross, outAge: 0, outLength: 0 });
  }

  /** Add `n` samples of the pad to `left` and `right`, at the brightness and width given. */
  render(left, right, n, bright, width) {
    // The reading position moves toward the brightness without passing a table inside a block,
    // so one pair of tables serves the whole block and the mix between them is continuous.
    const wanted = hold(bright, 0, 1) * (BRIGHTNESSES - 1);
    const from = this.position ?? wanted;
    let cell = Math.min(BRIGHTNESSES - 2, Math.floor(from));
    if (wanted < from && from === cell && cell > 0) cell -= 1;
    const to = hold(wanted, cell, cell + 1);
    this.position = to;
    const mixFrom = from - cell;
    const mixStep = (to - cell - mixFrom) / n;
    const seconds = n / this.sr;

    for (const chord of this.chords) {
      chord.age += n;
      let envelope = Math.sin(HALF_PI * Math.min(1, chord.age / chord.inLength));
      if (chord.outLength > 0) {
        chord.outAge += n;
        envelope *= Math.cos(HALF_PI * Math.min(1, chord.outAge / chord.outLength));
      }
      const level = LEVEL * chord.palette.pad_level * envelope;
      const tremolo = chord.palette.tremolo;
      for (const voice of chord.voices) {
        voice.wobblePhase += voice.wobbleHz * seconds;
        voice.swellPhase += voice.swellHz * seconds;
        let gain = level * voice.loud * (1 + 0.18 * Math.sin(TAU * voice.swellPhase));
        if (tremolo) {
          voice.tremoloPhase += 0.8 * seconds;
          gain *= 1 + tremolo * Math.sin(TAU * voice.tremoloPhase);
        }
        const angle = ((hold(voice.pan * width, -1, 1) + 1) * Math.PI) / 4;
        const leftTo = gain * Math.cos(angle);
        const rightTo = gain * Math.sin(angle);
        let gl = voice.left;
        let gr = voice.right;
        const glStep = (leftTo - gl) / n;
        const grStep = (rightTo - gr) / n;
        const step = voice.step * (1 + 0.0006 * Math.sin(TAU * voice.wobblePhase));
        const dull = voice.tables[cell];
        const brighter = voice.tables[cell + 1];
        let phase = voice.phase;
        let mix = mixFrom;
        for (let i = 0; i < n; i++) {
          const x = phase * TABLE;
          const j = x | 0;
          const f = x - j;
          const a = dull[j] + (dull[j + 1] - dull[j]) * f;
          const b = brighter[j] + (brighter[j + 1] - brighter[j]) * f;
          const y = a + (b - a) * mix;
          left[i] += y * gl;
          right[i] += y * gr;
          gl += glStep;
          gr += grStep;
          mix += mixStep;
          phase += step;
          if (phase >= 1) phase -= 1;
        }
        voice.phase = phase;
        voice.left = leftTo;
        voice.right = rightTo;
      }
    }
    // A chord that has faded out is dropped; its last block ended at a gain of zero.
    const chords = this.chords;
    let kept = 0;
    for (let i = 0; i < chords.length; i++) {
      const chord = chords[i];
      if (chord.outLength === 0 || chord.outAge < chord.outLength) chords[kept++] = chord;
    }
    chords.length = kept;
  }
}
