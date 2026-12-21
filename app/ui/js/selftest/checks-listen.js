// The listening page: half a minute of each shipped preset, rendered by the real engine at the
// default volume and saved as a WAV file, so that a person can listen to what the app makes.
// While a preset renders, the sound panel on the page shows that preset's settings.
import { createSoundPanel } from "../sound/panel.js";
import { SHIPPED } from "../sound/presets.js";
import { db, stats } from "./measure.js";
import { renderEngine } from "./render.js";
import { expect, invoke, register, sleep } from "./run.js";

const SR = 48000;
const SECONDS = 30;
const VOLUME = 0.4;
/** The control value during the file: no change, then high from 10 s, then low from 20 s. */
const SCRIPT = [
  { at_s: 10, control: 1 },
  { at_s: 20, control: 0 },
];

/** A 16-bit stereo WAV file of two channels of samples between -1 and 1. */
function wav(left, right, sampleRate) {
  const frames = left.length;
  const bytes = new Uint8Array(44 + frames * 4);
  const view = new DataView(bytes.buffer);
  const text = (at, word) => [...word].forEach((letter, i) => view.setUint8(at + i, letter.charCodeAt(0)));
  text(0, "RIFF");
  view.setUint32(4, 36 + frames * 4, true);
  text(8, "WAVE");
  text(12, "fmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true); // whole numbers, not compressed
  view.setUint16(22, 2, true);
  view.setUint32(24, sampleRate, true);
  view.setUint32(28, sampleRate * 4, true);
  view.setUint16(32, 4, true);
  view.setUint16(34, 16, true);
  text(36, "data");
  view.setUint32(40, frames * 4, true);
  const whole = (x) => Math.max(-32767, Math.min(32767, Math.round(x * 32767)));
  for (let i = 0; i < frames; i += 1) {
    view.setInt16(44 + i * 4, whole(left[i]), true);
    view.setInt16(46 + i * 4, whole(right[i]), true);
  }
  return bytes;
}

/** Bytes as base64, a piece at a time (a multiple of three bytes, so the pieces join). */
function base64(bytes) {
  const parts = [];
  for (let i = 0; i < bytes.length; i += 30000) {
    parts.push(btoa(String.fromCharCode(...bytes.subarray(i, i + 30000))));
  }
  return parts.join("");
}

const refused = (promise) =>
  promise.then(
    () => false,
    () => true,
  );

register(
  "listen_renders",
  async () => {
    const info = { seconds: SECONDS, volume: VOLUME, control: SCRIPT, files: [] };
    const mount = document.getElementById("sound-panel-mount");
    const first = SHIPPED[0];
    const panel = createSoundPanel(mount, { kind: first.kind, settings: first.settings, volume: VOLUME });
    for (const preset of SHIPPED) {
      panel.set({ settings: preset.settings });
      await sleep(50); // let the page draw the panel before the render takes the time
      const r = await renderEngine({
        settings: preset.settings,
        seed: 7,
        volume: VOLUME,
        seconds: SECONDS,
        script: SCRIPT,
      });
      const bytes = wav(r.left, r.right, SR);
      const written = await invoke("selftest_save_wav", { name: preset.id, data: base64(bytes) });
      const peak = Math.max(stats(r.left).peak, stats(r.right).peak);
      const finite = r.left.every(Number.isFinite) && r.right.every(Number.isFinite);
      info.files.push({ name: `${preset.id}.wav`, kind: preset.kind, bytes: written, peak, peak_dbfs: db(peak), finite });
      expect(finite && written === bytes.length, `${preset.id} was not written whole`, info);
    }
    const one = wav(new Float32Array(8), new Float32Array(8), SR);
    info.bad_name_refused = await refused(invoke("selftest_save_wav", { name: "../deep_work", data: base64(one) }));
    info.not_a_wav_refused = await refused(invoke("selftest_save_wav", { name: "not_sound", data: btoa("x".repeat(64)) }));
    // A file past the size limit (12 MiB): 70 s of silence with a true WAV header.
    const long = wav(new Float32Array(70 * SR), new Float32Array(70 * SR), SR);
    info.too_large_bytes = long.length;
    info.too_large_refused = await refused(invoke("selftest_save_wav", { name: "too_large", data: base64(long) }));
    expect(info.bad_name_refused && info.not_a_wav_refused && info.too_large_refused, "a file that should be refused was saved", info);
    return info;
  },
  240000,
);
