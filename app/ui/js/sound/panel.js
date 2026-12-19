// The sound panel: one native form control, with a visible label, for every sound choice.
// It holds no sound of its own: it reports each change through the callbacks it was given.
// Every word it shows comes from WORDS.sound.
import { WORDS } from "../wording.js";
import { SHIPPED, deletePreset, listPresets, savePreset } from "./presets.js";
import { FOLLOW_TARGETS, KINDS, RANGES, normalise } from "./settings.js";

const W = WORDS.sound;
let panels = 0;

function el(tag, props = {}, children = []) {
  const node = document.createElement(tag);
  for (const [name, value] of Object.entries(props)) {
    if (name === "text") node.textContent = value;
    else if (name === "class") node.className = value;
    else if (name.startsWith("data-") || name === "for" || name === "role" || name.startsWith("aria-")) {
      node.setAttribute(name, value);
    } else node[name] = value;
  }
  for (const child of children) node.append(child);
  return node;
}

const percent = (v) => `${Math.round(v * 100)} ${W.units.percent}`;
const FORMAT = {
  chord_seconds: (v) => `${v} ${W.units.seconds}`,
  tempo: (v) => `${v} ${W.units.tempo}`,
  beat_hz: (v) => `${v.toFixed(1)} ${W.units.hz}`,
};

/** How each choice is offered: its group and, for a list, the words of its options. */
const LAYOUT = [
  ["sound", "palette", W.choices.palette],
  ["sound", "key", Object.fromEntries(W.keys.map((name, i) => [i, name]))],
  ["sound", "scale", W.choices.scale],
  ["sound", "pad_register", W.choices.register],
  ["sound", "chord_seconds"],
  ["sound", "tone"],
  ["sound", "width"],
  ["sound", "reverb"],
  ["melody", "melody_on"],
  ["melody", "melody_density"],
  ["melody", "melody_register", W.choices.register],
  ["melody", "pulse", W.choices.pulse],
  ["melody", "tempo"],
  ["melody", "pulse_level"],
  ["beat", "beat_mode", W.choices.beat_mode],
  ["beat", "beat_hz"],
  ["beat", "beat_level"],
  ["bed", "bed", W.choices.bed],
  ["bed", "bed_level"],
  ["following", "follow"],
];

/**
 * Put the panel into `container`. `kind` is the session kind the settings are for; the panel
 * can change it (the settings it reports then carry the new kind) unless `lockKind` is true,
 * as it should be while a session runs. The
 * callbacks get the whole new value: `onSettings(settings)`, `onVolume(v)`, `onMuted(on)`,
 * `onSaved(saved)`. Returns `set({ settings, volume, muted, saved })`, to show values that
 * changed elsewhere (it calls no callback), and `dispose()`.
 */
export function createSoundPanel(
  container,
  {
    kind: givenKind,
    lockKind = false,
    settings,
    volume = 0.4,
    muted = false,
    saved = [],
    onSettings,
    onVolume,
    onMuted,
    onSaved,
  } = {},
) {
  let kind = KINDS.includes(givenKind) ? givenKind : "focus";
  const prefix = `sound-panel-${(panels += 1)}`;
  let current = normalise(settings, kind);
  let own = Array.isArray(saved) ? saved : [];
  const writers = [];

  const changed = () => {
    presetSelect.value = "";
    refreshPresetButtons();
    onSettings?.(current);
  };

  /** A labelled row: the label, the control and, for a slider, its value in words. */
  function row(id, labelText, control, output) {
    const children = [el("label", { for: id, text: labelText }), control];
    if (output) children.push(output);
    return el("div", { class: "sound-row" }, children);
  }

  function choiceControl(name, words) {
    const id = `${prefix}-${name}`;
    const numeric = RANGES[name].type === "int";
    const select = el("select", { id, "data-setting": name });
    for (const [value, text] of Object.entries(words)) select.append(el("option", { value, text }));
    select.addEventListener("change", () => {
      if (name === "kind") {
        // The same choices under the other kind; the presets offered are that kind's.
        kind = select.value;
        current = normalise(current, kind);
        followingNote.textContent = W.following_note[kind];
        presetStatus.textContent = "";
        fillPresets(matching() ?? "");
        onSettings?.(current);
        return;
      }
      current = normalise({ ...current, [name]: numeric ? Number(select.value) : select.value }, kind);
      changed();
    });
    if (name === "kind") select.disabled = Boolean(lockKind);
    writers.push(() => (select.value = String(current[name])));
    return row(id, W.labels[name], select);
  }

  function sliderControl(name) {
    const id = `${prefix}-${name}`;
    const range = RANGES[name];
    const format = FORMAT[name] ?? percent;
    const input = el("input", { id, type: "range", min: range.min, max: range.max, step: range.step });
    input.setAttribute("data-setting", name);
    const output = el("output", { for: id });
    input.addEventListener("input", () => {
      current = normalise({ ...current, [name]: Number(input.value) }, kind);
      output.textContent = format(current[name]);
      changed();
    });
    writers.push(() => {
      input.value = String(current[name]);
      output.textContent = format(current[name]);
    });
    return row(id, W.labels[name], input, output);
  }

  function flagControl(name) {
    const id = `${prefix}-${name}`;
    const input = el("input", { id, type: "checkbox", "data-setting": name });
    input.addEventListener("change", () => {
      current = normalise({ ...current, [name]: input.checked }, kind);
      changed();
    });
    writers.push(() => (input.checked = current[name]));
    return row(id, W.labels[name], input);
  }

  function targetControls() {
    const boxes = FOLLOW_TARGETS.map((target) => {
      const id = `${prefix}-follow-${target}`;
      const input = el("input", { id, type: "checkbox", "data-setting": "follow_targets", "data-target": target });
      input.addEventListener("change", () => {
        const follow_targets = { ...current.follow_targets, [target]: input.checked };
        current = normalise({ ...current, follow_targets }, kind);
        changed();
      });
      writers.push(() => (input.checked = current.follow_targets[target]));
      return row(id, W.choices.follow_targets[target], input);
    });
    return el("fieldset", { class: "sound-targets" }, [el("legend", { text: W.labels.follow_targets }), ...boxes]);
  }

  const followingNote = el("p", { class: "sound-note", text: W.following_note[kind] });
  const groups = {};
  const group = (name) =>
    (groups[name] ??= el("fieldset", { class: "sound-group", "data-group": name }, [
      el("legend", { text: W.groups[name] }),
    ]));

  // Presets: choose one, save the settings under a name, delete one of your own.
  const presetId = `${prefix}-preset`;
  const presetSelect = el("select", { id: presetId, "data-role": "preset" });
  const nameId = `${prefix}-preset-name`;
  const nameInput = el("input", { id: nameId, type: "text", maxLength: 40, autocomplete: "off" });
  nameInput.setAttribute("data-role", "preset-name");
  const saveButton = el("button", { type: "button", text: W.labels.save, "data-role": "preset-save" });
  const deleteButton = el("button", { type: "button", text: W.labels.delete, "data-role": "preset-delete" });
  const presetStatus = el("p", { class: "sound-status", role: "status", "aria-live": "polite" });
  const isOwn = (id) => own.some((preset) => preset.id === id);
  const refreshPresetButtons = () => (deleteButton.disabled = !isOwn(presetSelect.value));
  const fillPresets = (selected = "") => {
    presetSelect.replaceChildren(el("option", { value: "", text: W.labels.preset_none }));
    for (const preset of listPresets(own, kind)) {
      presetSelect.append(el("option", { value: preset.id, text: preset.name }));
    }
    presetSelect.value = [...presetSelect.options].some((o) => o.value === selected) ? selected : "";
    refreshPresetButtons();
  };
  presetSelect.addEventListener("change", () => {
    const preset = listPresets(own, kind).find((p) => p.id === presetSelect.value);
    presetStatus.textContent = "";
    refreshPresetButtons();
    if (!preset) return;
    current = normalise(preset.settings, kind);
    for (const write of writers) write();
    onSettings?.(current);
  });
  saveButton.addEventListener("click", () => {
    try {
      own = savePreset(own, nameInput.value, current);
    } catch (error) {
      presetStatus.textContent = error.message;
      return;
    }
    const kept = own.at(-1);
    nameInput.value = "";
    fillPresets(kept.id);
    presetStatus.textContent = W.preset_saved;
    onSaved?.(own);
  });
  deleteButton.addEventListener("click", () => {
    if (!isOwn(presetSelect.value)) return;
    own = deletePreset(own, presetSelect.value);
    fillPresets("");
    presetStatus.textContent = W.preset_deleted;
    onSaved?.(own);
  });
  group("presets").append(
    choiceControl("kind", W.choices.kind),
    row(presetId, W.labels.preset, presetSelect),
    row(nameId, W.labels.save_name, nameInput),
    el("div", { class: "sound-buttons" }, [saveButton, deleteButton]),
    presetStatus,
  );

  for (const [groupName, name, words] of LAYOUT) {
    const type = RANGES[name].type;
    const control = words ? choiceControl(name, words) : type === "flag" ? flagControl(name) : sliderControl(name);
    group(groupName).append(control);
  }
  group("beat").append(el("p", { class: "sound-note", text: W.beat_note }));
  group("following").append(targetControls(), followingNote);

  // Volume and mute: kept beside the settings, never inside them or inside a preset.
  const volumeId = `${prefix}-volume`;
  const volumeInput = el("input", { id: volumeId, type: "range", min: 0, max: 1, step: 0.01 });
  volumeInput.setAttribute("data-setting", "volume");
  const volumeOutput = el("output", { for: volumeId });
  const showVolume = (v) => {
    volumeInput.value = String(v);
    volumeOutput.textContent = percent(Number(volumeInput.value));
  };
  volumeInput.addEventListener("input", () => {
    volumeOutput.textContent = percent(Number(volumeInput.value));
    onVolume?.(Number(volumeInput.value));
  });
  const mutedId = `${prefix}-muted`;
  const mutedInput = el("input", { id: mutedId, type: "checkbox", "data-setting": "muted" });
  mutedInput.addEventListener("change", () => onMuted?.(mutedInput.checked));
  group("volume").append(
    row(volumeId, W.labels.volume, volumeInput, volumeOutput),
    row(mutedId, W.labels.muted, mutedInput),
    el("p", { class: "sound-note", text: W.volume_note }),
  );

  const root = el("form", { class: "sound-panel", "aria-label": W.title }, [
    el("h2", { text: W.title }),
    ...["presets", "sound", "melody", "beat", "bed", "following", "volume"].map((name) => groups[name]),
  ]);
  root.addEventListener("submit", (event) => event.preventDefault());

  // Show the starting values; the preset list shows a shipped or saved preset when the
  // settings are exactly one of them.
  function matching() {
    return (
      [...SHIPPED, ...own].find((p) => p.kind === kind && JSON.stringify(p.settings) === JSON.stringify(current))?.id
    );
  }
  for (const write of writers) write();
  fillPresets(matching() ?? "");
  showVolume(volume);
  mutedInput.checked = Boolean(muted);
  container.append(root);

  return {
    set(next = {}) {
      if (next.saved !== undefined) own = Array.isArray(next.saved) ? next.saved : [];
      if (next.settings !== undefined) {
        if (KINDS.includes(next.settings?.kind)) kind = next.settings.kind;
        current = normalise(next.settings, kind);
        followingNote.textContent = W.following_note[kind];
        for (const write of writers) write();
      }
      if (next.saved !== undefined || next.settings !== undefined) fillPresets(matching() ?? "");
      if (next.volume !== undefined) showVolume(next.volume);
      if (next.muted !== undefined) mutedInput.checked = Boolean(next.muted);
    },
    dispose() {
      root.remove();
    },
  };
}
