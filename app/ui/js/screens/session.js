// The Session screen: the clock and the label of the moment first, then the task, the
// contacts, the sound and the two actions; beside them the brain view and the trace.
//
// Everything shown comes from the per-second lines and the `session` events the app keeps;
// the screen keeps no time of its own, so a window that was hidden shows where things stand
// as soon as it is shown again.
import { button, el, freshId, switchRow } from "../dom.js";
import { clock, span } from "../format.js";
import { labelOf, tally } from "../model/tally.js";
import { createBrainPanel } from "../ui/brain-panel.js";
import { createIndexTrace } from "../ui/index-trace.js";
import { createSignalStrip } from "../ui/signal-strip.js";
import { createTabs } from "../ui/tabs.js";
import { createTaskSwitch } from "../ui/task-switch.js";
import { say, WORDS } from "../wording.js";
import { contactBySensor, CARD_ORDER } from "./fit.js";

const W = WORDS.session;
/** How many of the latest seconds the trace of a running session shows. */
const TRACE_WINDOW_S = 600;
/** The level at which the app-style label begins, by kind. */
export const APP_LEVELS = { focus: 0.4, meditation: 1.3 };

/** The contacts in one line of words. */
export function contactWords(states) {
  if (!states) return W.contacts_none;
  const off = CARD_ORDER.filter((name) => states[name] === "off");
  const weak = CARD_ORDER.filter((name) => states[name] === "weak");
  const parts = [];
  if (off.length) parts.push(say(W.contacts_off, { sensors: off.map((n) => WORDS.sensors[n]).join(", ") }));
  if (weak.length) parts.push(say(W.contacts_weak, { sensors: weak.map((n) => WORDS.sensors[n]).join(", ") }));
  return parts.length ? parts.join(W.contacts_join) : W.contacts_all_good;
}

/** The level line and the shaded baseline of a session's trace under `measure`. */
export function traceLevels(session, measure) {
  if (measure === "own") {
    return { level: session.numbers?.enter_sd ?? null, baseline_closed_at: session.baseline?.closed_at_s ?? session.baseline_end_s ?? null };
  }
  return { level: APP_LEVELS[session.kind] ?? null };
}

/** One sentence that says what the trace's line, its dashed line and its strip are. */
export function traceLegend(kind, measure, level) {
  const L = W.trace_legend;
  if (typeof level !== "number") return L.no_level;
  return say(measure === "own" ? L.own : L.app[kind === "meditation" ? "meditation" : "focus"], { level: String(level) });
}

/** The latest value of the trace in words. */
export function traceWords(line, kind, measure) {
  if (!line) return "";
  if (measure === "own") {
    const z = kind === "meditation" ? line.calm_z : line.focus_z;
    return typeof z === "number" ? say(W.trace_value_own, { value: z.toFixed(1) }) : W.trace_none;
  }
  const value = line.app ? line.app[kind === "meditation" ? "calm" : "focus"] : null;
  return typeof value === "number" ? say(W.trace_value_app[kind], { value: value.toFixed(2) }) : W.trace_none;
}

export function createSession(app, frame) {
  const session = app.state.session;
  if (!session) {
    app.go("start");
    return null;
  }
  const kind = session.kind;
  const measure = app.state.settings?.measure === "own" ? "own" : "app";
  const recordOnly = kind === "record_only";
  const brainOn = !recordOnly && app.state.ui.brain_view;
  frame.heading(W.heading[kind]);
  // Nothing here leaves the screen of a session that runs: its way out is "End session".
  frame.standardNav(app, { session: true });
  frame.body.classList.add("screen-session");

  // The clock, the label, the time in state, the baseline.
  const time = el("span", { class: "session-clock numeral", role: "session-clock" });
  const planned = el("span", { class: "session-planned", role: "session-planned" });
  const state = el("p", { class: "session-state", role: "session-state" });
  const stateNote = el("p", { class: "field-note", role: "state-note" });
  const inState = el("p", { class: "session-in-state", role: "time-in-state" });
  const baseline = el("p", { class: "session-baseline", role: "baseline-words" });
  const usable = el("p", { class: "session-usable", role: "usable-signal" });
  const saveWords = el("p", { class: "field-note", role: "save-words" });
  const missed = el("p", { class: "field-note", role: "missed-words" });

  // The contacts.
  const contactLine = el("span", { role: "contact-summary" });
  const contacts = el("section", { class: "session-row" }, [
    el("h2", { class: "visually-hidden", text: W.contacts }),
    el("div", { class: "session-row-main" }, [
      contactLine,
      el("button", { type: "button", class: "link-button", role: "session-fit", text: W.contacts_open, onclick: () => app.open("fit") }),
    ]),
  ]);

  // The task.
  const taskBox = el("div", {});
  const task = createTaskSwitch(taskBox, {
    labels: app.state.ui.task_labels ?? [],
    onSwitch: (label) => app.switchTask(label),
    onNewLabel: (label) => app.saveUi({ task_labels: [...(app.state.ui.task_labels ?? []), label].slice(-12) }),
  });

  // The sound.
  const volumeId = freshId("volume");
  const volume = el("input", { class: "session-volume", id: volumeId, type: "range", min: "0", max: "1", step: "0.01", role: "session-volume" });
  volume.addEventListener("input", () => {
    const v = Number(volume.value);
    app.sound.setVolume(v);
    // Stored once the slider rests, not at every step of a drag.
    app.keepUi({ volume: v });
  });
  volume.addEventListener("change", () => app.saveUi({ volume: Number(volume.value) }));
  const mute = switchRow(WORDS.sound.labels.muted, {
    role: "session-mute",
    onchange: (on) => {
      app.sound.setMuted(on);
      app.saveUi({ muted: on });
    },
  });
  const soundWords = el("p", { class: "field-note", role: "sound-words" });
  const bringBack = button(W.sound_bring_back, { role: "sound-bring-back", onclick: () => app.soundBack().then(showSound, showSound) });
  const soundSettings = el("button", { type: "button", class: "link-button", role: "sound-settings", text: W.sound_settings, onclick: () => app.open("sound") });
  const soundControls = el("div", { class: "session-sound-controls" }, [
    el("div", { class: "session-volume-field" }, [el("label", { for: volumeId, text: WORDS.sound.labels.volume }), volume]),
    mute.row,
  ]);
  const sound = el("section", { class: "session-row", role: "session-sound" }, [
    el("div", { class: "session-row-main" }, [el("h2", { class: "session-label", text: W.sound }), session.music ? soundSettings : null]),
    session.music ? soundControls : null,
    el("div", { class: "session-row-main" }, [soundWords, bringBack]),
  ]);

  // A marker.
  const markerId = freshId("marker");
  const markerText = el("input", { class: "input", id: markerId, type: "text", maxlength: "60", role: "marker-text", autocomplete: "off" });
  markerText.placeholder = W.marker_text;
  const markerStatus = el("p", { class: "field-note", role: "marker-status", "aria-live": "polite" });
  const placeMarker = async () => {
    try {
      const placed = await app.addMarker(markerText.value.trim());
      markerText.value = "";
      markerStatus.textContent = say(W.marker_placed, { clock: clock(placed.session_s) });
    } catch {
      // The app says why in its alert line.
    }
  };
  markerText.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      placeMarker();
    }
  });
  const marker = el("section", { class: "session-row" }, [
    el("div", { class: "session-marker" }, [
      el("label", { class: "visually-hidden", for: markerId, text: W.marker_text }),
      markerText,
      button(W.marker, { role: "add-marker", onclick: placeMarker }),
    ]),
    markerStatus,
  ]);

  // The end.
  const end = button(W.end, { role: "end-session", kind: "danger", onclick: () => app.endSession().catch(() => {}) });
  end.classList.add("btn-large");

  // Beside them: the brain view and the trace, one at a time.
  const side = el("div", { class: "session-side" });
  const brainBox = el("div", { class: "session-brain" });
  const brain = brainOn ? createBrainPanel(brainBox, { live: true, app }) : null;
  let trace = null;
  let tabs = null;
  const traceWordsNode = el("p", { class: "session-trace-value", role: "trace-value" });
  if (!recordOnly) {
    const canvas = el("canvas", { class: "trace-canvas", role: "trace-canvas" });
    canvas.setAttribute("role", "img");
    canvas.setAttribute("aria-label", W.trace_alt);
    const traceBox = el("section", { class: "session-trace" }, [
      el("div", { class: "session-trace-head" }, [brain ? null : el("h2", { class: "group-heading", text: W.trace[kind] }), traceWordsNode]),
      canvas,
      el("p", { class: "field-note trace-legend", role: "trace-legend", text: traceLegend(kind, measure, traceLevels(session, measure).level) }),
      missed,
    ]);
    if (brain) {
      tabs = createTabs({
        role: "session-view",
        label: W.views,
        tabs: [
          { id: "brain", text: WORDS.brain.heading, content: brainBox },
          { id: "trace", text: W.trace[kind], content: traceBox },
        ],
      });
      side.append(tabs.element);
    } else side.append(traceBox);
    trace = createIndexTrace(canvas, { kind, measure, window_seconds: TRACE_WINDOW_S });
  }

  // Record only: the four signals, as the fit check shows them.
  let strip = null;
  if (recordOnly) {
    const box = el("div", {});
    side.append(el("section", { class: "session-signals" }, [el("h2", { class: "group-heading", text: WORDS.fit.signals }), box]));
    strip = createSignalStrip(box);
    if (app.state.trace) strip.push(app.state.trace);
  }

  frame.body.append(
    el("div", { class: `session${brainOn ? "" : " session-plain"}` }, [
      el("div", { class: "desk session-desk" }, [
        el("div", { class: "session-now" }, [
          el("p", { class: "session-time" }, [time, planned]),
          recordOnly ? null : state,
          recordOnly ? null : stateNote,
          recordOnly ? null : inState,
          recordOnly ? usable : null,
          recordOnly ? null : baseline,
        ]),
        taskBox,
        contacts,
        sound,
        marker,
        el("div", { class: "session-end" }, [end, saveWords]),
      ]),
      side,
    ]),
  );

  function showSound() {
    if (!session.music) {
      soundWords.textContent = W.sound_off;
      bringBack.hidden = true;
      return;
    }
    const status = app.sound.status();
    // Not playing: the context is held back, or (on a page that joined) it never started.
    const blocked = (status === "blocked" || (status === "off" && session.sound_failed === true)) && session.live;
    soundWords.textContent = blocked ? W.sound_blocked : "";
    bringBack.hidden = !blocked;
    if (document.activeElement !== volume) volume.value = String(app.state.ui.volume);
    mute.set({ checked: Boolean(app.state.ui.muted) });
  }

  function showContacts() {
    contactLine.textContent = contactWords(contactBySensor(app.state.contact));
  }

  let saidReconnecting = false;
  let saidSaveError = null;
  function showLink() {
    if (session.phase === "reconnecting") {
      const reason = app.state.link?.reason;
      frame.alert(reason ? say(W.reconnecting, { reason }) : W.reconnecting_plain);
      saidReconnecting = true;
    } else if (saidReconnecting) {
      // The signal is back: the sentence about it goes.
      frame.alert("");
      saidReconnecting = false;
    }
    if (session.save_error && session.save_error !== saidSaveError && session.phase !== "reconnecting") {
      frame.alert(session.save_error);
      saidSaveError = session.save_error;
    }
  }

  function show() {
    const lines = session.lines;
    const line = lines.length ? lines[lines.length - 1] : null;
    // The clock is the session's own second, as the backend counts it: the page may not
    // have every line (it was held back), and a long gap has no lines at all.
    time.textContent = clock(session.second);
    planned.textContent = session.planned_s ? say(W.clock_of, { clock: clock(session.planned_s) }) : "";
    if (!recordOnly) {
      const label = line ? labelOf(line, measure) : null;
      // The label alone.
      state.textContent = label ? WORDS.states[label] : "";
      state.dataset.label = label ?? "";
      const notClean = measure === "app" && line !== null && line.app !== null && line.app !== undefined && line.app_clean !== true;
      state.classList.toggle("not-clean", notClean);
      stateNote.textContent = notClean ? WORDS.measure.not_clean : "";
      // The backend's count up to its last word, and the lines since then.
      const which = kind === "meditation" ? "calm" : "focused";
      const counted = session.seconds?.[measure]?.[which];
      let since = lines.length;
      while (counted !== undefined && since > 0 && lines[since - 1].second > session.seconds_at) since -= 1;
      const seconds = counted === undefined ? tally(lines, measure)[which] : counted + tally(lines.slice(since), measure)[which];
      inState.textContent = say(W.in_state_line[kind], { span: span(seconds) });
      inState.dataset.seconds = String(seconds);
    } else {
      usable.textContent = line ? say(W.usable_line, { n: Math.round(100 * line.usable_fraction) }) : "";
    }
    const b = session.baseline;
    if (b?.closed_at_s !== null && b?.closed_at_s !== undefined) baseline.textContent = say(W.baseline_closed, { clock: clock(b.closed_at_s) });
    else if (session.phase === "baseline_waiting") baseline.textContent = say(W.baseline_waiting, { k: b.readings_s, needed: b.needed });
    else {
      // After a long gap the baseline is collected again, counted from where the new part began.
      const from = session.baseline_from_s ?? 0;
      baseline.textContent = say(from > 0 ? W.baseline_again : W.baseline_running, { now: clock(Math.max(0, session.second - from)), end: clock(b?.setting_s ?? session.baseline_s) });
    }
    baseline.dataset.phase = session.phase;
    task.set(session.task, session.task_s);
    saveWords.textContent = session.saved ? say(W.saving, { folder: session.folder_name ?? "" }) : W.not_saved;
    const gap = session.missed.length ? session.missed[session.missed.length - 1] : null;
    missed.textContent = gap ? say(W.missed, { from: gap[0], to: gap[1] }) : "";
    brain?.setLines(lines, line ? line.second : 0);
    if (trace) {
      const stretches = session.stretches.map((s, i) => ({ ...s, end_s: session.stretches[i + 1]?.start_s ?? null }));
      trace.set(lines, stretches, traceLevels(session, measure));
      traceWordsNode.textContent = traceWords(line, kind, measure);
    }
  }

  const stop = app.subscribe((topic) => {
    if (topic === "metrics") show();
    else if (topic === "session") {
      show();
      showLink();
    } else if (topic === "contact") showContacts();
    else if (topic === "trace") strip?.push(app.state.trace);
    else if (topic === "link") showLink();
    else if (topic === "settings") showSound();
    else if (topic === "ending") {
      end.disabled = true;
      end.textContent = W.ending;
    } else if (topic === "not_ended") {
      // The backend refused to end it: the button is there to try again.
      end.disabled = false;
      end.textContent = W.end;
    }
  });
  const stopSound = app.sound.onStatus?.(() => showSound());
  show();
  showContacts();
  showSound();
  showLink();

  return {
    trace: () => trace,
    brain: () => brain,
    dispose() {
      stop();
      stopSound?.();
      task.dispose();
      brain?.dispose();
      trace?.dispose();
      strip?.dispose();
    },
  };
}
