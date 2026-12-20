// The sound panel: one native form control, with a visible label, for every sound choice.
// It holds no sound of its own: it reports each change through the callbacks it was given.
// Every word it shows comes from WORDS.sound.
//
// What is used most is at the top and always in view: the preset, the volume and mute. Under
// it the choices stand in groups; each group shows its main controls and keeps the rest behind
// a button. A control that does nothing at the moment (the melody's density with the melody
// off) is disabled and dimmed.
import { createTabs } from "../ui/tabs.js";
import { WORDS, say } from "../wording.js";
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

/** Sliders that have a unit a person knows show their value; the others show their two ends. */
const FORMAT = {
  chord_seconds: (v) => `${v} ${W.units.seconds}`,
  tempo: (v) => say(W.tempo_value, { n: v }),
  beat_hz: (v) => `${v.toFixed(1)} ${W.units.hz}`,
};
const percent = (v) => `${Math.round(v * 100)} ${W.units.percent}`;

/** Tell the style sheet how far along its track a slider stands, for the filled part. */
function fill(input) {
  const min = Number(input.min);
  const share = (Number(input.value) - min) / (Number(input.max) - min);
  input.style.setProperty("--fill", `${(share * 100).toFixed(1)}%`);
}

const keyWords = () => Object.fromEntries(W.keys.map((name, i) => [i, name]));

/**
 * The groups in order. `main` is always in view; `more` waits behind the group's button.
 * A name alone is a slider or a tick box; a pair is a list with the words of its options.
 */
const GROUPS = [
  {
    name: "tone",
    main: [["palette", W.choices.palette], "tone", "reverb"],
    more: [["key", keyWords()], ["scale", W.choices.scale], ["pad_register", W.choices.register], "chord_seconds", "width"],
  },
  { name: "melody", main: ["melody_on", "melody_density"], more: [["melody_register", W.choices.register]] },
  { name: "pulse", main: [["pulse", W.choices.pulse], "tempo"], more: ["pulse_level"] },
  { name: "beat", main: [["beat_mode", W.choices.beat_mode], "beat_hz"], more: ["beat_level"] },
  { name: "bed", main: [["bed", W.choices.bed], "bed_level"], more: [] },
  { name: "following", main: ["follow"], more: [] },
];

/** When a choice does something: the others always do. */
const LIVE_WHEN = {
  melody_density: (s) => s.melody_on,
  melody_register: (s) => s.melody_on,
  tempo: (s) => s.pulse === "soft",
  pulse_level: (s) => s.pulse === "soft",
  beat_hz: (s) => s.beat_mode !== "off",
  beat_level: (s) => s.beat_mode !== "off",
  bed_level: (s) => s.bed !== "none",
  follow_targets: (s) => s.follow > 0,
};

/**
 * Put the panel into `container`. `kind` is the session kind the settings are for; the panel
 * can change it (the settings it reports then carry the new kind) unless `lockKind` is true,
 * as it should be while a session runs. The callbacks get the whole new value:
 * `onSettings(settings)`, `onVolume(v)`, `onMuted(on)`, `onSaved(saved)`.
 *
 * Returns `set({ settings, volume, muted, saved, control })`, to show values that changed
 * elsewhere (it calls no callback), and `dispose()`. `control` is the value the sound is
 * following, 0 to 1, or null when there is no reading; the panel shows it on a small meter
 * once it has been given one.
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
    control,
    onSettings,
    onVolume,
    onMuted,
    onSaved,
  } = {},
) {
  const prefix = `sound-panel-${(panels += 1)}`;
  let kind = KINDS.includes(givenKind) ? givenKind : "focus";
  let current = normalise(settings, kind);
  let own = Array.isArray(saved) ? saved : [];
  const writers = [];
  /** Controls by the choice they belong to, with the row that is dimmed with them. */
  const dependents = [];

  /** Enable what does something with the settings as they are, and dim the rest. */
  const refreshLive = () => {
    for (const { name, control: input, row } of dependents) {
      const live = LIVE_WHEN[name](current);
      input.disabled = !live;
      input.setAttribute("aria-disabled", String(!live));
      row.classList.toggle("is-off", !live);
    }
  };
  const watch = (name, input, row) => {
    if (LIVE_WHEN[name]) dependents.push({ name, control: input, row });
  };

  const changed = () => {
    refreshLive();
    presetSelect.value = "";
    showPresetState();
    onSettings?.(current);
  };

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
        refreshLive();
        fillPresets(matching() ?? "");
        onSettings?.(current);
        return;
      }
      current = normalise({ ...current, [name]: numeric ? Number(select.value) : select.value }, kind);
      changed();
    });
    if (name === "kind") select.disabled = Boolean(lockKind);
    writers.push(() => (select.value = String(current[name])));
    const row = el("div", { class: "sound-field sound-field-list" }, [el("label", { for: id, text: W.labels[name] }), select]);
    watch(name, select, row);
    return row;
  }

  /** A slider: its label, its value in a unit or the words for its two ends, and the slider. */
  function sliderControl(name) {
    const id = `${prefix}-${name}`;
    const range = RANGES[name];
    const format = FORMAT[name];
    const input = el("input", { id, type: "range", min: range.min, max: range.max, step: range.step });
    input.setAttribute("data-setting", name);
    const output = format ? el("output", { for: id }) : null;
    input.addEventListener("input", () => {
      current = normalise({ ...current, [name]: Number(input.value) }, kind);
      fill(input);
      describe();
      if (output) output.textContent = format(current[name]);
      changed();
    });
    const ends = W.ends[name];
    // One rule: a slider with a physical unit shows its value; one without names its two
    // ends, and says so to a screen reader through its value text.
    const describe = () => {
      if (!ends) return;
      const share = (current[name] - range.min) / (range.max - range.min);
      input.setAttribute("aria-valuetext", `${percent(share)} ${W.scale_from} ${ends[0]} ${W.scale_to} ${ends[1]}`);
    };
    writers.push(() => {
      input.value = String(current[name]);
      fill(input);
      describe();
      if (output) output.textContent = format(current[name]);
    });
    const head = el("div", { class: "sound-field-head" }, [el("label", { for: id, text: W.labels[name] })]);
    if (output) head.append(output);
    const children = [head, input];
    if (ends) {
      children.push(
        el("div", { class: "sound-ends", "aria-hidden": "true" }, [el("span", { text: ends[0] }), el("span", { text: ends[1] })]),
      );
    }
    const row = el("div", { class: "sound-field sound-field-slider" }, children);
    watch(name, input, row);
    return row;
  }

  /** An on-off choice, drawn as a switch. */
  function switchControl(id, labelText, attributes, onChange) {
    const input = el("input", { id, type: "checkbox", role: "switch", class: "sound-switch", ...attributes });
    input.addEventListener("change", () => onChange(input.checked));
    return { input, row: el("div", { class: "sound-field sound-field-switch" }, [el("label", { for: id, text: labelText }), input]) };
  }

  function flagControl(name) {
    const { input, row } = switchControl(`${prefix}-${name}`, W.labels[name], { "data-setting": name }, (on) => {
      current = normalise({ ...current, [name]: on }, kind);
      changed();
    });
    writers.push(() => (input.checked = current[name]));
    watch(name, input, row);
    return row;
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
      const row = el("div", { class: "sound-tick" }, [input, el("label", { for: id, text: W.choices.follow_targets[target] })]);
      watch("follow_targets", input, row);
      return row;
    });
    return el("fieldset", { class: "sound-targets" }, [el("legend", { text: W.labels.follow_targets }), ...boxes]);
  }

  const controlFor = (entry) => {
    if (Array.isArray(entry)) return choiceControl(entry[0], entry[1]);
    return RANGES[entry].type === "flag" ? flagControl(entry) : sliderControl(entry);
  };

  // The head: what the panel is, and the kind of session the sound is for.
  const followingNote = el("p", { class: "sound-note", text: W.following_note[kind] });
  const kindRow = choiceControl("kind", W.choices.kind);
  // On the desk, with the desk's other headings: the kind is what the presets are offered for.
  kindRow.className = "sound-desk-kind sound-kind";
  kindRow.querySelector("label").className = "sound-desk-label";
  // The panel's name is for a screen reader: the dialog or the page it is in says it in view.
  const head = el("h2", { class: "sound-title", text: W.title });

  // The desk: the preset, saving and deleting, the volume and mute. Always in view.
  const presetId = `${prefix}-preset`;
  const presetSelect = el("select", { id: presetId, "data-role": "preset" });
  const nameId = `${prefix}-preset-name`;
  const nameInput = el("input", { id: nameId, type: "text", maxLength: 40, autocomplete: "off" });
  nameInput.setAttribute("data-role", "preset-name");
  const hintId = `${prefix}-preset-hint`;
  nameInput.setAttribute("aria-describedby", hintId);
  const saveButton = el("button", { type: "button", text: W.labels.save, "data-role": "preset-save", disabled: true });
  const openButton = el("button", { type: "button", class: "sound-quiet", text: W.labels.save_open, "data-role": "preset-save-open" });
  openButton.setAttribute("aria-expanded", "false");
  const cancelButton = el("button", { type: "button", class: "sound-quiet", text: W.labels.save_cancel, "data-role": "preset-save-cancel" });
  // The form has no heading of its own: the desk's one heading says "Save these settings as"
  // while it is open, and names the field.
  const saveForm = el("div", { class: "sound-save", hidden: true }, [
    el("div", { class: "sound-save-row" }, [nameInput, saveButton, cancelButton]),
    el("p", { class: "sound-note", id: hintId, text: W.save_hint }),
  ]);
  /** Saving is a second step: the quiet button shows the name field, and a name enables Save. */
  const showSave = (open) => {
    saveForm.hidden = !open;
    presetLabel.textContent = open ? W.labels.save_name : W.labels.preset;
    presetLabel.htmlFor = open ? nameId : presetId;
    // The name field takes the place of the preset list; the desk keeps its height.
    presetRow.hidden = open;
    openButton.hidden = open;
    openButton.setAttribute("aria-expanded", String(open));
    if (!open) nameInput.value = "";
    saveButton.disabled = nameInput.value.trim() === "";
  };
  openButton.addEventListener("click", () => {
    presetStatus.textContent = "";
    showSave(true);
    nameInput.focus();
  });
  cancelButton.addEventListener("click", () => {
    showSave(false);
    openButton.focus();
  });
  nameInput.addEventListener("input", () => (saveButton.disabled = nameInput.value.trim() === ""));
  nameInput.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !saveButton.disabled) saveButton.click();
  });
  const deleteButton = el("button", { type: "button", class: "sound-quiet", text: W.labels.delete, "data-role": "preset-delete" });
  const confirmButton = el("button", { type: "button", class: "sound-danger", text: W.labels.delete_confirm, "data-role": "preset-delete-confirm" });
  const keepButton = el("button", { type: "button", class: "sound-quiet", text: W.labels.delete_cancel, "data-role": "preset-delete-cancel" });
  const confirmRow = el("div", { class: "sound-confirm", role: "group", hidden: true }, [
    el("p", { text: W.delete_question }),
    confirmButton,
    keepButton,
  ]);
  const presetStatus = el("p", { class: "sound-status", role: "status", "aria-live": "polite" });
  const isOwn = (id) => own.some((preset) => preset.id === id);
  const presetRow = el("div", { class: "sound-preset-row" });
  const presetLabel = el("label", { class: "sound-desk-label", for: presetId, text: W.labels.preset });
  /** The delete button belongs to the user's own presets; any question still open is dropped. */
  const showPresetState = () => {
    // Only one of the user's own presets can be deleted: the button is there only for those.
    deleteButton.hidden = !isOwn(presetSelect.value);
    confirmRow.hidden = true;
    presetRow.hidden = !saveForm.hidden;
  };
  const fillPresets = (selected = "") => {
    presetSelect.replaceChildren(el("option", { value: "", text: W.labels.preset_none }));
    for (const preset of listPresets(own, kind)) {
      presetSelect.append(el("option", { value: preset.id, text: preset.name }));
    }
    presetSelect.value = [...presetSelect.options].some((o) => o.value === selected) ? selected : "";
    showPresetState();
  };
  presetSelect.addEventListener("change", () => {
    const preset = listPresets(own, kind).find((p) => p.id === presetSelect.value);
    presetStatus.textContent = "";
    showPresetState();
    if (!preset) return;
    current = normalise(preset.settings, kind);
    for (const write of writers) write();
    refreshLive();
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
    showSave(false);
    fillPresets(kept.id);
    presetStatus.textContent = W.preset_saved;
    onSaved?.(own);
  });
  // Deleting takes two steps: the button asks, and only the answer deletes.
  deleteButton.addEventListener("click", () => {
    if (!isOwn(presetSelect.value)) return;
    presetStatus.textContent = "";
    showSave(false);
    deleteButton.hidden = true;
    confirmRow.hidden = false;
    // The question takes the place of the preset list.
    presetRow.hidden = true;
    keepButton.focus();
  });
  keepButton.addEventListener("click", () => {
    showPresetState();
    deleteButton.focus();
  });
  confirmButton.addEventListener("click", () => {
    if (!isOwn(presetSelect.value)) return;
    own = deletePreset(own, presetSelect.value);
    fillPresets("");
    presetStatus.textContent = W.preset_deleted;
    presetSelect.focus();
    onSaved?.(own);
  });

  const volumeId = `${prefix}-volume`;
  const volumeInput = el("input", { id: volumeId, type: "range", min: 0, max: 1, step: 0.01 });
  volumeInput.setAttribute("data-setting", "volume");
  const volumeOutput = el("output", { for: volumeId });
  const volumeNoteId = `${prefix}-volume-note`;
  volumeInput.setAttribute("aria-describedby", volumeNoteId);
  const showVolume = (v) => {
    volumeInput.value = String(v);
    fill(volumeInput);
    volumeOutput.textContent = percent(Number(volumeInput.value));
  };
  volumeInput.addEventListener("input", () => {
    fill(volumeInput);
    volumeOutput.textContent = percent(Number(volumeInput.value));
    onVolume?.(Number(volumeInput.value));
  });
  const mute = switchControl(`${prefix}-muted`, W.labels.muted, { "data-setting": "muted" }, (on) => onMuted?.(on));
  const mutedInput = mute.input;

  presetRow.append(presetSelect, openButton, deleteButton);
  const desk = el("div", { class: "sound-desk" }, [
    kindRow,
    el("div", { class: "sound-desk-preset" }, [
      presetLabel,
      presetRow,
      saveForm,
      confirmRow,
      presetStatus,
    ]),
    el("div", { class: "sound-desk-level" }, [
      el("div", { class: "sound-field sound-field-slider sound-volume" }, [
        el("div", { class: "sound-field-head" }, [
          el("label", { class: "sound-desk-label", for: volumeId, text: W.labels.volume }),
          volumeOutput,
        ]),
        volumeInput,
        el("p", { class: "sound-note", id: volumeNoteId, text: W.volume_note }),
      ]),
      mute.row,
    ]),
  ]);

  // The meter: the value the sound is following. It is read, not moved: a bar with a mark in
  // the middle for the baseline, filled from that mark to the value. Before the engine reports
  // anything it says that it is not running.
  const meterMark = el("span", { class: "sound-meter-mark" });
  const meterFill = el("span", { class: "sound-meter-fill" });
  const meterTrack = el("div", { class: "sound-meter-track", role: "meter", "aria-label": W.meter.label }, [meterMark, meterFill]);
  meterTrack.setAttribute("aria-valuemin", "0");
  meterTrack.setAttribute("aria-valuemax", "1");
  const meterText = el("p", { class: "sound-meter-text" });
  const meter = el("div", { class: "sound-meter is-off" }, [
    el("p", { class: "sound-meter-label", text: W.meter.label }),
    meterTrack,
    el("div", { class: "sound-ends", "aria-hidden": "true" }, [el("span", { text: W.meter.ends[0] }), el("span", { text: W.meter.ends[1] })]),
    meterText,
  ]);
  const showControl = (value) => {
    const running = value !== undefined;
    const reading = typeof value === "number" && Number.isFinite(value);
    const held = reading ? Math.max(0, Math.min(1, value)) : 0.5;
    meter.classList.toggle("is-off", !running);
    meter.classList.toggle("is-empty", !reading);
    meterMark.style.left = `${held * 100}%`;
    meterFill.style.left = `${Math.min(held, 0.5) * 100}%`;
    meterFill.style.width = `${Math.abs(held - 0.5) * 100}%`;
    if (reading) meterTrack.setAttribute("aria-valuenow", held.toFixed(2));
    else meterTrack.removeAttribute("aria-valuenow");
    const words = !running ? W.meter.off : !reading ? W.meter.none : held > 0.52 ? W.meter.above : held < 0.48 ? W.meter.below : W.meter.at;
    meterTrack.setAttribute("aria-valuetext", words);
    // The two ends are written under the bar; the words below it are for when there is no value.
    meterText.textContent = reading ? "" : words;
  };

  // The groups: one shows at a time. In each, what is used most is on one side and what
  // "More…" opens is on the other, in a place that is kept for it, so nothing grows.
  const groups = GROUPS.map(({ name, main, more }) => {
    const headingId = `${prefix}-group-${name}`;
    const first = [el("h3", { id: headingId, text: W.groups[name] }), ...main.map(controlFor)];
    const extra = [...more.map(controlFor)];
    if (name === "beat") extra.push(el("p", { class: "sound-note", text: W.beat_note }));
    if (name === "following") {
      first.push(meter);
      extra.push(targetControls(), followingNote);
    }
    const sides = [];
    if (extra.length) {
      const extraId = `${prefix}-more-${name}`;
      const box = el("div", { class: "sound-more", id: extraId, hidden: true }, extra);
      const button = el("button", { type: "button", class: "sound-more-button", text: W.more[name][0], "data-more": name });
      button.setAttribute("aria-expanded", "false");
      button.setAttribute("aria-controls", extraId);
      button.addEventListener("click", () => {
        const open = box.hidden;
        box.hidden = !open;
        button.setAttribute("aria-expanded", String(open));
        button.textContent = W.more[name][open ? 1 : 0];
      });
      first.push(button);
      sides.push(el("div", { class: "sound-group-more" }, [box]));
    }
    sides.unshift(el("div", { class: "sound-group-main" }, first));
    return { name, section: el("section", { class: "sound-group", "data-group": name, "aria-labelledby": headingId }, sides) };
  });
  const tabs = createTabs({
    role: "sound-group",
    label: W.title,
    tabs: groups.map(({ name, section }) => ({ id: name, text: W.groups[name], content: section })),
  });
  tabs.element.classList.add("sound-groups");

  const root = el("form", { class: "sound-panel", "aria-label": W.title }, [
    head,
    desk,
    tabs.element,
  ]);
  root.addEventListener("submit", (event) => event.preventDefault());

  // Show the starting values; the preset list shows a shipped or saved preset when the
  // settings are exactly one of them.
  function matching() {
    return [...SHIPPED, ...own].find((p) => p.kind === kind && JSON.stringify(p.settings) === JSON.stringify(current))?.id;
  }
  for (const write of writers) write();
  refreshLive();
  fillPresets(matching() ?? "");
  showVolume(volume);
  mutedInput.checked = Boolean(muted);
  showControl(control);
  container.append(root);

  return {
    set(next = {}) {
      if (next.saved !== undefined) own = Array.isArray(next.saved) ? next.saved : [];
      if (next.settings !== undefined) {
        if (KINDS.includes(next.settings?.kind)) kind = next.settings.kind;
        current = normalise(next.settings, kind);
        followingNote.textContent = W.following_note[kind];
        for (const write of writers) write();
        refreshLive();
      }
      if (next.saved !== undefined || next.settings !== undefined) fillPresets(matching() ?? "");
      if (next.volume !== undefined) showVolume(next.volume);
      if (next.muted !== undefined) mutedInput.checked = Boolean(next.muted);
      if ("control" in next) showControl(next.control);
    },
    dispose() {
      root.remove();
    },
  };
}
