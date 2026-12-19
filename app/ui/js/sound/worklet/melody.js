// The melody: notes drawn from the scale on a time grid, each a handful of decaying partials.
// Runs inside the layers worklet.
//
// Nothing here makes an array or an object once the processor exists: the notes come from a
// fixed pool, each with room for the most partials any voice has, and the choice of a note
// works in arrays made at the start.
import { PALETTES } from "../palettes.js";
import { MELODY_ABOVE_PEDAL, melodyPitchesInto, mtof, pedalMidi } from "../theory.js";

const TAU = 2 * Math.PI;
/** Most notes that may sound at once; one more makes the oldest fade over DROP_S. */
export const MOST_NOTES = 24;
const DROP_S = 0.01;
/**
 * Notes in the pool: the 24 that may sound, the one that waits for the oldest to fade, and the
 * few that are fading out over DROP_S. If the pool were ever empty the new note would not be
 * started (counted in `skipped`); with one note at most on each step of the grid it never is.
 */
const POOL = 32;
/** Most partials of any voice (the piano's six pairs). */
const MOST_PARTIALS = 12;
/** Most pitches the melody can choose from (MIDI 40 to 99). */
const MOST_PITCHES = 60;
/** Level of the melody in its own output. */
const LEVEL = 0.16;
/** Each voice: longest a note lasts and how long its start takes, in seconds. */
const LENGTH_S = { bell: 6, soft: 3.5, piano: 5, bowl: 18, muted: 1.6 };
const ATTACK_S = { bell: 0.006, soft: 0.006, piano: 0.003, bowl: 0.02, muted: 0.006 };

const BELL_RATIO = [1, 2, 2.76, 4.07, 5.43, 6.8];
const BELL_LEVEL = [1, 0.35, 0.4, 0.22, 0.14, 0.08];
const BELL_DECAY = [5, 3, 2.2, 1.4, 1, 0.7];
const BOWL_RATIO = [1, 2.71, 5.15, 8.17];
const BOWL_LEVEL = [1, 0.5, 0.28, 0.12];
const BOWL_DECAY = [16, 9, 5, 2.5];

/** The partials of the note being started: frequency, level and decay in seconds. */
const PART_HZ = new Float64Array(MOST_PARTIALS);
const PART_LEVEL = new Float64Array(MOST_PARTIALS);
const PART_DECAY = new Float64Array(MOST_PARTIALS);

/** Write the partials of `voice` for a note at `f` Hz into the three arrays; returns how many. */
function partials(voice, f, random) {
  let n = 0;
  if (voice === "bell") {
    for (let i = 0; i < BELL_RATIO.length; i++) {
      PART_HZ[n] = f * BELL_RATIO[i];
      PART_LEVEL[n] = BELL_LEVEL[i];
      PART_DECAY[n] = BELL_DECAY[i];
      n += 1;
    }
  } else if (voice === "piano") {
    for (let k = 1; k <= 6; k++) {
      const fk = f * k * Math.sqrt(1 + 0.0004 * k * k);
      const level = 1 / k ** 1.2;
      const decay = 3.5 / (1 + 0.6 * (k - 1));
      PART_HZ[n] = fk;
      PART_LEVEL[n] = level;
      PART_DECAY[n] = decay;
      PART_HZ[n + 1] = fk + 0.4;
      PART_LEVEL[n + 1] = 0.6 * level;
      PART_DECAY[n + 1] = decay;
      n += 2;
    }
  } else if (voice === "bowl") {
    for (let i = 0; i < BOWL_RATIO.length; i++) {
      const apart = 0.5 + 2 * random();
      PART_HZ[n] = f * BOWL_RATIO[i];
      PART_LEVEL[n] = BOWL_LEVEL[i] * 0.6;
      PART_DECAY[n] = BOWL_DECAY[i];
      PART_HZ[n + 1] = f * BOWL_RATIO[i] + apart;
      PART_LEVEL[n + 1] = BOWL_LEVEL[i] * 0.5;
      PART_DECAY[n + 1] = BOWL_DECAY[i] * 0.9;
      n += 2;
    }
  } else if (voice === "muted") {
    for (let k = 1; k <= 5; k++) {
      PART_HZ[n] = f * k;
      PART_LEVEL[n] = 1 / k ** 1.3;
      PART_DECAY[n] = 0.45 / Math.sqrt(k);
      n += 1;
    }
  } else {
    for (let k = 1; k <= 6; k++) {
      PART_HZ[n] = f * k;
      PART_LEVEL[n] = 1 / k ** 1.6;
      PART_DECAY[n] = 2.2 / k ** 0.8;
      n += 1;
    }
  }
  return n;
}

/** A note of the pool, with room for the most partials. */
function emptyNote() {
  return {
    // Each partial is a rotating pair (c, s) that shrinks a little every sample.
    c: new Float64Array(MOST_PARTIALS),
    sn: new Float64Array(MOST_PARTIALS),
    cw: new Float64Array(MOST_PARTIALS),
    sw: new Float64Array(MOST_PARTIALS),
    count: 0,
    wait: 0,
    age: 0,
    length: 0,
    attack: 1,
    dropAge: -1,
    left: 0,
    right: 0,
    level: 0,
  };
}

const NO_NOTES = Object.freeze([]);

export class Melody {
  /** `keepNotes` (a test aid) makes `takeKept()` return every note started. */
  constructor(sampleRate, random, keepNotes = false) {
    this.sr = sampleRate;
    this.random = random;
    /** The notes in use, oldest first, in the first `noteCount` places; then the spare ones. */
    this.notes = [];
    for (let i = 0; i < POOL; i++) this.notes.push(emptyNote());
    this.noteCount = 0;
    this.nextStep = 0.5 * sampleRate;
    this.steps = 0;
    this.last = null;
    this.started = 0;
    this.skipped = 0;
    this.most = 0;
    this.kept = keepNotes ? [] : null;
    this.pitches = new Float64Array(MOST_PITCHES);
    this.pitchCount = 0;
    this.pitchKey = -1;
    this.pitchScale = "";
    this.choices = new Float64Array(MOST_PITCHES);
    this.weights = new Float64Array(MOST_PITCHES);
    this.scratch = new Float64Array(128);
  }

  /** Make room for blocks of `n` samples (called when the block size is not the usual 128). */
  resize(n) {
    if (this.scratch.length < n) this.scratch = new Float64Array(n);
  }

  /** How many notes are sounding. */
  get count() {
    let sounding = 0;
    for (let i = 0; i < this.noteCount; i++) if (this.notes[i].wait <= 0) sounding += 1;
    return sounding;
  }

  /** The notes started since the last call (only when notes are kept). */
  takeKept() {
    if (!this.kept) return NO_NOTES;
    const kept = this.kept;
    this.kept = [];
    return kept;
  }

  /**
   * Start the notes that fall in the block of `n` samples beginning at `frame`. `p` holds the
   * eased properties (`density`, `reg_shift`, `width`, `bright`); `chord` holds the sounding
   * chord's `chordCount` MIDI notes.
   */
  schedule(frame, n, settings, p, chord, chordCount) {
    const s = settings;
    const step = s.pulse === "soft" ? 30 / s.tempo : s.kind === "focus" ? 0.25 : 0.5;
    while (this.nextStep < frame + n) {
      const offset = Math.max(0, Math.floor(this.nextStep - frame));
      this.nextStep += step * this.sr;
      this.steps += 1;
      if (!s.melody_on) continue;
      let chance = (0.04 + p.density) * step;
      if (this.steps % 4 === 0) chance *= 1.5;
      // With the pulse palette and the pulse on, notes lean onto the beat.
      if (s.palette === "pulse" && s.pulse === "soft") chance *= this.steps % 2 === 0 ? 1.6 : 0.5;
      if (this.random() > chance) continue;
      const midi = this.choose(s, p, chord, chordCount);
      const velocity = 0.55 + 0.45 * this.random();
      const pan = (this.random() * 1.4 - 0.7) * p.width;
      this.start(midi, velocity, pan, p.bright, s.palette, offset);
    }
  }

  /** The pitch of the scale nearest to `to` (the lower of two equally near). */
  nearest(to) {
    const pitches = this.pitches;
    let best = pitches[0];
    for (let i = 1; i < this.pitchCount; i++) {
      if (Math.abs(pitches[i] - to) < Math.abs(best - to)) best = pitches[i];
    }
    return best;
  }

  /**
   * The next note: from the scale, within 7 semitones of the last, weighted toward the last
   * note, toward the register's centre, and 2.5 times toward notes of the sounding chord.
   */
  choose(s, p, chord, chordCount) {
    if (this.pitchKey !== s.key || this.pitchScale !== s.scale) {
      this.pitchCount = melodyPitchesInto(this.pitches, s);
      this.pitchKey = s.key;
      this.pitchScale = s.scale;
    }
    const pitches = this.pitches;
    const choices = this.choices;
    const weights = this.weights;
    const centre = pedalMidi(s.key) + MELODY_ABOVE_PEDAL[s.melody_register + 1] + p.reg_shift;
    if (this.last === null) this.last = this.nearest(centre);
    const last = this.last;
    let count = 0;
    let sum = 0;
    for (let i = 0; i < this.pitchCount; i++) {
      const m = pitches[i];
      if (Math.abs(m - last) > 7 || m === last) continue;
      let inChord = false;
      for (let k = 0; k < chordCount; k++) {
        if ((((chord[k] % 12) + 12) % 12) === m % 12) inChord = true;
      }
      const weight = Math.exp(-((m - last) ** 2) / 18) * Math.exp(-((m - centre) ** 2) / 50) * (inChord ? 2.5 : 1);
      choices[count] = m;
      weights[count] = weight;
      sum += weight;
      count += 1;
    }
    if (!count) {
      // The last note lies outside the range (after a change of key): start again at the centre.
      this.last = this.nearest(centre);
      return this.last;
    }
    let draw = this.random() * sum;
    let chosen = choices[count - 1];
    for (let i = 0; i < count; i++) {
      draw -= weights[i];
      if (draw <= 0) {
        chosen = choices[i];
        break;
      }
    }
    this.last = chosen;
    return chosen;
  }

  start(midi, velocity, pan, bright, paletteName, offset) {
    const palette = PALETTES[paletteName];
    const voice = palette.melody_voice;
    const f = mtof(midi);
    const sr = this.sr;
    // The partials are drawn first, as they always were, so the random numbers keep their order.
    const made = partials(voice, f, this.random);
    if (this.noteCount >= POOL) {
      this.skipped += 1;
      return;
    }
    const note = this.notes[this.noteCount];
    let count = 0;
    for (let i = 0; i < made; i++) {
      if (PART_HZ[i] >= 0.45 * sr) continue;
      note.c[count] = PART_LEVEL[i] * Math.exp(-count * (1.1 - bright) * (voice === "piano" ? 0.3 : 0.6));
      note.sn[count] = 0;
      const shrink = Math.exp(-1 / (PART_DECAY[i] * sr));
      const w = (TAU * PART_HZ[i]) / sr;
      note.cw[count] = shrink * Math.cos(w);
      note.sw[count] = shrink * Math.sin(w);
      count += 1;
    }
    let wait = offset;
    // One more than the most allowed: the oldest fades out and the new note waits for it.
    let sounding = 0;
    let oldest = null;
    for (let i = 0; i < this.noteCount; i++) {
      if (this.notes[i].dropAge >= 0) continue;
      if (oldest === null) oldest = this.notes[i];
      sounding += 1;
    }
    if (sounding >= MOST_NOTES) {
      oldest.dropAge = 0;
      wait += Math.ceil(DROP_S * sr);
    }
    const angle = ((pan + 1) * Math.PI) / 4;
    note.count = count;
    note.wait = wait;
    note.age = 0;
    note.length = Math.floor(LENGTH_S[voice] * sr);
    note.attack = Math.max(1, Math.floor(ATTACK_S[voice] * sr));
    note.dropAge = -1;
    note.left = Math.cos(angle);
    note.right = Math.sin(angle);
    note.level = velocity * (440 / f) ** 0.3 * palette.melody_level * LEVEL;
    this.noteCount += 1;
    this.started += 1;
    if (this.kept) this.keep(midi);
  }

  /** The test aid: remember a note that was started. */
  keep(midi) {
    this.kept.push(midi);
  }

  /** Add `n` samples of the sounding notes to `left` and `right`. */
  render(left, right, n) {
    const sum = this.scratch;
    const sr = this.sr;
    const tail = 0.3 * sr;
    const drop = Math.ceil(DROP_S * sr);
    const notes = this.notes;
    for (let j = 0; j < this.noteCount; j++) {
      const note = notes[j];
      const from = Math.min(n, note.wait);
      note.wait -= from;
      if (from >= n) continue;
      for (let i = from; i < n; i++) sum[i] = 0;
      for (let k = 0; k < note.count; k++) {
        let c = note.c[k];
        let s = note.sn[k];
        const cw = note.cw[k];
        const sw = note.sw[k];
        for (let i = from; i < n; i++) {
          const next = c * cw - s * sw;
          s = c * sw + s * cw;
          c = next;
          sum[i] += s;
        }
        note.c[k] = c;
        note.sn[k] = s;
      }
      let age = note.age;
      let dropAge = note.dropAge;
      for (let i = from; i < n; i++) {
        let e = note.level;
        if (age < note.attack) e *= Math.sin(((Math.PI / 2) * age) / note.attack) ** 2;
        const remaining = note.length - age;
        if (remaining < tail) e *= Math.max(0, remaining) / tail;
        if (dropAge >= 0) {
          e *= Math.max(0, 1 - dropAge / drop);
          dropAge += 1;
        }
        const y = sum[i] * e;
        left[i] += y * note.left;
        right[i] += y * note.right;
        age += 1;
      }
      note.age = age;
      note.dropAge = dropAge;
    }
    this.most = Math.max(this.most, this.count);
    // A note that has ended goes back among the spare ones: the two change places.
    let kept = 0;
    for (let j = 0; j < this.noteCount; j++) {
      const note = notes[j];
      if (note.age < note.length && note.dropAge < drop) {
        notes[j] = notes[kept];
        notes[kept] = note;
        kept += 1;
      }
    }
    this.noteCount = kept;
  }
}
