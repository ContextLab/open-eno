// A run of its own: every screen and every dialog, each tab and each opened "more" of it,
// in each state of the data this run can make, at the smallest window and at 1440 by 900.
// Nothing may scroll, nothing may be cut off, and every control lies inside the window.
import { ENTRIES_SHOWN } from "../screens/log.js";
import { all, app, click, el, everyPage, has, openLink, press, sessionEnded, size, snap, tabTo, text, type, until, untilSecond } from "./drive.js";
import { fits, scope } from "./fits.js";
import { WORDS } from "../wording.js";
import { invoke, register, sleep } from "./run.js";
import { prepareSession } from "./steps.js";

// The smallest window, the usual one, and one between them (a layout that holds at both
// ends can still break between, where a row first wraps).
const SIZES = [
  [1024, 700],
  [1200, 760],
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
        const moreName = more.dataset.role ?? label(more);
        more.click();
        await sleep(60);
        const key = `${at}${tabName}+${moreName}`;
        if (more.getAttribute("aria-expanded") !== "true") found.not_opened.push(key);
        else found.opened.push(key);
        await note(found, key, pictures);
        // Closed by the control that opened it; one that hides itself while open (the
        // preset's "Save as") by the cancel control it shows instead.
        if (seen(more)) more.click();
        else scope().querySelector(`[data-role="${(more.dataset.role ?? "").replace(/-open$/, "-cancel")}"]`)?.click();
        await sleep(60);
        if (more.isConnected && more.getAttribute("aria-expanded") === "true") found.not_closed.push(key);
      }
      // Every page of every paged list of this tab.
      for (const next of [...scope().querySelectorAll('[data-pager] [data-role$="-next"]')].filter(seen)) {
        let pages = 0;
        // The second and third pages, and the last (which may hold a single row).
        while (!next.disabled && next.isConnected && pages < 60) {
          next.click();
          pages += 1;
          if (pages <= 2 || next.disabled) await note(found, `${at}${tabName}>${label(next)}${pages}`, false);
        }
        // Back to the first page, so that the next tab and the next size page it as well.
        const back = next.closest("[data-pager]")?.querySelector('[data-role$="-prev"]');
        for (let i = 0; back && !back.disabled && back.isConnected && i < 60; i += 1) back.click();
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
    const found = { states: [], wrong: {}, pictures_not_taken: [], ellipsis: 0, opened: [], not_opened: [], not_closed: [] };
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

    // The same at its own speed with twelve long labels and a long task: every tab at every
    // size, and every page of the desk's labels.
    await stage("session_live_long", async () => {
      await runSession(a, { source: "demo1", kind: "focus", labels: [...LONG, ...Array.from({ length: 9 }, (_, i) => `${i} ${LONG[i % 3]}`.slice(0, 60))], until: 3 });
      await a.switchTask(LONG[2]);
      await sweep(found, "session_live_long", { pictures: true });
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
      const newest = new Date(Math.max(...list.sessions.map((s) => s.started_unix)) * 1000);
      newest.setHours(0, 0, 0, 0);
      newest.setDate(newest.getDate() - ((newest.getDay() + 6) % 7));
      const monday = newest.getTime() / 1000;
      const many = [];
      for (let i = 0; many.length < 200; i += 1) {
        const entry = list.sessions[i % list.sessions.length];
        // All in the week the Log opens on: ten minutes apart from that week's Monday.
        many.push({ ...entry, id: `${entry.id}-${i}`, started_unix: monday + 600 * i });
      }
      a.go("log");
      await sleep(300);
      a.currentScreen().show({ sessions: many, skipped: Array.from({ length: 30 }, (_, i) => ({ folder: `folder-${i}-${LONG[0]}`, reason: LONG[1] })) }, {});
      await sweep(found, "log_200", { pictures: true });
      el("log-view-tab-sessions").click();
      await sleep(100);
      info.log_200_count = text("entry-rows-count");
      info.log_200_sessions = new Set(everyPage("entry-rows", () => all("entry-row")).map((row) => row.dataset.id)).size;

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
      // A setting saved while the second page shows draws the Log anew: the page stays.
      el("entry-rows-next").click();
      const second = text("entry-rows-count");
      await a.saveSettings({ measure: "own" });
      await sleep(200);
      el("log-view-tab-sessions").click();
      info.page_after_a_setting_was_saved = { before: second, after: text("entry-rows-count") };
      await a.saveSettings({ measure: "app" });
    });

    // Messages in the head: a refusal the backend really makes, and the longest sentence the
    // app has, on the screen whose head has the least room and on the one with the most.
    // One too long for the head is opened whole in its dialog.
    await stage("messages", async () => {
      const strings = [];
      const walk = (o) => (typeof o === "string" ? strings.push(o) : o && typeof o === "object" ? Object.values(o).forEach(walk) : null);
      walk(WORDS);
      const longest = strings.sort((x, y) => y.length - x.length)[0];
      info.messages = { longest_letters: longest.length, read_whole: [], refusal: null };
      for (const screen of ["log", "start"]) {
        a.go(screen);
        await sleep(300);
        await a.call("read_session", { id: "../x" }).catch(() => {});
        info.messages.refusal = a.frame.alertText();
        await sweep(found, `message_refusal_${screen}`, { pictures: true });
        for (const kind of ["alert", "status"]) {
          a.frame.alert("");
          a.frame.status("");
          a.frame[kind](longest);
          await sweep(found, `message_long_${kind}_${screen}`, { pictures: true });
          for (const [w, h] of SIZES) {
            await size(w, h);
            // What just happened clears itself after a while: it is said again.
            a.frame[kind](longest);
            await sleep(100);
            if (!has(`${kind}-read`)) continue;
            click(`${kind}-read`);
            await until(() => a.dialog() === "message", 5000, "the message's dialog");
            await note(found, `message_whole_${kind}_${screen}@${w}`, true);
            if (text("message-words") === longest) info.messages.read_whole.push(`${kind} ${screen} ${w}`);
            all("dialog-close").at(-1)?.click();
            await until(() => a.dialog() === null, 5000, "the dialog to close");
          }
        }
        a.frame.alert("");
        a.frame.status("");
      }
    });

        // The rules must be able to fail. The window cannot be made smaller than the app's
    // smallest size, so the page is drawn at twice its size in the smallest window instead:
    // nothing then fits, and each kind of fault must be found. It is made larger by a
    // transform, which every version of the web view counts in the boxes it reports (the
    // boxes under the `zoom` property differ between versions).
    await stage("too_small", async () => {
      const kinds = (list) => ({
        document_scrolls: list.some((s) => s.startsWith("document:")),
        text_outside: list.some((s) => s.startsWith("text ")),
        control_outside: list.some((s) => /: box /.test(s)),
        count: list.length,
      });
      a.go("log");
      await sleep(300);
      await size(1024, 700);
      const twice = (node) => {
        node.style.transformOrigin = "0 0";
        node.style.transform = "scale(2)";
        return () => {
          node.style.transform = "";
          node.style.transformOrigin = "";
        };
      };
      const pageBack = twice(document.body);
      await sleep(300);
      info.too_small = { scale: new DOMMatrix(getComputedStyle(document.body).transform).a, log: kinds(fits().wrong) };
      pageBack();
      a.open("settings");
      await until(() => a.dialog() === "settings", 5000, "the settings dialog");
      // A dialog is drawn over the page, not in it: it is made larger itself.
      const dialogBack = twice(scope());
      await sleep(300);
      info.too_small.settings_dialog = { ...kinds(fits().wrong), scale: new DOMMatrix(getComputedStyle(scope()).transform).a };
      dialogBack();
      await sleep(200);
      info.too_small.fits_again_at_the_usual_size = fits().wrong;
      all("dialog-close").at(-1)?.click();
      await until(() => a.dialog() === null, 5000, "the dialog to close");
    });

    a.setStill(null);
    await size(1280, 800);
    info.states = found.states.length;
    info.states_that_do_not_fit = Object.keys(found.wrong).length;
    return info;
  },
  900000,
);
