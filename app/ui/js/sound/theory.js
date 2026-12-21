// Notes: scales, chord order, the pedal note, chords and the melody's pitches.
// Pure functions of the settings, shared by the page and the worklet.

/** Scales, in semitones above the key. */
export const SCALES = {
  ionian: [0, 2, 4, 5, 7, 9, 11],
  lydian: [0, 2, 4, 6, 7, 9, 11],
  mixolydian: [0, 2, 4, 5, 7, 9, 10],
  dorian: [0, 2, 3, 5, 7, 9, 10],
  aeolian: [0, 2, 3, 5, 7, 8, 10],
  majpent: [0, 2, 4, 7, 9],
  minpent: [0, 3, 5, 7, 10],
};

/** The seven-note scale a five-note scale takes its chords from. */
const PARENT = { majpent: "ionian", minpent: "aeolian" };

/** Chord order of each seven-note scale, as scale degrees from 0, repeating. */
export const PROGRESSIONS = {
  ionian: [0, 5, 3, 1],
  lydian: [0, 1, 5, 2],
  mixolydian: [0, 6, 3, 4],
  dorian: [0, 3, 6, 2],
  aeolian: [0, 5, 2, 6],
};

/** The seven-note scale the chords of `scale` come from. */
export const parentScale = (scale) => PARENT[scale] ?? scale;

/** The chord order for `scale`. */
export const progression = (scale) => PROGRESSIONS[parentScale(scale)];

/** Frequency in Hz of MIDI note `m`. */
export const mtof = (m) => 440 * 2 ** ((m - 69) / 12);

/** The pedal note for `key` (0 is C): between MIDI 43 and 54, so 98 to 185 Hz. */
export function pedalMidi(key) {
  const m = 36 + key;
  return m < 43 ? m + 12 : m;
}

/** Lowest allowed chord root above the pedal, by pad register -1, 0, 1. */
const PAD_ABOVE_PEDAL = [7, 12, 19];

/**
 * The MIDI notes of the chord on scale degree `degree`: scale steps d, d+2, d+4, d+6 and d+8 of
 * the parent scale, the last only when it lies a whole tone above the chord's root. The root is
 * the lowest note of its pitch class at or above the register's floor.
 */
export function chordNotes(settings, degree) {
  const out = [0, 0, 0, 0, 0];
  out.length = chordNotesInto(out, settings, degree);
  return out;
}

/** Semitones above the key of step `d` of `scale`, counting on past the octave. */
function above(scale, d) {
  return scale[d % scale.length] + 12 * Math.floor(d / scale.length);
}

/**
 * As `chordNotes`, written into `out` (room for 5); returns how many notes. It makes nothing,
 * so the audio callback can call it.
 */
export function chordNotesInto(out, settings, degree) {
  const scale = SCALES[parentScale(settings.scale)];
  const n = scale.length;
  const floor = pedalMidi(settings.key) + PAD_ABOVE_PEDAL[settings.pad_register + 1];
  let root = settings.key + scale[degree % n];
  while (root < floor) root += 12;
  const base = root - scale[degree % n];
  let count = 0;
  for (let step = 0; step <= 8; step += 2) {
    if (step === 8 && above(scale, degree + 1) - above(scale, degree) !== 2) continue;
    out[count] = base + above(scale, degree + step);
    count += 1;
  }
  return count;
}

/** Every MIDI note from 40 to 99 that is in the settings' scale. */
export function melodyPitches(settings) {
  const out = new Array(60).fill(0);
  out.length = melodyPitchesInto(out, settings);
  return out;
}

/** As `melodyPitches`, written into `out` (room for 60); returns how many. It makes nothing. */
export function melodyPitchesInto(out, settings) {
  const scale = SCALES[settings.scale];
  let count = 0;
  for (let m = 40; m < 100; m++) {
    const degree = (((m - settings.key) % 12) + 12) % 12;
    for (let i = 0; i < scale.length; i++) {
      if (scale[i] === degree) {
        out[count] = m;
        count += 1;
        break;
      }
    }
  }
  return count;
}

/** Centre of the melody above the pedal, by melody register -1, 0, 1. */
export const MELODY_ABOVE_PEDAL = [22, 29, 36];
