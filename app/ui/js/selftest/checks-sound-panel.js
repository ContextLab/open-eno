// The sound panel and the presets: the real panel is mounted on this page and driven through
// its real elements, connected to a real engine on an offline context whose render is read.
import { createEngine } from "../sound/engine.js";
import { CEILING } from "../sound/limits.js";
import { createSoundPanel } from "../sound/panel.js";
import { SHIPPED, parseSaved, savePreset } from "../sound/presets.js";
import { FOLLOW_TARGETS, RANGES, defaultsFor } from "../sound/settings.js";
import { WORDS } from "../wording.js";
import { stats } from "./measure.js";
import { channels, collect, framesToRender, postsToExpect, renderEngine } from "./render.js";
import { expect, invoke, register, sleep } from "./run.js";

const SR = 48000;
const W = WORDS.sound;
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const fire = (element, type) => element.dispatchEvent(new Event(type, { bubbles: true }));
const mount = () => document.getElementById("sound-panel-mount");
const controlsOf = (root) => [...root.querySelectorAll("input, select, button, textarea")];

/** Every string of the wording, however deep. */
function wordsOf(value, into = new Set()) {
  if (typeof value === "string") into.add(value);
  else if (value && typeof value === "object") for (const inner of Object.values(value)) wordsOf(inner, into);
  return into;
}

/** Have the backend press a real key in the app's window, and give the page time to act on it. */
async function press(key, count = 1) {
  await invoke("selftest_key", { key, count });
  await sleep(40 + 25 * count);
}

/** Type a name and press the save button, as a person would. */
function saveAs(root, name) {
  const input = root.querySelector('[data-role="preset-name"]');
  input.focus();
  input.value = name;
  fire(input, "input");
  root.querySelector('[data-role="preset-save"]').click();
  return root.querySelector('[role="status"]').textContent;
}

/** Move a control to another value the way its kind of element is moved. */
function operate(control) {
  control.focus();
  if (control.tagName === "SELECT") {
    control.selectedIndex = (control.selectedIndex + 1) % control.options.length;
    fire(control, "change");
  } else if (control.type === "range") {
    const before = control.value;
    control.stepUp();
    if (control.value === before) control.stepDown();
    fire(control, "input");
  } else {
    control.click();
  }
}

/** The tone slider moved one step with the engine listening; what the engine then rendered. */
async function toneStep(info) {
  const seconds = 6;
  const frames = framesToRender(seconds, SR);
  const ctx = new OfflineAudioContext(2, frames, SR);
  const settings = defaultsFor("focus");
  const engine = await createEngine(ctx, { settings, control: 0.5, seed: 7, volume: 1 });
  const states = collect(engine.nodes.layers.port, "state");
  const panel = createSoundPanel(mount(), {
    kind: "focus",
    settings,
    onSettings: (next) => engine.apply(next),
  });
  const tone = mount().querySelector('[data-setting="tone"]');
  tone.focus();
  const before = Number(tone.value);
  for (const type of ["keydown", "keyup"]) {
    tone.dispatchEvent(new KeyboardEvent(type, { key: "ArrowRight", code: "ArrowRight", bubbles: true }));
  }
  // A key event made by a script is not trusted, and the web view does not let it move a
  // slider: that is recorded, and then the backend presses the real right-arrow key in the
  // app's window (see `selftest_key`).
  info.synthetic_arrow_key_moved_the_slider = Number(tone.value) !== before;
  await press("right");
  info.real_arrow_key_moved_the_slider = Number(tone.value) !== before;
  info.tone_before = before;
  info.tone_after = Number(tone.value);
  info.tone_had_focus = document.activeElement === tone;
  info.engine_settings_tone = engine.settings().tone;
  // The engine sends the change to the processor as a message; an offline context reads its
  // messages before the render starts, not while it runs.
  await sleep(200);
  const buffer = await ctx.startRendering();
  const kept = await states.settled(postsToExpect(frames, SR));
  const { left, right } = channels(buffer, seconds);
  info.bright_after_step = kept.at(-1).bright;
  info.step_render_peak = Math.max(stats(left).peak, stats(right).peak);
  const untouched = await renderEngine({ settings, control: 0.5, seed: 7, seconds });
  info.bright_untouched = untouched.state.bright;
  panel.dispose();
  info.arrow_key_on_tone_changed_engine_bright =
    info.tone_after > before &&
    Math.abs(info.bright_after_step - info.tone_after) < 0.002 &&
    Math.abs(info.bright_untouched - before) < 0.002;
}

/** A shipped preset chosen from the list with the engine listening. */
async function choosePreset(info) {
  const seconds = 2;
  const frames = framesToRender(seconds, SR);
  const ctx = new OfflineAudioContext(2, frames, SR);
  const settings = defaultsFor("focus");
  const engine = await createEngine(ctx, { settings, control: 0.5, seed: 7, volume: 0.4 });
  let volumeCalls = 0;
  const panel = createSoundPanel(mount(), {
    kind: "focus",
    settings,
    volume: 0.4,
    onSettings: (next) => engine.apply(next),
    onVolume: (v) => {
      volumeCalls += 1;
      engine.setVolume(v);
    },
  });
  const volume = mount().querySelector('[data-setting="volume"]');
  const volumeBefore = volume.value;
  const list = mount().querySelector('[data-role="preset"]');
  list.focus();
  list.value = "glass_study";
  fire(list, "change");
  info.choosing_glass_study_set_palette = engine.settings().palette;
  info.palette_shown_after_preset = mount().querySelector('[data-setting="palette"]').value;
  info.volume_shown_before_and_after_preset = [volumeBefore, volume.value];
  info.volume_calls_from_preset = volumeCalls;
  await sleep(200);
  info.shipped_presets_with_a_volume_key = SHIPPED.filter((p) => "volume" in p.settings || "muted" in p.settings).length;
  const buffer = await ctx.startRendering();
  const { left, right } = channels(buffer, seconds);
  info.preset_render_peak = Math.max(stats(left).peak, stats(right).peak);
  info.preset_did_not_change_volume =
    volume.value === volumeBefore &&
    volumeCalls === 0 &&
    info.shipped_presets_with_a_volume_key === 0 &&
    info.preset_render_peak <= 0.4 ** 1.5 * CEILING;
  panel.dispose();
}

/** Labels, the tab key, every choice, saving and wording, on a panel with nothing behind it. */
async function everyControl(info) {
  let settings = defaultsFor("focus");
  let saved = [];
  let savedCalls = 0;
  let volume = 0.4;
  let muted = false;
  const panel = createSoundPanel(mount(), {
    kind: "focus",
    settings,
    volume,
    onSettings: (next) => (settings = next),
    onVolume: (v) => (volume = v),
    onMuted: (on) => (muted = on),
    onSaved: (next) => {
      savedCalls += 1;
      saved = next;
    },
  });
  const root = mount().querySelector("form");

  // Saving, and the two refusals, through the name box and the button.
  info.status_after_save = saveAs(root, "  My evening  ");
  info.saved_names = saved.map((p) => p.name);
  info.saved_then_parsed_equals_saved = saved.length === 1 && same(parseSaved(JSON.stringify(saved)), saved);
  const callsBefore = savedCalls;
  info.status_after_shipped_name = saveAs(root, "deep WORK");
  let threw = "";
  try {
    savePreset(saved, W.presets.deep_work, settings);
  } catch (error) {
    threw = error.message;
  }
  info.shipped_name_refused =
    info.status_after_shipped_name === W.shipped_name_taken && threw === W.shipped_name_taken && savedCalls === callsBefore;
  info.status_after_empty_name = saveAs(root, "   ");
  info.empty_name_refused = info.status_after_empty_name === W.name_length && savedCalls === callsBefore;

  // With the user's preset chosen every control is enabled, the delete button included.
  const controls = controlsOf(root);
  info.controls = controls.length;
  info.controls_disabled = controls.filter((c) => c.disabled).length;
  info.controls_without_a_label = controls.filter((c) => {
    if (c.tagName === "BUTTON") return c.textContent.trim() === "";
    const label = c.id ? root.querySelector(`label[for="${c.id}"]`) : null;
    return !label || label.textContent.trim() === "" || label.offsetParent === null;
  }).length;
  info.controls_not_focusable = controls.filter((c) => {
    c.focus();
    return c.disabled || c.tabIndex < 0 || document.activeElement !== c || c.offsetParent === null;
  }).length;
  // The real Tab key, pressed once for every control, starting with nothing in focus.
  document.activeElement?.blur();
  const visited = [];
  for (let i = 0; i < controls.length; i++) {
    await press("tab");
    visited.push(controls.indexOf(document.activeElement));
  }
  info.tab_key_visited = visited;
  info.tab_order_is_the_order_on_the_page = visited.every((index, i) => index === i);
  info.controls_not_reachable_by_tab = controls.filter((_, i) => !visited.includes(i)).length;
  await press("shift_tab");
  info.shift_tab_went_back_one = controls.indexOf(document.activeElement) === controls.length - 2;
  // The layout as the page reports it.
  const frame = root.getBoundingClientRect();
  const boxes = controls.map((c) => c.getBoundingClientRect());
  info.panel_size = [Math.round(frame.width), Math.round(frame.height)];
  info.controls_with_no_size = boxes.filter((b) => b.width < 8 || b.height < 8).length;
  info.controls_outside_the_panel = boxes.filter(
    (b) => b.left < frame.left - 1 || b.right > frame.right + 1 || b.top < frame.top - 1 || b.bottom > frame.bottom + 1,
  ).length;
  info.controls_overlapping = boxes.filter((a, i) =>
    boxes.some((b, j) => j > i && a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1),
  ).length;
  // A picture of the page as the web view drew it, with the panel on it.
  info.window = [window.innerWidth, window.innerHeight, window.devicePixelRatio];
  try {
    info.snapshot = await invoke("selftest_snapshot", { name: "sound_panel" });
  } catch (error) {
    info.snapshot_error = String(error?.message ?? error);
  }
  info.controls_with_their_own_tab_order = controls.filter((c) => c.hasAttribute("tabindex")).length;

  // Every visible word is the wording file's, a number with one of its units, or the name the
  // user typed.
  const allowed = wordsOf(W);
  const units = Object.values(W.units).map((u) => u.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
  const number = new RegExp(`^\\d+(\\.\\d+)? (${units.join("|")})$`);
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const strays = [];
  let texts = 0;
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const text = node.textContent.trim();
    if (text === "") continue;
    texts += 1;
    if (!allowed.has(text) && !number.test(text) && !saved.some((p) => p.name === text)) strays.push(text);
  }
  const label = root.getAttribute("aria-label");
  if (!allowed.has(label)) strays.push(label);
  info.texts_shown = texts;
  info.words_not_from_wording_file = strays;
  info.words_all_from_wording_file = texts > 40 && strays.length === 0;

  // Every choice: move its control and see the callback report another value for that key.
  const wanted = [...Object.keys(RANGES).filter((key) => key !== "kind"), "volume", "kind"];
  const missing = [];
  for (const key of wanted) {
    const found = [...root.querySelectorAll(`[data-setting="${key}"]`)].filter((c) => !c.disabled);
    const targets = key === "follow_targets" ? FOLLOW_TARGETS : [null];
    for (const target of targets) {
      const control = found.find((c) => (target ? c.dataset.target === target : true));
      if (!control) {
        missing.push(target ? `${key}.${target}` : key);
        continue;
      }
      const before = key === "volume" ? volume : target ? settings[key][target] : settings[key];
      operate(control);
      const after = key === "volume" ? volume : target ? settings[key][target] : settings[key];
      if (same(before, after)) missing.push(target ? `${key}.${target}` : key);
    }
  }
  info.choices_checked = wanted;
  info.choices_of_design_section_7_missing = missing;
  info.kind_after_changing_it = settings.kind;
  const mute = root.querySelector('[data-setting="muted"]');
  mute.click();
  info.mute_box_reported = muted === true;
  panel.dispose();
  info.panel_left_on_page = mount().childElementCount;
}

/** Files that are not a list of presets, and one whose presets are damaged. */
async function badFiles(info) {
  const garbage = ["", "{not json", "null", "42", '"text"', "{}", '[1, null, "x", {}, {"name": ""}, {"name": 7}]'];
  info.parse_of_garbage = garbage.flatMap((text) => parseSaved(text));
  const damaged = parseSaved(
    JSON.stringify([
      { name: "Broken numbers", kind: "focus", settings: { tone: "bright", beat_hz: 1e9, key: null, reverb: -3 } },
      { name: "No settings", kind: "meditation" },
      { name: "Unknown kind", kind: "sleep", settings: { palette: "trumpet", bed_level: "NaN", follow_targets: 3 } },
      { name: W.presets.night_rain, kind: "meditation", settings: {} },
    ]),
  );
  info.damaged_presets_kept = damaged.map((p) => `${p.name} (${p.kind})`);
  const renders = [];
  for (const preset of damaged) {
    const r = await renderEngine({ settings: preset.settings, control: 0.5, seed: 7, volume: 1, seconds: 3 });
    const peak = Math.max(stats(r.left).peak, stats(r.right).peak);
    renders.push({
      name: preset.name,
      peak,
      finite: r.left.every(Number.isFinite) && r.right.every(Number.isFinite),
      not_finite_in: r.level.not_finite,
    });
  }
  info.damaged_renders = renders;
  info.parse_of_damaged_preset_is_playable =
    damaged.length === 3 &&
    renders.every((r) => r.finite && r.not_finite_in === 0 && r.peak > 0.001 && r.peak <= CEILING);
}

register(
  "sound_panel",
  async () => {
    const info = {};
    expect(mount() !== null, "the page has no place for the panel", info);
    await toneStep(info);
    await choosePreset(info);
    await everyControl(info);
    await badFiles(info);
    return info;
  },
  60000,
);
