// A run of its own that makes the pictures the README and the guide show: every screen in a
// fixed state from the demo recording, with the app still, the window at 1440 by 900. Then
// each screen is measured in the smallest window the app allows.
import { WORDS } from "../wording.js";
import { textMatching } from "./audit.js";
import { all, app, click, el, has, openLink, sessionEnded, room, shown, size, snap, viewportSize, text, until, untilSecond } from "./drive.js";
import { register, sleep } from "./run.js";
import { prepareSession } from "./steps.js";

// A place on the disk, as any of the systems writes one.
const PATH = /(^|[\s"'(])(\/[\w.-]+){2,}|[A-Za-z]:\\|~\//;

/** One picture, with what the screen said when it was taken. */
async function shot(info, name, heading) {
  window.scrollTo(0, 0);
  await sleep(350);
  const picture = await snap(`shot_${name}`, null, { viewport: true });
  info[name] = {
    heading: text("heading"),
    screen_text_present: text("heading") === heading || (app().dialog() !== null && all("dialog-heading").some((h) => h.textContent === heading)),
    text_with_a_slash_path: textMatching(PATH),
    size: [picture.width, picture.height],
  };
}

const boxOf = (node) => node.getBoundingClientRect();
const named = (node) => node.dataset.role;

/** In the smallest window: what is cut off, and which neighbours cover each other. */
function measure() {
  const root = document.querySelector('[data-role="screen"]');
  const nodes = [...root.querySelectorAll("[data-role]")].filter((node) => shown(node));
  const cut = [];
  for (const node of nodes) {
    const style = getComputedStyle(node);
    if (style.display === "inline" || node.tagName === "CANVAS" || node.tagName === "INPUT" || node.tagName === "TEXTAREA" || node.tagName === "SELECT") continue;
    // An element that scrolls its own content shows all of it by scrolling.
    if (/(auto|scroll)/.test(style.overflowX + style.overflowY)) continue;
    if (node.scrollWidth > node.clientWidth + 1 || node.scrollHeight > node.clientHeight + 1) {
      cut.push(`${named(node)}: ${node.scrollWidth}x${node.scrollHeight} in ${node.clientWidth}x${node.clientHeight}`);
    }
    const box = boxOf(node);
    if (box.right > document.documentElement.clientWidth + 1 || box.left < -1) cut.push(`${named(node)}: outside the window's width`);
  }
  const overlapping = [];
  const parents = new Set(nodes.map((node) => node.parentElement));
  for (const parent of parents) {
    const siblings = [...parent.children].filter((node) => node.dataset.role && shown(node) && !["absolute", "fixed"].includes(getComputedStyle(node).position));
    for (let i = 0; i < siblings.length; i += 1) {
      for (let j = i + 1; j < siblings.length; j += 1) {
        const a = boxOf(siblings[i]);
        const b = boxOf(siblings[j]);
        if (!a.width || !a.height || !b.width || !b.height) continue;
        const wide = Math.min(a.right, b.right) - Math.max(a.left, b.left);
        const tall = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
        if (wide > 1 && tall > 1) overlapping.push(`${named(siblings[i])} and ${named(siblings[j])}`);
      }
    }
  }
  return { elements_cut_off: cut, elements_overlapping: overlapping, page_width: document.documentElement.scrollWidth, window_width: innerWidth };
}

async function small(info, screen, more = () => ({})) {
  await size(1024, 700);
  window.scrollTo(0, 0);
  await sleep(300);
  info.smallest_window[screen] = { ...measure(), ...more() };
  await viewportSize(1440, 900);
  await sleep(200);
}

register(
  "shots",
  async () => {
    const a = app();
    await a.ready;
    const info = { device_pixel_ratio: devicePixelRatio, smallest_window: {} };
    await viewportSize(1440, 900);
    info.room = await room();
    info.window = { inner: [innerWidth, innerHeight], outer: [outerWidth, outerHeight], client: [document.documentElement.clientWidth, document.documentElement.clientHeight], visual: [visualViewport.width, visualViewport.height] };
    a.setStill(true);
    await a.saveSettings({ measure: "app", save_sessions: true });
    await a.saveUi({ kind: "focus", planned_s: 1500, music: true, brain_view: true, volume: 0.4, muted: true, band: "alpha", show_links: true, task_labels: ["Email", "Reading"], replay_speed: 1 });

    // Start, with nothing opened yet.
    a.go("start");
    await until(() => has("open-recording"), 5000, "Start");
    await shot(info, "start", WORDS.start.heading);

    // Start with the demo recording open.
    await prepareSession({ source: "demo10", kind: "focus", measure: "app", save: true, music: true });
    await a.saveUi({ planned_s: null, muted: true, volume: 0.4, task_labels: ["Email", "Reading"] });
    a.go("start");
    await until(() => has("start-session") && !el("start-session").disabled, 10000, "Start with the recording");
    await shot(info, "start_recording_open", WORDS.start.heading);
    await small(info, "start");

    // The fit check on the demo.
    a.go("fit");
    await until(() => a.state.contact?.contact && has("fit-view"), 10000, "the fit check");
    await sleep(1500);
    await shot(info, "fit", WORDS.fit.heading);
    await small(info, "fit");

    // A Focus session on the demo.
    a.go("start");
    await until(() => has("start-session") && !el("start-session").disabled, 10000, "Start with the recording");
    click("start-session");
    await until(() => a.state.session?.live && a.screen() === "session", 15000, "the session to start");
    await untilSecond(62, 60000);
    await a.switchTask("Email");
    await untilSecond(127, 60000);
    await shot(info, "session", WORDS.session.heading.focus);
    info.session.second = a.state.session.second;
    click("sound-settings");
    await until(() => a.dialog() === "sound", 5000, "the sound dialog");
    await shot(info, "sound_settings", WORDS.session.sound_settings);
    all("dialog-close")[0].click();
    await until(() => a.dialog() === null, 5000, "the sound dialog to close");
    await small(info, "session", () => ({ end_session_in_view: el("end-session").getBoundingClientRect().bottom <= innerHeight && el("end-session").getBoundingClientRect().top >= 0 }));
    await untilSecond(180, 60000);
    await a.switchTask("Reading");
    await untilSecond(262, 60000);
    await shot(info, "session_no_reading", WORDS.session.heading.focus);
    info.session_no_reading.second = a.state.session.second;
    info.session_no_reading.state = text("session-state");
    await sessionEnded(60000);
    const focusId = a.state.session.id;

    // Its Summary.
    await until(() => a.screen() === "summary" && a.currentScreen()?.view?.() && has("task-table"), 20000, "the Summary");
    await sleep(800);
    await shot(info, "summary", WORDS.summary.heading);
    click(`explain-score-focus`);
    await shot(info, "summary_what_is_this", WORDS.summary.heading);
    click(`explain-score-focus`);
    await small(info, "summary");

    // The Network screen at second 130.
    a.go("network", { id: focusId, second: 130 });
    await until(() => a.currentScreen()?.built?.() && a.currentScreen().built().brain.view(), 20000, "the Network screen");
    await sleep(800);
    await shot(info, "network", WORDS.network.heading);
    await small(info, "network");

    // A Meditation session late on the Sunday, so that the Log has two days.
    await prepareSession({ source: "demo_late20", kind: "meditation", measure: "app", save: true, music: false });
    click("start-session");
    await until(() => a.state.session?.live && a.screen() === "session", 15000, "the second session to start");
    await untilSecond(150, 60000);
    await a.switchTask("Breathing");
    await sessionEnded(60000);

    a.go("log");
    await until(() => has("entry-table"), 10000, "the Log");
    await sleep(300);
    await shot(info, "log", WORDS.log.heading);
    await small(info, "log");

    // Settings and About.
    a.open("settings");
    await until(() => a.dialog() === "settings", 5000, "Settings");
    await shot(info, "settings", WORDS.settings.heading);
    all("dialog-close")[0].click();
    await until(() => a.dialog() === null, 5000, "Settings to close");
    a.open("about");
    await until(() => a.dialog() === "about", 5000, "About");
    await sleep(300);
    await shot(info, "about", WORDS.about.heading);
    all("dialog-close")[0].click();
    a.setStill(null);
    await size(1280, 800);
    return info;
  },
  300000,
);
