// Changes without clicks: each case renders 10 s of the whole engine (Focus defaults, seed 7,
// volume 1; melody off and no bed unless the case is about them) with one scripted change at
// 5.0 s, and measures how rough the sound is at that moment against the sound around it.
import { SHIPPED } from "../sound/presets.js";
import { defaultsFor } from "../sound/settings.js";
import { clickRatio, stats } from "./measure.js";
import { inBatches, messageAt, renderEngine, stretch } from "./render.js";
import { register } from "./run.js";

const SR = 48000;
const AT = 5.0;
const base = (changes = {}) => ({ ...defaultsFor("focus"), melody_on: false, bed: "none", ...changes });
const preset = (id) => SHIPPED.find((p) => p.id === id).settings;

/** A case that changes settings: what holds before, and what is different after. */
const setting = (before, after) => ({
  settings: base(before),
  script: [{ at_s: AT, settings: { ...base(before), ...after } }],
});

const CASES = {
  palette_warm_to_glass: setting({}, { palette: "glass" }),
  key_2_to_7: setting({}, { key: 7 }),
  scale_lydian_to_dorian: setting({}, { scale: "dorian" }),
  pad_register_0_to_1: setting({}, { pad_register: 1 }),
  tone_0_to_1: setting({ tone: 0 }, { tone: 1 }),
  width_0_to_1: setting({ width: 0 }, { width: 1 }),
  reverb_0_to_1: setting({ reverb: 0 }, { reverb: 1 }),
  chord_seconds_24_to_8: setting({}, { chord_seconds: 8 }),
  melody_on_to_off: setting({ melody_on: true }, { melody_on: false }),
  melody_off_to_on: setting({}, { melody_on: true }),
  pulse_off_to_soft: setting({}, { pulse: "soft" }),
  pulse_soft_to_off: setting({ pulse: "soft" }, { pulse: "off" }),
  beat_binaural_to_isochronic: setting({}, { beat_mode: "isochronic" }),
  beat_binaural_to_off: setting({}, { beat_mode: "off" }),
  beat_hz_16_to_40: setting({}, { beat_hz: 40 }),
  beat_level_0_to_1: setting({ beat_level: 0 }, { beat_level: 1 }),
  bed_none_to_pink: setting({}, { bed: "pink" }),
  bed_pink_to_ocean: setting({ bed: "pink" }, { bed: "ocean" }),
  bed_pink_to_none: setting({ bed: "pink" }, { bed: "none" }),
  bed_level_0_to_1: setting({ bed: "pink", bed_level: 0 }, { bed_level: 1 }),
  follow_0_to_1_at_c1: { ...setting({ follow: 0 }, { follow: 1 }), control: 1 },
  control_0_to_1: { settings: base(), control: 0, script: [{ at_s: AT, control: 1 }] },
  control_1_to_0: { settings: base(), control: 1, script: [{ at_s: AT, control: 0 }] },
  kind_focus_to_meditation: setting({}, { kind: "meditation" }),
  preset_deep_work_to_singing_bowls: {
    settings: preset("deep_work"),
    script: [{ at_s: AT, settings: preset("singing_bowls") }],
  },
  volume_1_to_0: { settings: base(), script: [{ at_s: AT, volume: 0 }] },
  volume_0_to_1: { settings: base(), volume: 0, script: [{ at_s: AT, volume: 1 }] },
  mute: { settings: base(), script: [{ at_s: AT, muted: true }] },
  unmute: {
    settings: base(),
    script: [
      { at_s: 0, muted: true },
      { at_s: AT, muted: false },
    ],
  },
  fade_to_0_in_2s: { settings: base(), script: [{ at_s: AT, fade: [0, 2] }] },
};

const render = ({ settings, control = 0.5, volume = 1, script = [] }, seconds = 10) =>
  renderEngine({ settings, control, seed: 7, volume, seconds, script });

/** The larger click ratio of the two channels at `at_s`. */
const clickAt = (r, at_s) => Math.max(clickRatio(r.left, SR, at_s), clickRatio(r.right, SR, at_s));
const rms = (r, from, to) =>
  Math.hypot(stats(stretch(r.left, SR, from, to)).rms, stats(stretch(r.right, SR, from, to)).rms);

register(
  "changes",
  async () => {
    const names = Object.keys(CASES);
    const renders = await inBatches(names.map((name) => () => render(CASES[name])));
    const cases = Object.fromEntries(
      names.map((name, i) => [
        name,
        {
          click_ratio: clickAt(renders[i], AT),
          rms_before: rms(renders[i], 4, 5),
          rms_after: rms(renders[i], 5.3, 6.3),
        },
      ]),
    );
    const of = (name) => renders[names.indexOf(name)];

    // The same sound with no change, and cut to zero at 5.0 s by hand.
    const plain = await render({ settings: base() });
    const cut = { left: plain.left.slice(), right: plain.right.slice() };
    cut.left.fill(0, AT * SR);
    cut.right.fill(0, AT * SR);

    // A slider dragged fast: tone sent 60 times a second from 0 to 1 over 3 s, follow 0.
    const dragged = { ...base({ follow: 0 }), tone: 0 };
    const sends = Array.from({ length: 180 }, (_, k) => ({
      at_s: 2 + k / 60,
      settings: { ...dragged, tone: (k + 1) / 180 },
    }));
    const drag = await render({ settings: dragged, script: sends }, 12);
    // Each send takes effect at the first block edge at or after its time.
    const edges = sends.map((send) => (Math.ceil(send.at_s * SR / 128 - 1e-6) * 128) / SR);
    const lastSend = sends.at(-1).at_s;

    // The control value with no reading: null at 5 s after 1.0.
    const lost = await render({ settings: base(), control: 1, script: [{ at_s: AT, control: null }] }, 30.5);

    return {
      cases,
      no_change_click_ratio: clickAt(plain, AT),
      hard_cut_click_ratio: clickAt(cut, AT),
      mute_rms_300ms_after: rms(of("mute"), 5.3, 6.3),
      unmute_rms_ratio: rms(of("unmute"), 5.3, 6.3) / rms(plain, 5.3, 6.3),
      drag: {
        sends: sends.length,
        largest_click_ratio: Math.max(...edges.map((t) => clickAt(drag, t))),
        bright_at_end: messageAt(drag.states, lastSend + 6).bright,
        bright_at_start: drag.states[0].bright,
      },
      no_reading: {
        control_at_5s: messageAt(lost.states, 5).control,
        control_at_6s: messageAt(lost.states, 6).control,
        control_at_30s: messageAt(lost.states, 30).control,
        largest_click_ratio: clickAt(lost, AT),
      },
    };
  },
  120000,
);
