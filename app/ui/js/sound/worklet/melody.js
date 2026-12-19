// The melody: notes drawn from the scale on a time grid, each a handful of decaying partials.
// Runs inside the layers worklet.
import { PALETTES } from "../palettes.js";
import { MELODY_ABOVE_PEDAL, melodyPitches, mtof, pedalMidi } from "../theory.js";

const TAU = 2 * Math.PI;
/** Most notes that may sound at once; one more makes the oldest fade over DROP_S. */
export const MOST_NOTES = 24;
const DROP_S = 0.01;
/** Level of the melody in its own output. */
const LEVEL = 0.16;
/** Each voice: longest a note lasts and how long its start takes, in seconds. */
const LENGTH_S = { bell: 6, soft: 3.5, piano: 5, bowl: 18, muted: 1.6 };
const ATTACK_S = { bell: 0.006, soft: 0.006, piano: 0.003, bowl: 0.02, muted: 0.006 };

/** The partials of `voice` for a note at `f` Hz: [frequency, level, decay in seconds]. */
function partials(voice, f, random) {
  const parts = [];
  if (voice === "bell") {
    const ratio = [1, 2, 2.76, 4.07, 5.43, 6.8];
    const level = [1, 0.35, 0.4, 0.22, 0.14, 0.08];
    const decay = [5, 3, 2.2, 1.4, 1, 0.7];
    ratio.forEach((x, i) => parts.push([f * x, level[i], decay[i]]));
  } else if (voice === "piano") {
    for (let k = 1; k <= 6; k++) {
      const fk = f * k * Math.sqrt(1 + 0.0004 * k * k);
      const level = 1 / k ** 1.2;
      const decay = 3.5 / (1 + 0.6 * (k - 1));
      parts.push([fk, level, decay], [fk + 0.4, 0.6 * level, decay]);
    }
  } else if (voice === "bowl") {
    const ratio = [1, 2.71, 5.15, 8.17];
    const level = [1, 0.5, 0.28, 0.12];
    const decay = [16, 9, 5, 2.5];
    ratio.forEach((x, i) => {
      const apart = 0.5 + 2 * random();
      parts.push([f * x, level[i] * 0.6, decay[i]], [f * x + apart, level[i] * 0.5, decay[i] * 0.9]);
    });
  } else if (voice === "muted") {
    for (let k = 1; k <= 5; k++) parts.push([f * k, 1 / k ** 1.3, 0.45 / Math.sqrt(k)]);
  } else {
    for (let k = 1; k <= 6; k++) parts.push([f * k, 1 / k ** 1.6, 2.2 / k ** 0.8]);
  }
  return parts;
}

export class Melody {
  /** `keepNotes` (a test aid) makes `takeKept()` return every note started. */
  constructor(sampleRate, random, keepNotes = false) {
    this.sr = sampleRate;
    this.random = random;
    this.notes = [];
    this.nextStep = 0.5 * sampleRate;
    this.steps = 0;
    this.last = null;
    this.started = 0;
    this.most = 0;
    this.kept = keepNotes ? [] : null;
    this.pitches = null;
    this.pitchesFor = "";
    this.scratch = new Float64Array(128);
  }

  /** Make room for blocks of `n` samples (called when the block size is not the usual 128). */
  resize(n) {
    if (this.scratch.length < n) this.scratch = new Float64Array(n);
  }

  /** How many notes are sounding. */
  get count() {
    let sounding = 0;
    for (const note of this.notes) if (note.wait <= 0) sounding += 1;
    return sounding;
  }

  /** The notes started since the last call (only when notes are kept). */
  takeKept() {
    const kept = this.kept ?? [];
    if (this.kept) this.kept = [];
    return kept;
  }

  /**
   * Start the notes that fall in the block of `n` samples beginning at `frame`. `p` holds the
   * eased properties (`density`, `reg_shift`, `width`, `bright`); `chord` is the sounding chord.
   */
  schedule(frame, n, settings, p, chord) {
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
      const midi = this.choose(s, p, chord);
      const velocity = 0.55 + 0.45 * this.random();
      const pan = (this.random() * 1.4 - 0.7) * p.width;
      this.start(midi, velocity, pan, p.bright, s.palette, offset);
    }
  }

  /**
   * The next note: from the scale, within 7 semitones of the last, weighted toward the last
   * note, toward the register's centre, and 2.5 times toward notes of the sounding chord.
   */
  choose(s, p, chord) {
    const name = `${s.key}/${s.scale}`;
    if (this.pitchesFor !== name) {
      this.pitches = melodyPitches(s);
      this.pitchesFor = name;
    }
    const pitches = this.pitches;
    const centre = pedalMidi(s.key) + MELODY_ABOVE_PEDAL[s.melody_register + 1] + p.reg_shift;
    const nearest = (to) => pitches.reduce((a, b) => (Math.abs(b - to) < Math.abs(a - to) ? b : a));
    if (this.last === null) this.last = nearest(centre);
    const last = this.last;
    const chordTones = new Set(chord.map((m) => ((m % 12) + 12) % 12));
    const choices = pitches.filter((m) => Math.abs(m - last) <= 7 && m !== last);
    if (!choices.length) {
      // The last note lies outside the range (after a change of key): start again at the centre.
      this.last = nearest(centre);
      return this.last;
    }
    const weights = choices.map(
      (m) =>
        Math.exp(-((m - last) ** 2) / 18) * Math.exp(-((m - centre) ** 2) / 50) * (chordTones.has(m % 12) ? 2.5 : 1),
    );
    let draw = this.random() * weights.reduce((a, b) => a + b, 0);
    let chosen = choices[choices.length - 1];
    for (let i = 0; i < choices.length; i++) {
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
    const parts = partials(voice, f, this.random).filter((part) => part[0] < 0.45 * sr);
    const count = parts.length;
    // Each partial is a rotating pair (c, s) that shrinks a little every sample.
    const c = new Float64Array(count);
    const sn = new Float64Array(count);
    const cw = new Float64Array(count);
    const sw = new Float64Array(count);
    parts.forEach(([hz, level, decay], i) => {
      c[i] = level * Math.exp(-i * (1.1 - bright) * (voice === "piano" ? 0.3 : 0.6));
      const shrink = Math.exp(-1 / (decay * sr));
      const w = (TAU * hz) / sr;
      cw[i] = shrink * Math.cos(w);
      sw[i] = shrink * Math.sin(w);
    });
    let wait = offset;
    // One more than the most allowed: the oldest fades out and the new note waits for it.
    const full = this.notes.filter((note) => note.dropAge < 0);
    if (full.length >= MOST_NOTES) {
      full[0].dropAge = 0;
      wait += Math.ceil(DROP_S * sr);
    }
    const angle = ((pan + 1) * Math.PI) / 4;
    this.notes.push({
      c,
      sn,
      cw,
      sw,
      count,
      wait,
      age: 0,
      length: Math.floor(LENGTH_S[voice] * sr),
      attack: Math.max(1, Math.floor(ATTACK_S[voice] * sr)),
      dropAge: -1,
      left: Math.cos(angle),
      right: Math.sin(angle),
      level: velocity * (440 / f) ** 0.3 * palette.melody_level * LEVEL,
    });
    this.started += 1;
    if (this.kept) this.kept.push(midi);
  }

  /** Add `n` samples of the sounding notes to `left` and `right`. */
  render(left, right, n) {
    const sum = this.scratch;
    const sr = this.sr;
    const tail = 0.3 * sr;
    const drop = Math.ceil(DROP_S * sr);
    for (const note of this.notes) {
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
    // A note that has ended is dropped, in place.
    const notes = this.notes;
    let kept = 0;
    for (let i = 0; i < notes.length; i++) {
      const note = notes[i];
      if (note.age < note.length && note.dropAge < drop) notes[kept++] = note;
    }
    notes.length = kept;
  }
}
