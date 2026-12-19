// The Start screen: the source in words, the kind and length of the session, three switches,
// the fit check and the start, and the newest saved sessions.
import { button, el, radioGroup, switchRow } from "../dom.js";
import { day, span, time } from "../format.js";
import { say, WORDS } from "../wording.js";

const W = WORDS.start;
export const KINDS = ["focus", "meditation", "record_only"];
export const LENGTHS = [900, 1500, 2700, null];
export const SPEEDS = [1, 4, 16];

/** The nav every screen outside a session carries: the work log, the settings and About. */
export function standardNav(app, frame, { log = true } = {}) {
  if (log) frame.nav.append(button(WORDS.nav.log, { role: "open-log", onclick: () => app.go("log") }));
  frame.nav.append(
    button(WORDS.nav.settings, { role: "open-settings", onclick: () => app.open("settings") }),
    button(WORDS.nav.about, { role: "open-about", onclick: () => app.open("about") }),
  );
}

/** One saved session as a line that opens its summary. */
export function sessionLine(app, entry) {
  const when = say(W.session_line, { day: day(entry.started_unix), time: time(entry.started_unix) });
  const row = el(
    "button",
    {
      type: "button",
      class: "recent-row",
      role: "recent-session",
      "aria-label": say(W.open_session, { day: day(entry.started_unix), time: time(entry.started_unix) }),
      onclick: () => app.go("summary", { id: entry.id }),
    },
    [
      el("span", { class: "recent-when", text: when }),
      el("span", { class: "recent-kind", text: WORDS.kinds[entry.kind] ?? "" }),
      el("span", { class: "recent-length figure", text: span(entry.actual_s) }),
      entry.finished ? null : el("span", { class: "tag", role: "recent-unfinished", text: W.unfinished }),
    ],
  );
  row.dataset.id = entry.id;
  return row;
}

export function createStart(app, frame) {
  frame.heading(W.heading);
  standardNav(app, frame);
  const ui = () => app.state.ui;

  // The source.
  const sourceWords = el("div", { class: "start-source-words", role: "source-words" });
  const openButton = button(W.open, { role: "open-recording", kind: "primary", onclick: () => app.openRecording().catch(() => {}) });
  const speed = radioGroup(
    W.speed,
    SPEEDS.map((s) => ({ value: s, label: W.speeds[s] })),
    { role: "speed", value: ui().replay_speed, onchange: (s) => app.setReplaySpeed(Number(s)).catch(() => {}) },
  );
  const source = el("section", { class: "start-source", role: "source" }, [
    el("div", { class: "start-source-main" }, [sourceWords, openButton]),
    speed.group,
  ]);

  // The choices.
  const kind = radioGroup(
    W.kind,
    KINDS.map((k) => ({ value: k, label: WORDS.kinds[k], note: WORDS.kind_notes[k] })),
    { role: "kind", value: ui().kind, cards: true, onchange: (k) => app.saveUi({ kind: k }).then(show) },
  );
  const length = radioGroup(
    W.length,
    LENGTHS.map((s) => ({ value: s ?? "none", label: W.lengths[s ?? "none"] })),
    {
      role: "length",
      value: ui().planned_s ?? "none",
      onchange: (s) => app.saveUi({ planned_s: s === "none" ? null : Number(s) }),
    },
  );
  const music = switchRow(W.music, { role: "switch-music", onchange: (on) => app.saveUi({ music: on }) });
  const brain = switchRow(W.brain_view, { role: "switch-brain", onchange: (on) => app.saveUi({ brain_view: on }) });
  const save = switchRow(W.save, { role: "switch-save", onchange: (on) => app.saveSettings({ save_sessions: on }) });
  const options = el("fieldset", { class: "start-options" }, [
    el("legend", { class: "visually-hidden", text: W.switches }),
    music.row,
    brain.row,
    save.row,
  ]);

  // The two ways on.
  const fit = button(W.check_fit, { role: "check-fit", onclick: () => app.go("fit") });
  const start = button(W.start, { role: "start-session", kind: "primary", onclick: () => app.startSession().catch(() => {}) });
  start.classList.add("btn-large");
  fit.classList.add("btn-large");
  const need = el("p", { class: "field-note", role: "need-source" });

  // The newest sessions.
  const recent = el("div", { class: "recent-list", role: "recent" });

  frame.body.classList.add("screen-start");
  frame.body.append(
    el("div", { class: "start" }, [
      el("div", { class: "desk start-desk" }, [source, kind.group, length.group, options, el("div", { class: "actions start-actions" }, [start, fit]), need]),
      el("div", { class: "start-side" }, [
        el("section", { class: "group start-recent" }, [el("h2", { class: "group-heading", text: W.recent }), recent]),
        el("p", { class: "start-privacy", role: "privacy", text: WORDS.privacy }),
      ]),
    ]),
  );

  function show() {
    const info = app.state.source;
    const now = ui();
    sourceWords.replaceChildren(
      ...(info
        ? [
            el("p", { class: "start-source-label", text: W.recording }),
            el("p", { class: "start-source-name", role: "source-name", text: info.name }),
            el("p", { class: "start-source-facts", role: "source-facts" }, [
              el("span", { text: say(W.recording_length, { span: span(info.seconds) }) }),
              info.lost > 0 ? el("span", { text: say(W.recording_lost, { n: info.lost }) }) : null,
            ]),
            info.finished ? null : el("p", { class: "field-note", text: W.recording_cut }),
          ]
        : [el("p", { class: "start-no-source", role: "no-source", text: W.no_source })]
      ).filter(Boolean),
    );
    openButton.textContent = info ? W.open_another : W.open;
    openButton.classList.toggle("btn-primary", !info);
    speed.set(now.replay_speed);
    kind.set(now.kind);
    length.set(now.planned_s ?? "none");
    const recordOnly = now.kind === "record_only";
    const lockedNote = recordOnly ? W.record_only_locked : "";
    music.set({ checked: !recordOnly && now.music, disabled: recordOnly, note: lockedNote });
    brain.set({ checked: !recordOnly && now.brain_view, disabled: recordOnly, note: "" });
    const viewing = Boolean(info) && !app.state.may_save;
    save.set({
      checked: !viewing && Boolean(app.state.settings?.save_sessions),
      disabled: viewing,
      note: viewing ? W.replay_not_saved : "",
    });
    fit.disabled = !info;
    start.disabled = !info;
    need.textContent = info ? "" : W.need_source;
  }

  let disposed = false;
  async function showRecent() {
    let list;
    try {
      list = await app.call("list_sessions");
    } catch {
      return;
    }
    if (disposed) return;
    const newest = [...list.sessions].sort((a, b) => b.started_unix - a.started_unix).slice(0, 3);
    recent.replaceChildren(
      ...(newest.length
        ? newest.map((entry) => sessionLine(app, entry))
        : [el("p", { class: "muted", role: "nothing-saved", text: W.nothing_saved })]),
    );
  }

  const stop = app.subscribe((topic) => {
    if (topic === "source" || topic === "settings") show();
  });
  show();
  showRecent();
  return {
    refresh: showRecent,
    dispose() {
      disposed = true;
      stop();
    },
  };
}
