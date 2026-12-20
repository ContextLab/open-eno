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
  // Saving is behind a quiet button: it shows the name field.
  if (input.offsetParent === null) root.querySelector('[data-role="preset-save-open"]').click();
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
  // messages before the render starts, not while it runs. The processor's answer to a ping
  // shows that the change has been applied.
  await engine.settled();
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
  await engine.settled();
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

/** The settings with every part switched on, so that every control does something. */
const allOn = () => ({
  ...defaultsFor("focus"),
  melody_on: true,
  pulse: "soft",
  beat_mode: "binaural",
  bed: "pink",
  follow: 0.7,
});

/** The contrast of two colours written as #rrggbb (WCAG 2: 1 to 21). */
function contrast(a, b) {
  const luminance = (hex) => {
    const [r, g, bl] = [1, 3, 5].map((at) => {
      const c = parseInt(hex.slice(at, at + 2), 16) / 255;
      return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * r + 0.7152 * g + 0.0722 * bl;
  };
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

/** "rgb(104, 118, 160)" as "#6876a0". */
const hexOf = (rgb) =>
  `#${rgb
    .match(/\d+/g)
    .slice(0, 3)
    .map((n) => Number(n).toString(16).padStart(2, "0"))
    .join("")}`;

// In view: laid out, and not in a tab that is away (those keep their place but are not seen).
const shown = (element) => element.offsetParent !== null && getComputedStyle(element).visibility !== "hidden";
/** The tabs of the panel's groups, and the way to the one a control is in. */
const groupTabs = (root) => [...root.querySelectorAll('[role="tab"]')];
const showGroup = (root, name) => root.querySelector(`[data-role="sound-group-tab-${name}"]`).click();
const reveal = (root, control) => {
  const group = control.closest("[data-group]")?.dataset.group;
  if (group) showGroup(root, group);
};
/** The layout of every tab, added up: nothing may overlap or stray in any of them. */
function layoutOfEveryTab(root) {
  const selected = groupTabs(root).find((tab) => tab.getAttribute("aria-selected") === "true");
  let sum = null;
  for (const tab of groupTabs(root)) {
    tab.click();
    const one = layoutOf(root);
    if (!sum) sum = { ...one, tabs: 1 };
    else {
      for (const key of ["controls", "with_no_size", "outside_the_panel", "overlapping"]) sum[key] += one[key];
      sum.wider_than_the_window = sum.wider_than_the_window || one.wider_than_the_window;
      sum.panel = [Math.max(sum.panel[0], one.panel[0]), Math.max(sum.panel[1], one.panel[1])];
      sum.tabs += 1;
    }
  }
  selected?.click();
  return sum ?? layoutOf(root);
}
const token = (name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();

/** Overlaps and strays among the controls in view, with the window as it is. */
function layoutOf(root) {
  const frame = root.getBoundingClientRect();
  const boxes = controlsOf(root)
    .filter(shown)
    .map((c) => c.getBoundingClientRect());
  return {
    window: [window.innerWidth, window.innerHeight],
    panel: [Math.round(frame.width), Math.round(frame.height)],
    controls: boxes.length,
    with_no_size: boxes.filter((b) => b.width < 8 || b.height < 8).length,
    outside_the_panel: boxes.filter(
      (b) => b.left < frame.left - 1 || b.right > frame.right + 1 || b.top < frame.top - 1 || b.bottom > frame.bottom + 1,
    ).length,
    wider_than_the_window: frame.right > window.innerWidth + 1 || frame.left < -1,
    overlapping: boxes.filter((a, i) =>
      boxes.some((b, j) => j > i && a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1),
    ).length,
  };
}

/** A picture of the page as the web view drew it; null (and the reason kept) when none came. */
async function picture(info, name) {
  await sleep(120);
  try {
    const shot = await invoke("selftest_snapshot", { name });
    info.pictures = { ...(info.pictures ?? {}), [name]: [shot.width, shot.height, shot.colours] };
    return shot;
  } catch (error) {
    info.snapshot_errors = [...(info.snapshot_errors ?? []), `${name}: ${error?.message ?? error}`];
    return null;
  }
}

const SIZES = [
  [900, 600],
  [1400, 900],
];

/** A control that does nothing while its parent is off is disabled and dimmed. */
async function dependents(info) {
  const off = { ...allOn(), melody_on: false, pulse: "off", beat_mode: "off", bed: "none", follow: 0 };
  let settings = off;
  const panel = createSoundPanel(mount(), { kind: "focus", settings: off, onSettings: (next) => (settings = next) });
  const root = mount().querySelector("form");
  const names = ["melody_density", "melody_register", "tempo", "pulse_level", "beat_hz", "beat_level", "bed_level", "follow_targets"];
  const found = names.flatMap((name) => [...root.querySelectorAll(`[data-setting="${name}"]`)]);
  const dimmed = (c) => Number(getComputedStyle(c.closest(".is-off") ?? c).opacity) < 0.6;
  info.dependents_checked = found.length;
  info.dependents_live_with_parent_off = found.filter(
    (c) => !c.disabled || c.getAttribute("aria-disabled") !== "true" || !dimmed(c),
  ).length;
  // This panel was given no control value: its meter says that it is not running.
  const idle = root.querySelector('[role="meter"]');
  reveal(root, idle);
  info.meter_not_running = [
    shown(idle),
    idle.getAttribute("aria-valuenow"),
    idle.getAttribute("aria-valuetext") === W.meter.off,
    root.querySelector(".sound-meter-text").textContent === W.meter.off,
  ];
  // These settings are no preset's: the list says that they are the person's own.
  const list = root.querySelector('[data-role="preset"]');
  info.own_settings_shown_in_the_list = list.value === "" && list.selectedOptions[0].textContent === W.labels.preset_none;
  for (const button of root.querySelectorAll("[data-more]")) button.click();
  await picture(info, "panel_parts_off");
  window.scrollTo(0, document.documentElement.scrollHeight);
  await picture(info, "panel_parts_off_lower");
  window.scrollTo(0, 0);
  // Switch each parent on through its own control.
  root.querySelector('[data-setting="melody_on"]').click();
  for (const [name, value] of [["pulse", "soft"], ["beat_mode", "isochronic"], ["bed", "rain"]]) {
    const select = root.querySelector(`[data-setting="${name}"]`);
    select.value = value;
    fire(select, "change");
  }
  const follow = root.querySelector('[data-setting="follow"]');
  follow.stepUp(10);
  fire(follow, "input");
  info.parents_after_switching_on = [settings.melody_on, settings.pulse, settings.beat_mode, settings.bed, settings.follow];
  info.dependents_disabled_with_parent_on = found.filter(
    (c) => c.disabled || c.getAttribute("aria-disabled") !== "false" || dimmed(c),
  ).length;
  panel.dispose();
}

/** Labels, the tab key, every choice, saving, deleting, layout and wording. */
async function everyControl(info) {
  await dependents(info);

  let settings = allOn();
  let saved = [];
  let savedCalls = 0;
  let volume = 0.4;
  let muted = false;
  const panel = createSoundPanel(mount(), {
    kind: "focus",
    settings,
    volume,
    control: 0.8,
    onSettings: (next) => (settings = next),
    onVolume: (v) => (volume = v),
    onMuted: (on) => (muted = on),
    onSaved: (next) => {
      savedCalls += 1;
      saved = next;
    },
  });
  const root = mount().querySelector("form");

  // The meter of the number being followed.
  const track = root.querySelector('[role="meter"]');
  reveal(root, track);
  info.meter_at_0_8 = [shown(track), track.getAttribute("aria-valuenow"), track.firstElementChild.style.left];
  // It is a bar that is read, not a slider: flat, square-ended, with nothing to take hold of.
  const bar = getComputedStyle(track);
  info.meter_shape = {
    height: parseFloat(bar.height),
    corner: parseFloat(bar.borderTopLeftRadius),
    said_at_0_8: track.getAttribute("aria-valuetext"),
    is_an_input: track.tagName === "INPUT" || track.tabIndex >= 0,
    widest_part_inside: Math.max(...[...track.children].map((c) => c.getBoundingClientRect().height)) <= parseFloat(bar.height) + 0.5,
  };
  panel.set({ control: 0.2 });
  info.meter_said_at_0_2 = track.getAttribute("aria-valuetext");
  panel.set({ control: null });
  info.meter_with_no_reading = [track.getAttribute("aria-valuenow"), root.querySelector(".sound-meter-text").textContent];
  panel.set({ control: 0.8 });

  // As it opens: what is in view, at two window sizes, with a picture of each.
  const all = controlsOf(root);
  info.controls_in_view_at_first = all.filter(shown).length;
  info.controls_behind_a_button = all.filter((c) => !shown(c) && !c.closest(".sound-confirm")).length;
  info.sizes = {};
  for (const [width, height] of SIZES) {
    await invoke("selftest_resize", { width, height });
    await sleep(350);
    window.scrollTo(0, 0);
    info.sizes[`${width}x${height}_as_it_opens`] = layoutOfEveryTab(root);
    await picture(info, `panel_${width}_top`);
    window.scrollTo(0, document.documentElement.scrollHeight);
    await picture(info, `panel_${width}_bottom`);
    window.scrollTo(0, 0);
  }
  // One group's further settings open, then all of them.
  const more = [...root.querySelectorAll("[data-more]")];
  info.more_button_names = { closed: more.map((b) => b.textContent), open: [] };
  reveal(root, more[0]);
  more[0].click();
  info.more_button_after_click = [more[0].getAttribute("aria-expanded"), more[0].textContent];
  window.scrollTo(0, root.querySelector('[data-group="tone"]').getBoundingClientRect().top + window.scrollY - 16);
  await picture(info, "panel_1400_more_open");
  window.scrollTo(0, 0);
  for (const button of more.slice(1)) button.click();
  info.more_button_names.open = more.map((b) => b.textContent);
  info.more_buttons_named_for_their_group = more.every(
    (b) => W.more[b.dataset.more].includes(b.textContent) && b.getAttribute("aria-expanded") === "true",
  );
  for (const [width, height] of [...SIZES].reverse()) {
    await invoke("selftest_resize", { width, height });
    await sleep(350);
    info.sizes[`${width}x${height}_everything_open`] = layoutOfEveryTab(root);
  }
  await invoke("selftest_resize", { width: 1280, height: 800 });
  await sleep(350);

  // Saving is a second step: a quiet button shows the name field, and a name enables Save.
  const role = (name) => root.querySelector(`[data-role="${name}"]`);
  info.save_form_hidden_at_first = !shown(role("preset-name")) && shown(role("preset-save-open"));
  role("preset-save-open").click();
  info.save_disabled_while_empty = shown(role("preset-name")) && role("preset-save").disabled;
  info.save_looks_secondary_while_empty = hexOf(getComputedStyle(role("preset-save")).backgroundColor) !== token("--cobalt");
  info.save_hint_tied_to_the_name =
    document.getElementById(role("preset-name").getAttribute("aria-describedby"))?.textContent === W.save_hint;
  role("preset-name").value = "My eve";
  fire(role("preset-name"), "input");
  info.save_enabled_with_a_name = !role("preset-save").disabled && hexOf(getComputedStyle(role("preset-save")).backgroundColor) === token("--cobalt");
  const fontOf = (element) => getComputedStyle(element).font;
  const deskLabels = [...root.querySelectorAll(".sound-desk label")].filter(shown).filter((l) => !l.closest(".sound-field-switch"));
  info.desk_labels = deskLabels.map((l) => l.textContent);
  info.desk_labels_in_one_style = deskLabels.length === 3 && deskLabels.every((l) => fontOf(l) === fontOf(deskLabels[0]));
  await picture(info, "panel_save_as");
  role("preset-save-cancel").click();
  info.save_form_hidden_after_cancel = !shown(role("preset-name")) && role("preset-name").value === "";

  // The volume's caution sits directly under its slider and is tied to it; mute is a row like
  // every other switch: its label at the left edge, its switch at the right edge.
  const volumeSlider = root.querySelector('[data-setting="volume"]');
  const caution = document.getElementById(volumeSlider.getAttribute("aria-describedby"));
  info.volume_shown = root.querySelector(`output[for="${volumeSlider.id}"]`)?.textContent ?? null;
  info.volume_note_tied_and_under_the_slider =
    caution?.textContent === W.volume_note && volumeSlider.nextElementSibling === caution;
  const edges = (name) => {
    const input = root.querySelector(`[data-setting="${name}"]`);
    const row = input.closest(".sound-field-switch").getBoundingClientRect();
    const label = root.querySelector(`label[for="${input.id}"]`).getBoundingClientRect();
    const box = input.getBoundingClientRect();
    return [Math.round(label.left - row.left), Math.round(row.right - box.right)];
  };
  info.switch_rows_label_left_switch_right = { muted: edges("muted"), melody_on: edges("melody_on") };

  // One rule for sliders: a value with its unit, or the names of the two ends, never neither;
  // and the two ends are in what a screen reader says.
  const sliders = controlsOf(root).filter((c) => c.type === "range");
  const rowOf = (c) => c.closest(".sound-field");
  info.sliders = sliders.length;
  info.sliders_with_neither_value_nor_ends = sliders.filter((c) => !rowOf(c).querySelector("output") && !rowOf(c).querySelector(".sound-ends")).length;
  info.sliders_with_both = sliders.filter((c) => rowOf(c).querySelector("output") && rowOf(c).querySelector(".sound-ends")).length;
  const withEnds = sliders.filter((c) => rowOf(c).querySelector(".sound-ends"));
  info.sliders_with_ends = withEnds.length;
  info.sliders_whose_ends_are_not_spoken = withEnds.filter((c) => {
    const said = c.getAttribute("aria-valuetext") ?? "";
    return [...rowOf(c).querySelectorAll(".sound-ends span")].some((span) => !said.includes(span.textContent));
  }).length;
  info.tone_said = root.querySelector('[data-setting="tone"]').getAttribute("aria-valuetext");

  // The unfilled part of a slider's track against the two grounds, from the tokens.
  info.slider_track_contrast = {
    track: token("--slider-track"),
    on_navy: contrast(token("--slider-track"), token("--navy")),
    on_navy_2: contrast(token("--slider-track"), token("--navy-2")),
  };
  // Rules for high-contrast mode exist (the mode itself cannot be switched on in this web view).
  const sheet = [...document.styleSheets].find((s) => s.href?.endsWith("sound-panel.css"));
  const forced = [...sheet.cssRules].filter((r) => r.media?.mediaText.includes("forced-colors"));
  info.forced_colors_rules = forced.reduce((n, r) => n + r.cssRules.length, 0);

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
  // An empty name cannot be sent at all: Save is disabled, and the function behind it refuses.
  saveAs(root, "   ");
  info.save_disabled_for_a_name_of_spaces = role("preset-save").disabled;
  let emptyThrew = "";
  try {
    savePreset(saved, "   ", settings);
  } catch (error) {
    emptyThrew = error.message;
  }
  info.status_after_empty_name = emptyThrew;
  info.empty_name_refused = info.save_disabled_for_a_name_of_spaces && emptyThrew === W.name_length && savedCalls === callsBefore;

  // Deleting asks first: the button only opens the question.
  saveAs(root, "To delete");
  const before = saved.length;
  role("preset-delete").click();
  await picture(info, "panel_delete_confirm");
  info.delete_asked_first = saved.length === before && shown(role("preset-delete-confirm")) && !shown(role("preset-delete"));
  role("preset-delete-cancel").click();
  info.delete_cancel_kept = saved.length === before && !shown(role("preset-delete-confirm")) && shown(role("preset-delete"));
  role("preset-delete").click();
  role("preset-delete-confirm").click();
  info.delete_confirmed_deleted =
    saved.length === before - 1 && !saved.some((p) => p.name === "To delete") && root.querySelector('[role="status"]').textContent === W.preset_deleted;
  // The user's remaining preset chosen again, so that the delete button is enabled below.
  const list = role("preset");
  list.value = saved[0].id;
  fire(list, "change");

  // Every control in view, with everything switched on and every "more" open: one tab of the
  // groups at a time, each tab reached with the real Right arrow key from the one before.
  // Of the row of tabs the Tab key visits the chosen one; the others are the arrow keys'.
  const tabs = groupTabs(root);
  const inView = () => controlsOf(root).filter(shown).filter((c) => !(c.getAttribute("role") === "tab" && c.getAttribute("aria-selected") !== "true"));
  tabs[0].click();
  const seen = new Set();
  info.controls_without_a_label = 0;
  info.controls_not_focusable = 0;
  info.controls_not_reachable_by_tab = 0;
  info.controls_disabled = 0;
  info.tab_key_visited = {};
  info.tabs_reached_by_the_arrow_key = [];
  let inOrder = true;
  let controls = [];
  for (let n = 0; n < tabs.length; n += 1) {
    if (n > 0) {
      tabs[n - 1].focus();
      await press("right");
      if (document.activeElement === tabs[n] && tabs[n].getAttribute("aria-selected") === "true") info.tabs_reached_by_the_arrow_key.push(tabs[n].dataset.role);
    }
    controls = inView();
    for (const c of controls) seen.add(c);
    info.controls_disabled += controls.filter((c) => c.disabled).length;
    info.controls_without_a_label += controls.filter((c) => {
      if (c.tagName === "BUTTON") return c.textContent.trim() === "";
      const label = c.id ? root.querySelector(`label[for="${c.id}"]`) : null;
      return !label || label.textContent.trim() === "" || label.offsetParent === null;
    }).length;
    info.controls_not_focusable += controls.filter((c) => {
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
    info.tab_key_visited[tabs[n].dataset.role] = visited;
    if (!visited.every((index, i) => index === i)) inOrder = false;
    info.controls_not_reachable_by_tab += controls.filter((_, i) => !visited.includes(i)).length;
  }
  info.controls = seen.size;
  info.tab_order_is_the_order_on_the_page = inOrder;
  info.every_tab_reached_by_the_arrow_key = info.tabs_reached_by_the_arrow_key.length === tabs.length - 1;
  await press("shift_tab");
  info.shift_tab_went_back_one = controls.indexOf(document.activeElement) === controls.length - 2;
  document.activeElement?.blur();
  tabs[0].click();
  window.scrollTo(0, 0);

  // The layout as the page reports it, and a picture of the page as the web view drew it.
  const layout = layoutOfEveryTab(root);
  info.panel_size = layout.panel;
  info.controls_with_no_size = layout.with_no_size;
  info.controls_outside_the_panel = layout.outside_the_panel;
  info.controls_overlapping = layout.overlapping;
  info.window = [window.innerWidth, window.innerHeight, window.devicePixelRatio];
  const shot = await picture(info, "sound_panel");
  if (shot) info.snapshot = shot;
  else info.snapshot_error = (info.snapshot_errors ?? []).at(-1);
  info.controls_with_their_own_tab_order = controls.filter((c) => c.hasAttribute("tabindex")).length;

  // The edges of the fields against what they stand on, from the tokens.
  info.field_edge_contrast = {
    edge: token("--field-edge"),
    on_navy: contrast(token("--field-edge"), token("--navy")),
    on_navy_2: contrast(token("--field-edge"), token("--navy-2")),
  };
  const fields = [...seen].filter((c) => c.tagName === "SELECT" || c.type === "text" || c.matches(".sound-switch:not(:checked)"));
  info.fields_with_an_edge = fields.length;
  info.fields_not_using_the_edge = fields.filter(
    (c) => hexOf(getComputedStyle(c).borderTopColor) !== token("--field-edge") || parseFloat(getComputedStyle(c).borderTopWidth) < 1,
  ).length;

  // Every visible word is the wording file's, a number with one of its units, or the name the
  // user typed.
  const allowed = wordsOf(W);
  // A percentage is written with the number and the sign together; any other unit after a space.
  const escaped = (u) => u.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const units = Object.values(W.units).filter((u) => u !== W.units.percent).map(escaped);
  const number = new RegExp(`^\\d+(\\.\\d+)?( (${units.join("|")})|${escaped(W.units.percent)})$`);
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const strays = [];
  let texts = 0;
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const text = node.textContent.trim();
    if (text === "") continue;
    texts += 1;
    if (!allowed.has(text) && !number.test(text) && !saved.some((p) => p.name === text)) strays.push(text);
  }
  for (const labelled of [root, ...root.querySelectorAll("[aria-label]")]) {
    if (!allowed.has(labelled.getAttribute("aria-label"))) strays.push(labelled.getAttribute("aria-label"));
  }
  info.texts_shown = texts;
  info.words_not_from_wording_file = strays;
  info.words_all_from_wording_file = texts > 40 && strays.length === 0;

  // Every choice: move its control and see the callback report another value for that key.
  // Before each, everything is switched on again, so that no control is disabled by the last.
  const wanted = [...Object.keys(RANGES).filter((key) => key !== "kind"), "volume", "kind"];
  const missing = [];
  for (const key of wanted) {
    const targets = key === "follow_targets" ? FOLLOW_TARGETS : [null];
    for (const target of targets) {
      settings = allOn();
      panel.set({ settings });
      for (const c of root.querySelectorAll(`[data-setting="${key}"]`)) reveal(root, c);
      const found = [...root.querySelectorAll(`[data-setting="${key}"]`)].filter((c) => !c.disabled && shown(c));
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
