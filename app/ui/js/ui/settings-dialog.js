// The Settings dialog: which measure the screens show first, the mains frequency, the
// baseline length, whether sessions are saved, and the sessions folder by its name.
import { button, el, freshId, radioGroup, switchRow } from "../dom.js";
import { lastFolder } from "../format.js";
import { WORDS } from "../wording.js";
import { openDialog } from "./dialog.js";
import { createTabs } from "./tabs.js";

const W = WORDS.settings;

/** A small "what is this?" button that shows and hides one paragraph. */
export function whatIsThis(text, role, title = "") {
  const id = freshId("explain");
  const words = el("p", { class: "explain-words", id, role: `${role}-words`, text });
  words.hidden = true;
  // A second line for what holds only sometimes; empty and hidden unless the caller fills it.
  const also = el("p", { class: "field-note", role: `${role}-also`, hidden: true });
  const heading = el("h2", { class: "dialog-heading", role: `${role}-heading`, text: title });
  const closeButton = button(WORDS.nav.close, { role: `${role}-close` });
  // A dialog like the app's others: in the middle, the rest dimmed, closed by its button,
  // by Escape or by the link again. It covers neither the line it explains nor its neighbours
  // more than any dialog does, and it moves nothing.
  const box = el("dialog", { class: "dialog explain" }, [
    el("div", { class: "dialog-head" }, [heading, closeButton]),
    el("div", { class: "dialog-body" }, [words, also]),
  ]);
  box.setAttribute("aria-labelledby", (heading.id = `${id}-heading`));
  const link = el("button", { type: "button", class: "link-button", role, text: WORDS.what_is_this, "aria-expanded": "false", "aria-controls": id, "aria-haspopup": "dialog" });
  const show = (open) => {
    words.hidden = !open;
    link.setAttribute("aria-expanded", String(open));
    // Over a screen it is a dialog of its own. Inside a dialog it opens over that dialog
    // without taking the keys from it: Escape then closes the dialog it is part of.
    if (open && !box.open) link.closest("dialog") ? box.show() : box.showModal();
    if (!open && box.open) box.close();
  };
  link.addEventListener("click", () => show(words.hidden));
  closeButton.addEventListener("click", () => show(false));
  box.addEventListener("close", () => show(false));
  return { link, words, also, box, heading };
}

export function createSettingsDialog(app, { onClose } = {}) {
  let stop = null;
  const dialog = openDialog({
    name: "settings",
    title: W.heading,
    onClose: () => {
      stop?.();
      onClose?.();
    },
  });
  const status = el("p", { class: "dialog-status", role: "settings-status", "aria-live": "polite" });
  const saved = (promise) =>
    Promise.resolve(promise).then(
      () => (status.textContent = W.saved),
      () => (status.textContent = ""),
    );
  const settings = () => app.state.settings ?? {};

  const measure = radioGroup(
    W.measure,
    [
      { value: "app", label: WORDS.measure.app, note: W.measure_app },
      { value: "own", label: WORDS.measure.own, note: W.measure_own },
    ],
    { role: "measure", value: settings().measure, cards: true, onchange: (m) => saved(app.saveSettings({ measure: m })) },
  );
  const explainApp = whatIsThis(W.explain_app, "explain-app", WORDS.measure.app);
  const explainOwn = whatIsThis(W.explain_own, "explain-own", WORDS.measure.own);
  // Under each card, its explanation behind a small link.
  measure.group.append(
    el("div", { class: "settings-explains" }, [
      el("div", { class: "explain-holder" }, [explainApp.link, explainApp.box]),
      el("div", { class: "explain-holder" }, [explainOwn.link, explainOwn.box]),
    ]),
  );

  const mains = radioGroup(
    W.mains,
    [
      { value: 50, label: W.mains_50 },
      { value: 60, label: W.mains_60 },
    ],
    { role: "mains", value: settings().mains_hz, onchange: (hz) => saved(app.saveSettings({ mains_hz: Number(hz) })) },
  );

  const baselineId = freshId("baseline");
  const baseline = el("input", { class: "input input-number", id: baselineId, type: "number", min: "10", max: "600", step: "1", role: "baseline-length", inputmode: "numeric" });
  const baselineNote = el("p", { class: "field-note", id: `${baselineId}-note`, text: W.baseline_unit });
  baseline.setAttribute("aria-describedby", `${baselineId}-note`);
  baseline.addEventListener("change", () => {
    const value = Number(baseline.value);
    if (!Number.isInteger(value) || value < 10 || value > 600) {
      baselineNote.textContent = W.baseline_refused;
      baseline.setAttribute("aria-invalid", "true");
      return;
    }
    baseline.removeAttribute("aria-invalid");
    baselineNote.textContent = W.baseline_unit;
    saved(app.saveSettings({ baseline_s: value }));
  });

  const save = switchRow(W.save_sessions, { role: "save-sessions", onchange: (on) => saved(app.saveSettings({ save_sessions: on })) });

  const folderName = el("p", { class: "settings-folder-name", "data-typed": "", role: "sessions-folder" });
  const take = (answer) => {
    if (answer) {
      app.setSettings(answer);
      status.textContent = W.saved;
    }
  };
  const folder = el("section", { class: "settings-folder" }, [
    el("h3", { class: "settings-label", text: W.folder }),
    folderName,
    el("div", { class: "actions" }, [
      button(W.reveal, { role: "reveal-folder", onclick: () => app.call("reveal", { id: null }).catch(() => {}) }),
      button(W.choose_folder, { role: "choose-folder", onclick: () => app.call("choose_sessions_folder").then(take, () => {}) }),
      button(W.use_default, { role: "default-folder", onclick: () => app.call("use_default_sessions_folder").then(take, () => {}) }),
    ]),
  ]);

  // One section shows at a time, so the dialog is as high as its longest section and no more.
  const tabs = createTabs({
    role: "settings-view",
    label: W.heading,
    tabs: [
      { id: "measure", text: W.tabs.measure, content: [measure.group, el("p", { class: "field-note", text: W.measure_note })] },
      {
        id: "signal",
        text: W.tabs.signal,
        content: el("div", { class: "settings-row" }, [mains.group, el("div", { class: "field" }, [el("label", { for: baselineId, text: W.baseline }), baseline, baselineNote])]),
      },
      { id: "saving", text: W.tabs.saving, content: [save.row, folder] },
    ],
  });
  dialog.body.append(tabs.element, status);

  function show() {
    const s = settings();
    measure.set(s.measure);
    mains.set(s.mains_hz);
    if (document.activeElement !== baseline) baseline.value = String(s.baseline_s ?? "");
    save.set({ checked: Boolean(s.save_sessions) });
    // Only the last name of the folder is shown, never where it is.
    folderName.textContent = s.sessions_dir ? lastFolder(s.sessions_dir) : W.folder_default;
    folderName.title = folderName.textContent;
  }
  stop = app.subscribe((topic) => {
    if (topic === "settings") show();
  });
  show();
  return dialog;
}
