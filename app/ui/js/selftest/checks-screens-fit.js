// The Fit screen on the desk recording (a real headset lying on a desk) and on the demo:
// the cards against the backend's contact events, the marks' colours in the 3D view, the
// advice, the signals, and pictures at two window sizes.
import { contactBySensor, contactMark, CARD_ORDER, worstContact } from "../screens/fit.js";
import { stateColours } from "../scene3d/fit-view.js";
import { WORDS } from "../wording.js";
import { contrastAudit } from "./audit.js";
import { app, el, has, press, setReplay, size, snap, text, until } from "./drive.js";
import { register, sleep } from "./run.js";

const W = WORDS.fit;
const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));

/** What the cards say, by sensor: the `data-state` and the word. */
function cardsNow() {
  return Object.fromEntries(
    CARD_ORDER.map((name) => {
      const card = el(`fit-card-${name}`);
      return [name, { state: card.dataset.state, word: card.querySelector(".contact-word").textContent }];
    }),
  );
}

async function pictures(info, name) {
  info.pictures ??= [];
  for (const [width, height] of [
    [1024, 700],
    [1440, 900],
  ]) {
    await size(width, height);
    window.scrollTo(0, 0);
    await sleep(250);
    const shot = await snap(`${name}_${width}`);
    info.pictures.push([`${name}_${width}`, shot.width, shot.height]);
  }
}

async function onRecording(which, info) {
  const a = app();
  setReplay(which);
  a.go("start");
  await a.saveUi({ replay_speed: 16 });
  await a.openRecording();
  // Before the first contact of this preview has been shown, the cards wait.
  a.state.contact = null;
  a.go("fit");
  if (info.waiting_shown_before_the_first_contact === undefined) {
    const cards = cardsNow();
    info.waiting_shown_before_the_first_contact = CARD_ORDER.every((n) => cards[n].state === "none" && cards[n].word === W.waiting);
    info.advice_while_waiting = text("fit-advice");
    await sleep(60);
    if (!a.state.contact) await snap("fit_waiting_1280");
  }
  let events = 0;
  const stop = a.subscribe((topic) => {
    if (topic === "contact") events += 1;
  });
  // The desk recording is a real one and its contacts change from second to second: which
  // second the fifth event shows depends on how fast this computer is. The check of the
  // warning needs a second with a contact that is off, so it waits for one.
  const anOff = () => Object.values(contactBySensor(a.state.contact) ?? {}).includes("off");
  await until(() => events >= 5 && (which !== "desk" || anOff()), 20000, "five contact events of the preview, and for the desk one with a contact off");
  stop();
  const out = {};
  const states = contactBySensor(a.state.contact);
  const cards = cardsNow();
  out.last_contact_event = a.state.contact;
  out.cards = cards;
  out.cards_equal_last_contact_event =
    states !== null && CARD_ORDER.every((n) => cards[n].state === states[n] && cards[n].word === W.states[states[n]]);
  out.off_contacts = CARD_ORDER.filter((n) => states?.[n] === "off").length;
  out.weak_contacts = CARD_ORDER.filter((n) => states?.[n] === "weak").length;
  const worst = worstContact(states);
  out.advice = text("fit-advice");
  out.advice_names_the_worst_sensor = worst ? out.advice.includes(worst.sensor) && out.advice === W.advice[worst.state][worst.sensor] : out.advice === W.advice.good;
  out.warning = el("fit-warning").hidden ? "" : text("fit-warning");
  out.off_warning_shown = out.warning === W.off_warning;
  // The drawing puts each contact on one side of the head: the screen says that the sides
  // have not been confirmed, in the brain view's own words.
  out.sides_words = has("fit-sides") ? text("fit-sides") : null;
  out.says_the_sides_are_not_confirmed = out.sides_words === WORDS.brain.sides && el("fit-sides").getClientRects().length > 0;
  out.start_button_enabled = !el("fit-start").disabled;
  out.contrast = contrastAudit();
  // The 3D view, when this computer draws one.
  await until(() => has("scene-canvas") || has("no-3d"), 10000, "the 3D view or its sentence");
  const view = a.screen() === "fit" ? currentView() : null;
  out.webgl = Boolean(view?.stage);
  if (view?.stage) {
    const colours = stateColours();
    out.marks_with_wrong_colour = [];
    out.mark_colours = {};
    for (const name of CARD_ORDER) {
      view.focus(name);
      view.stage.renderNow();
      const picture = view.stage.pixels();
      const at = view.stage.project(view.markPosition(name));
      const i = (Math.round(at.y) * picture.width + Math.round(at.x)) * 4;
      const seen = [picture.data[i], picture.data[i + 1], picture.data[i + 2]];
      const wanted = rgb(colours[states[name]]);
      out.mark_colours[name] = { seen, wanted, state: states[name] };
      if (seen.some((v, k) => Math.abs(v - wanted[k]) > 40)) out.marks_with_wrong_colour.push(name);
    }
    view.reset();
    view.stage.renderNow();
    const withHeadset = view.stage.pixels();
    view.setHeadsetShown(false);
    view.stage.renderNow();
    const without = view.stage.pixels();
    view.setHeadsetShown(true);
    view.stage.renderNow();
    let differ = 0;
    for (let i = 0; i < withHeadset.data.length; i += 4) {
      if (
        Math.abs(withHeadset.data[i] - without.data[i]) + Math.abs(withHeadset.data[i + 1] - without.data[i + 1]) + Math.abs(withHeadset.data[i + 2] - without.data[i + 2]) >
        24
      ) {
        differ += 1;
      }
    }
    out.headset_pixels = differ;
    out.view_size = [withHeadset.width, withHeadset.height];
  } else {
    out.no_3d_sentence_shown = has("no-3d") && text("no-3d") === WORDS.no_3d;
  }
  await pictures(out, `fit_${which}`);
  await size(1280, 800);
  info[which] = out;
}

let screen = null;
const currentView = () => screen?.parts?.view() ?? null;

register(
  "fit",
  async () => {
    const a = app();
    await a.ready;
    const info = {};
    // The screen the app shows is kept so that the check can ask its 3D view.
    const stop = a.subscribe((topic) => {
      if (topic === "screen") screen = a.currentScreen();
    });
    try {
      await onRecording("desk", info);
      await onRecording("demo", info);
      // A shape and a word for each state, whatever the recordings happened to hold.
      const box = document.createElement("div");
      document.body.append(box);
      const shapes = {};
      for (const state of ["good", "weak", "off"]) {
        const mark = contactMark(state);
        box.append(mark);
        const style = getComputedStyle(mark.querySelector(".mark"));
        shapes[state] = { word: mark.querySelector(".contact-word").textContent, radius: style.borderTopLeftRadius, clip: style.clipPath, colour: style.backgroundColor };
      }
      box.remove();
      info.shapes = shapes;
      const distinct = (key) => new Set(Object.values(shapes).map((s) => s[key])).size === 3;
      info.shape_and_word_for_every_state =
        distinct("word") &&
        distinct("colour") &&
        shapes.good.radius === "50%" &&
        shapes.weak.radius !== "50%" &&
        shapes.weak.clip === "none" &&
        shapes.off.clip !== "none" &&
        ["good", "weak", "off"].every((s) => shapes[s].word === W.states[s]);
      // Enter on a card turns the view to that contact.
      const view = currentView();
      const before = view?.stage ? view.stage.view().azimuth : null;
      await press("enter", "fit-card-C4");
      await sleep(120);
      const box3d = el("fit-view");
      info.enter_on_a_card_turned_the_view =
        box3d.dataset.sensor === "C4" && (view?.stage ? Math.abs(view.stage.view().azimuth - before) > 0.05 : true);
      info.signal_strip_drew_four_traces = screen.parts.strip.drawn() === 4;
      return info;
    } finally {
      stop();
      a.go("start");
    }
  },
  180000,
);
