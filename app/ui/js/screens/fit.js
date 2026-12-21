// The Fit screen: the head with the headset on it, the four contacts as the backend reports
// them, one line of advice for the worst one, and the four signals. Opened from a running
// session it is a dialog over the session.
import { button, el } from "../dom.js";
import { createFitView } from "../scene3d/fit-view.js";
import { loadJson, loadMeshes } from "../scene3d/meshes.js";
import { openDialog } from "../ui/dialog.js";
import { createSignalStrip } from "../ui/signal-strip.js";
import { SIDES_CONFIRMED, say, WORDS } from "../wording.js";

const W = WORDS.fit;
/** The order the cards stand in; the `contact` event's order is A2, A1, C4, C3. */
export const CARD_ORDER = ["C3", "C4", "A1", "A2"];
const EVENT_ORDER = ["A2", "A1", "C4", "C3"];

/** The contact of each sensor from a `contact` event's payload, or null when it has none. */
export function contactBySensor(event) {
  if (!event || !Array.isArray(event.contact)) return null;
  return Object.fromEntries(EVENT_ORDER.map((name, i) => [name, event.contact[i]]));
}

/** The worst contact: an off one before a weak one, in the order of the cards; null when all are good. */
export function worstContact(states) {
  if (!states) return null;
  for (const wanted of ["off", "weak"]) {
    const sensor = CARD_ORDER.find((name) => states[name] === wanted);
    if (sensor) return { sensor, state: wanted };
  }
  return null;
}

/** The mark and the word of a contact's state: a shape and a colour, never colour alone. */
export function contactMark(state) {
  const known = state === "good" || state === "weak" || state === "off";
  return el("span", { class: "contact-state", "data-state": known ? state : "none" }, [
    el("span", { class: `mark mark-${known ? state : "none"}`, "aria-hidden": "true" }),
    el("span", { class: "contact-word", text: known ? W.states[state] : W.waiting }),
  ]);
}

/**
 * The parts both the screen and the dialog show. Returns the elements and `dispose()`.
 * `app` gives the state and the events.
 */
function createFitParts(app) {
  const viewBox = el("div", { class: "fit-view", role: "fit-view" });
  const cards = {};
  const list = el(
    "div",
    { class: "fit-cards" },
    CARD_ORDER.map((name) => {
      const state = el("span", { class: "fit-card-state" });
      const card = el(
        "button",
        {
          type: "button",
          class: "fit-card",
          role: `fit-card-${name}`,
          "aria-label": say(W.turn_to, { sensor: WORDS.sensors[name] }),
          onclick: () => view?.focus(name),
        },
        [
          el("span", { class: "fit-card-head" }, [el("span", { class: "fit-card-name", text: WORDS.sensors[name] }), state]),
          el("span", { class: "fit-card-where", text: W.where[name] }),
        ],
      );
      cards[name] = { card, state };
      return card;
    }),
  );
  const advice = el("p", { class: "fit-advice", role: "fit-advice" });
  const warning = el("p", { class: "fit-warning", role: "fit-warning" });
  const ended = el("p", { class: "field-note", role: "fit-ended" });
  const stripBox = el("div", { class: "fit-strip" });
  const strip = createSignalStrip(stripBox);
  const reset = button(W.view_reset, { role: "fit-reset", onclick: () => view?.reset() });
  let view = null;
  let disposed = false;

  function show() {
    const states = contactBySensor(app.state.contact);
    for (const name of CARD_ORDER) {
      const state = states ? states[name] : null;
      cards[name].card.dataset.state = state ?? "none";
      cards[name].state.replaceChildren(contactMark(state));
      // The name a screen reader says holds the state too.
      cards[name].card.setAttribute(
        "aria-label",
        `${WORDS.sensors[name]}: ${state ? W.states[state] : W.waiting}. ${say(W.turn_to, { sensor: WORDS.sensors[name] })}`,
      );
    }
    const worst = worstContact(states);
    advice.textContent = !states ? "" : worst ? W.advice[worst.state][worst.sensor] : W.advice.good;
    warning.textContent = worst ? (worst.state === "off" ? W.off_warning : W.weak_warning) : "";
    warning.hidden = !worst;
    ended.textContent = app.state.link?.state === "ended" && !app.state.session?.live ? W.contact_ended : "";
    view?.setContact(states);
  }

  const stop = app.subscribe((topic, detail) => {
    if (topic === "contact" || topic === "link" || topic === "source") show();
    else if (topic === "trace") strip.push(detail);
    else if (topic === "still") view?.stage?.setStill(app.state.still);
  });
  show();
  if (app.state.trace) strip.push(app.state.trace);

  Promise.all([loadMeshes(), loadJson("fit.json")])
    .then(([meshes, fit]) => {
      if (disposed) return;
      view = createFitView(viewBox, meshes, fit, { still: app.state.still });
      show();
    })
    .catch((error) => app.frame.alert(String(error?.message ?? error)));

  return {
    viewBox,
    list,
    advice,
    warning,
    ended,
    stripBox,
    reset,
    strip,
    view: () => view,
    dispose() {
      disposed = true;
      stop();
      strip.dispose();
      view?.dispose();
    },
  };
}

function layout(parts, actions) {
  parts.viewBox.append(parts.reset);
  return el("div", { class: "fit" }, [
    el("div", { class: "fit-stage" }, [
      parts.viewBox,
      // The drawing puts each sensor on one side of the head; which side is not known.
      SIDES_CONFIRMED ? null : el("p", { class: "field-note fit-sides", role: "fit-sides", text: WORDS.brain.sides }),
    ]),
    // The contacts and what to do about them, and under them the signals themselves: the
    // head has the whole height of its side.
    el("div", { class: "fit-side" }, [
      el("div", { class: "desk fit-desk" }, [parts.list, parts.advice, parts.warning, parts.ended, actions ? el("div", { class: "actions fit-actions" }, actions) : null]),
      el("section", { class: "group fit-signals" }, [el("h2", { class: "group-heading", text: W.signals }), parts.stripBox]),
    ]),
  ]);
}

/** The Fit screen. */
export function createFit(app, frame) {
  frame.heading(W.heading);
  const parts = createFitParts(app);
  const start = button(W.start, { kind: "primary", role: "fit-start", onclick: () => app.startSession() });
  start.classList.add("btn-large");
  frame.standardNav(app, { back: { role: "fit-back", go: () => app.go("start") } });
  frame.body.append(layout(parts, [start]));
  frame.body.classList.add("screen-fit");
  const sync = () => {
    start.disabled = !app.state.source;
  };
  const stop = app.subscribe((topic) => {
    if (topic === "source") sync();
  });
  sync();
  return {
    parts,
    dispose() {
      stop();
      parts.dispose();
    },
  };
}

/** The fit check as a dialog over a running session. Escape or its button closes it. */
export function createFitDialog(app, { onClose } = {}) {
  let parts = null;
  const dialog = openDialog({
    name: "fit",
    title: W.heading,
    wide: true,
    closeText: W.back_to_session,
    onClose: () => {
      parts?.dispose();
      onClose?.();
    },
  });
  parts = createFitParts(app);
  dialog.body.append(layout(parts, null));
  return { ...dialog, parts };
}
