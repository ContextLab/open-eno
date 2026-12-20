// A run of its own: every screen and every dialog, each tab and each opened "more" of it,
// in each state of the data this run can make, at the smallest window and at 1440 by 900.
// Nothing may scroll, nothing may be cut off, and every control lies inside the window.
import { ENTRIES_SHOWN } from "../screens/log.js";
import { all, app, click, el, has, openLink, press, sessionEnded, size, snap, tabTo, text, type, until, untilSecond } from "./drive.js";
import { fits, scope } from "./fits.js";
import { invoke, register, sleep } from "./run.js";
import { prepareSession } from "./steps.js";

const SIZES = [
  [1024, 700],
  [1440, 900],
];
// Labels of the greatest length a label may have (60 characters).
const LONG = [
  "Reading the quarterly report and answering it line by line..",
  "Email: the long thread about the move to the new building...",
  "WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW",
];

// In view: laid out, and not in a tab that is away.
const seen = (node) => node.getClientRects().length > 0 && getComputedStyle(node).visibility !== "hidden";
const tabsNow = () => [...scope().querySelectorAll('[role="tab"]')].filter(seen);
const closedNow = () => [...scope().querySelectorAll('button[aria-expanded="false"]')].filter((b) => seen(b) && !b.disabled);
const label = (node) => (node.dataset.role ?? node.textContent.trim()).slice(0, 30);

/** Measure the state on the screen now under `key`, and take its picture if asked. */
async function note(found, key, picture) {
  await sleep(120);
  const { wrong, ellipsis } = fits();
  found.states.push(key);
  found.ellipsis += ellipsis;
  if (wrong.length) found.wrong[key] = wrong;
  if (picture) {
    // A picture's name may have 40 characters: the tab is named by its last word.
    const file = `fit_${key.replace(/[a-z]+-(view|group)-tab-/g, "").toLowerCase().replace(/[^a-z0-9]+/g, "_")}`.slice(0, 40);
    await snap(file, null, { viewport: true }).catch((error) => found.pictures_not_taken.push(`${file}: ${error.message ?? error}`));
  }
}

/** The state on the screen, each of its tabs, and each thing each tab can open, at both sizes. */
async function sweep(found, name, { pictures = false } = {}) {
  for (const [w, h] of SIZES) {
    await size(w, h);
    const at = `${name}@${w}`;
    await note(found, at, pictures);
    const tabs = tabsNow().length;
    for (let t = 0; t < Math.max(1, tabs); t += 1) {
      let tabName = "";
      if (tabs) {
        const tab = tabsNow()[t];
        if (!tab) break;
        tabName = `/${label(tab)}`;
        tab.click();
        await note(found, `${at}${tabName}`, pictures);
      }
      // Every "more" of this tab: opened, measured, closed again.
      for (let m = 0; m < closedNow().length; m += 1) {
        const more = closedNow()[m];
        const moreName = label(more);
        more.click();
        await note(found, `${at}${tabName}+${moreName}`, pictures);
        const back = [...scope().querySelectorAll('button[aria-expanded="true"]')].find((b) => label(b) === moreName) ?? scope().querySelector('button[aria-expanded="true"]');
        back?.click();
        await sleep(60);
      }
      // Every page of every paged list of this tab.
      for (const next of [...scope().querySelectorAll('[data-pager] [data-role$="-next"]')].filter(seen)) {
        let pages = 0;
        while (!next.disabled && next.isConnected && pages < 40) {
          next.click();
          pages += 1;
          if (pages <= 2) await note(found, `${at}${tabName}>${label(next)}${pages}`, false);
        }
      }
    }
    if (tabs) tabsNow()[0]?.click();
  }
}

async function dialog(found, a, which, name) {
  a.open(which);
  await until(() => a.dialog() === which, 5000, `the ${which} dialog`);
  await sweep(found, name, { pictures: true });
  all("dialog-close").at(-1)?.click();
  await until(() => a.dialog() === null, 5000, `the ${which} dialog to close`);
}

async function runSession(a, { source, kind, save = true, labels = [], until: second = null }) {
  await prepareSession({ source, kind, save });
  if (labels.length) await a.saveUi({ task_labels: labels });
  a.go("start");
  await until(() => has("start-session") && !el("start-session").disabled, 10000, "Start with a source");
  click("start-session");
  await until(() => a.state.session?.live && a.screen() === "session", 15000, "the session to start");
  if (second) await untilSecond(second, 120000);
}

register(
  "noscroll",
  async () => {
    const a = app();
    await a.ready;
    a.setStill(true);
    const found = { states: [], wrong: {}, pictures_not_taken: [], ellipsis: 0 };
    const info = { found, stages_that_stopped: {} };
    // A stage that stops says so and the next one goes on, so that one run shows everything.
    const stage = async (name, fn) => {
      try {
        await fn();
      } catch (error) {
        info.stages_that_stopped[name] = String(error?.message ?? error);
        if (a.dialog()) all("dialog-close").at(-1)?.click();
        if (a.state.session?.live) await a.endSession().catch(() => {});
      }
    };

    // Nothing saved, nothing open.
    await stage("empty", async () => {
      a.go("start");
      await until(() => has("open-recording"), 5000, "Start");
      await sweep(found, "start_empty", { pictures: true });
      a.go("log");
      await sleep(400);
      await sweep(found, "log_empty", { pictures: true });
      for (const which of ["settings", "about"]) await dialog(found, a, which, `${which}_dialog`);
    });

    // A Focus session on the demo at its own speed: the Session screen while it runs.
    await stage("session_live", async () => {
      await runSession(a, { source: "demo1", kind: "focus", labels: ["Email", "Reading"], until: 4 });
      await sweep(found, "session_baseline", { pictures: true });
      await dialog(found, a, "sound", "sound_dialog");
      await dialog(found, a, "fit", "fit_dialog");
      await a.endSession();
      await sessionEnded(20000);
    });

    // The fit check before a session, with good and with poor contacts.
    await stage("fit", async () => {
      for (const source of ["demo20", "desk20"]) {
        await openLink(source);
        a.go("fit");
        await until(() => a.state.contact?.contact && has("fit-view"), 10000, "the fit check");
        await sleep(1200);
        await sweep(found, `fit_${source}`, { pictures: true });
      }
    });

    // Whole sessions: Focus with tasks, long labels, Record only, the desk, and one not saved.
    const ids = {};
    await stage("sessions", async () => {
      const sessions = [
        { name: "focus", source: "demo20", kind: "focus", labels: ["Email", "Reading"], tasks: [[62, "Email"], [180, "Reading"]], at: 130 },
        { name: "long_labels", source: "demo20", kind: "focus", labels: [...LONG, ...Array.from({ length: 9 }, (_, i) => `${i} ${LONG[i % 3]}`.slice(0, 60))], tasks: [[62, LONG[0]], [120, LONG[1]], [180, LONG[2]]], at: 200 },
        { name: "record_only", source: "demo20", kind: "record_only", at: 100 },
        { name: "desk", source: "desk20", kind: "focus", at: 100 },
        { name: "not_saved", source: "demo20", kind: "meditation", save: false, at: 100 },
      ];
        for (const s of sessions) await stage(`session_${s.name}`, async () => {
        await runSession(a, { source: s.source, kind: s.kind, save: s.save ?? true, labels: s.labels ?? [] });
        for (const [second, task] of s.tasks ?? []) {
          await untilSecond(second, 60000);
          await a.switchTask(task);
        }
        await untilSecond(s.at, 60000);
        // The live screen is measured as it is at this second; the session goes on meanwhile.
        await size(1024, 700);
        await note(found, `session_${s.name}@1024`, true);
        for (const tab of tabsNow()) {
          tab.click();
          await note(found, `session_${s.name}@1024/${label(tab)}`, false);
        }
        tabsNow()[0]?.click();
        await size(1440, 900);
        await note(found, `session_${s.name}@1440`, true);
        await sessionEnded(120000);
        ids[s.name] = a.state.session.id;
        await until(() => a.screen() === "summary", 20000, "the Summary");
        await sleep(600);
        await sweep(found, `summary_${s.name}`, { pictures: true });
        if (s.kind !== "record_only") {
          a.go("network", s.save === false ? { live: true } : { id: ids[s.name], second: s.at });
          await until(() => a.currentScreen()?.built?.(), 20000, "the Network screen").catch(() => {});
          await sleep(600);
          await sweep(found, `network_${s.name}`, { pictures: true });
        }
      });
    });

    // Start with saved sessions and a recording open; the Log with them, with a folder it
    // cannot read, with its labels being edited, and with two hundred sessions.
    await stage("start_and_log", async () => {
      a.go("start");
      await until(() => has("start-session"), 5000, "Start");
      await sweep(found, "start_with_sessions", { pictures: true });
      await invoke("selftest_broken_folder", { present: true });
      a.go("log");
      await until(() => has("entry-table"), 10000, "the Log");
      await sweep(found, "log_sessions", { pictures: true });
      await invoke("selftest_broken_folder", { present: false });
      const list = await a.call("list_sessions");
      const many = [];
      for (let i = 0; many.length < 200; i += 1) {
        const entry = list.sessions[i % list.sessions.length];
        many.push({ ...entry, id: `${entry.id}-${i}`, started_unix: entry.started_unix - 3600 * i });
      }
      a.go("log");
      await sleep(300);
      a.currentScreen().show({ sessions: many, skipped: Array.from({ length: 30 }, (_, i) => ({ folder: `folder-${i}-${LONG[0]}`, reason: LONG[1] })) }, {});
      await sweep(found, "log_200", { pictures: true });

      // The buttons of a paged list, with the keyboard alone.
      await size(1024, 700);
      el("log-view-tab-sessions").click();
      await sleep(100);
      while (!el("entry-rows-prev").disabled) el("entry-rows-prev").click();
      const out = { count_before: text("entry-rows-count") };
      out.next_reached_by_tab = await tabTo("entry-rows-next", 150);
      await press("space");
      out.count_after = text("entry-rows-count");
      out.space_showed_the_next_page = out.count_after !== out.count_before && out.count_after.startsWith(`${ENTRIES_SHOWN + 1}–`);
      out.focus_after_the_last_page = document.activeElement?.dataset?.role ?? null;
      const back = await tabTo("entry-rows-prev", 150);
      await press("space");
      out.count_back = text("entry-rows-count");
      out.previous_reached_and_went_back = back && out.count_back === out.count_before;
      info.pager_by_keyboard = out;
    });

    a.setStill(null);
    await size(1280, 800);
    info.states = found.states.length;
    info.states_that_do_not_fit = Object.keys(found.wrong).length;
    return info;
  },
  900000,
);
