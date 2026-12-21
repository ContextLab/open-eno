// Run last in the front run, when every screen exists: each screen and dialog reached and
// used with the keyboard alone, and on each the contrast, the wording, the names of the
// controls and what Tab reaches.
import { WORDS } from "../wording.js";
import { contrastAudit, controlsWithoutName, motionAudit, showing, tabAudit, textAudit, textMatching } from "./audit.js";
import { app, el, press, setReplay, sessionEnded, tabTo, until, untilSecond } from "./drive.js";
import { expect, invoke, register, sleep } from "./run.js";
import { prepareSession } from "./steps.js";

const CAUTION = "They are not a measurement of how calm or focused you were";

register(
  "shell",
  async () => {
    const a = app();
    await a.ready;
    const info = {
      screens_reached_by_keyboard: [],
      dialogs_reached_by_keyboard: [],
      tabs_reached_by_keyboard: [],
      tabs_the_arrow_keys_did_not_reach: [],
      contrast: {},
      audits: {},
      controls_without_a_name: [],
      controls_tab_cannot_reach: [],
      text_not_from_wording_file: [],
      left_or_right_in_text: [],
      first_minute_in_text: [],
      caution_sentence_on_a_screen: false,
    };
    // The focus ring is drawn only in the window that takes the keys. Another program may
    // have come in front during the run: the window is brought back first.
    info.window_had_the_keys_at_first = document.hasFocus();
    if (!document.hasFocus()) {
      await invoke("selftest_window", { shown: true, afterMs: 0 });
      await until(() => document.hasFocus(), 5000, "the window to take the keys").catch(() => {});
    }
    info.window_has_the_keys = document.hasFocus();
    let headingFocused = true;
    let ringVisible = true;
    const list = await invoke("list_sessions");
    // What the backend says of sessions saved during this check (their names and notes).
    const extraData = [];
    const fromData = () => {
      const s = a.state.session;
      return [
        ...list.sessions.flatMap((entry) => [entry.id, ...entry.tasks.map((t) => t.label)]),
        ...list.skipped.flatMap((entry) => [entry.folder, entry.reason]),
        a.state.source?.name,
        s?.id,
        s?.folder_name,
        ...(s?.stretches ?? []).map((t) => t.label),
        ...(a.state.ui.task_labels ?? []),
        ...extraData,
        a.frame.alertText(),
        a.state.link?.reason,
        "open-eno-work-log.csv",
      ];
    };
    // A screen or dialog with tabs is looked at once for each tab, each reached with the
    // arrow keys from the one before it.
    const audit = async (name, isDialog = false) => {
      await auditOne(name, isDialog);
      const root = showing();
      const rows = [...root.querySelectorAll('[role="tablist"]')].filter((row) => row.getClientRects().length > 0 && getComputedStyle(row).visibility === "visible");
      for (const row of rows) {
        const tabs = [...row.querySelectorAll('[role="tab"]')];
        for (let i = 1; i <= tabs.length; i += 1) {
          const from = tabs[i - 1];
          const to = tabs[i % tabs.length];
          expect(await tabTo(from.dataset.role, 150), `Tab never reached ${from.dataset.role}`, info);
          await press("right");
          const there = document.activeElement === to && to.getAttribute("aria-selected") === "true" && from.getAttribute("aria-selected") === "false";
          if (!there) info.tabs_the_arrow_keys_did_not_reach.push(`${name}: ${to.dataset.role}`);
          else if (i < tabs.length) {
            info.tabs_reached_by_keyboard.push(`${name}: ${to.dataset.role}`);
            await auditOne(`${name}/${to.dataset.role}`, true);
          }
        }
      }
    };
    const auditOne = async (name, isDialog = false) => {
      const root = showing();
      const contrast = contrastAudit(root);
      const tab = await tabAudit(root);
      if (!isDialog) info.contrast[name] = contrast;
      info.audits[name] = { contrast, tab };
      info.controls_without_a_name.push(...controlsWithoutName(root).map((c) => `${name}: ${c}`));
      info.controls_tab_cannot_reach.push(...tab.missed.map((c) => `${name}: ${c}`));
      info.text_not_from_wording_file.push(...textAudit(root, fromData()).map((t) => `${name}: ${t}`));
      info.left_or_right_in_text.push(...textMatching(/\b(left|right)\b/i, root).map((t) => `${name}: ${t}`));
      info.first_minute_in_text.push(...textMatching(/first minute|first 60/i, root).map((t) => `${name}: ${t}`));
      if (textMatching(new RegExp(CAUTION), root).length) info.caution_sentence_on_a_screen = true;
      if (tab.controls > 0 && !tab.ring_visible) {
        ringVisible = false;
        // Said with the result: which screen, what was seen, and whether the window had the keys.
        (info.ring_not_seen ??= []).push({ screen: name, ring: tab.ring, window_has_the_keys: document.hasFocus() });
      }
    };
    const arrive = async (screen) => {
      await until(() => a.screen() === screen, 20000, `the ${screen} screen`);
      await sleep(150);
      if (document.activeElement?.dataset?.role !== "heading") headingFocused = false;
      info.screens_reached_by_keyboard.push(screen);
    };
    const use = async (role) => {
      expect(await tabTo(role), `Tab never reached ${role}`, info);
      await press("space");
    };
    const dialog = async (opener, name) => {
      await use(opener);
      await until(() => a.dialog() === name, 5000, `the ${name} dialog`);
      await sleep(150);
      info.dialogs_reached_by_keyboard.push(name);
      await audit(name, true);
      await press("escape");
      await until(() => a.dialog() === null, 5000, `the ${name} dialog to close`);
    };

    // Start, with no source and then with a recording.
    await a.saveSettings({ measure: "app", save_sessions: true });
    await a.saveUi({ kind: "focus", planned_s: null, music: true, brain_view: true, volume: 0, replay_speed: 1 });
    a.go("start");
    await arrive("start");
    setReplay("demo");
    await use("open-recording");
    await until(() => a.state.source?.name === "demo", 10000, "the recording to open");
    await audit("start");
    await dialog("open-settings", "settings");
    await dialog("open-about", "about");

    // A command the backend refuses is said in the alert line.
    await a.call("read_session", { id: "../x" }).catch(() => {});
    info.alert_after_refusal = a.frame.alertText();
    info.rejected_command_sentence_in_alert = /saved session/.test(info.alert_after_refusal) && el("alert").getClientRects().length > 0;

    await use("check-fit");
    await arrive("fit");
    await until(() => a.state.contact?.contact, 10000, "a contact reading").catch(() => {});
    await audit("fit");
    await use("fit-start");
    await arrive("session");
    // The recording plays at its own speed: the session must still be running when every
    // tab of the sound panel has been walked through.
    await untilSecond(45, 90000);
    await audit("session");
    await dialog("sound-settings", "sound");
    await use("end-session");
    await arrive("summary");
    await sessionEnded(20000);
    await audit("summary");
    // The way to the Network screen is on the Summary's brain tab: Tab to the tabs, the
    // arrow keys to that tab, Tab to the button.
    expect(await tabTo("summary-view-tab-overview", 150), "Tab never reached the Summary's tabs", info);
    for (let i = 0; i < 6 && document.activeElement?.dataset?.role !== "summary-view-tab-brain"; i += 1) await press("right");
    expect(document.activeElement?.dataset?.role === "summary-view-tab-brain", "the arrow keys never reached the brain tab", info);
    await use("explore-network");
    await arrive("network");
    await audit("network");
    await use("network-back");
    await until(() => a.screen() === "summary", 10000, "the summary again");
    await use("open-log");
    await arrive("log");
    await audit("log");

    // A saved session's Summary has one more tab, "Recording". A short session is saved (it
    // ends itself after 20 s), opened from the Log by keyboard, and every tab is walked.
    await prepareSession({ source: "demo4", kind: "focus", save: true });
    await invoke("selftest_session_limit", { seconds: 20 });
    await use("start-session");
    await arrive("session");
    const savedId = a.state.session.id;
    await sessionEnded(90000);
    extraData.push(...(await invoke("list_sessions")).sessions.flatMap((e) => [e.id, e.note, e.save_error, ...e.tasks.map((task) => task.label)]).filter(Boolean));
    await arrive("summary");
    await use("open-log");
    await arrive("log");
    expect(await tabTo("log-view-tab-days", 150), "Tab never reached the Log's tabs", info);
    for (let i = 0; i < 6 && document.activeElement?.dataset?.role !== "log-view-tab-sessions"; i += 1) await press("right");
    // Tab to the first session of the list, then on to the one just saved.
    expect(await tabTo("log-entry"), "Tab never reached the sessions of the Log", info);
    for (let i = 0; i < 30 && document.activeElement?.dataset?.id !== savedId; i += 1) await press("tab");
    expect(document.activeElement?.dataset?.id === savedId, "Tab never reached the saved session in the Log", info);
    await press("space");
    await arrive("summary");
    await until(() => Boolean(el("summary-view-tab-recording")), 10000, "the saved session's Summary");
    await audit("saved summary");

    // Reduced motion: with the app still nothing has a transition that takes time.
    const root = document.documentElement;
    const before = root.dataset.still;
    a.go("start");
    root.dataset.still = "false";
    const moving = motionAudit();
    root.dataset.still = "true";
    const still = motionAudit();
    root.dataset.still = before;
    info.motion = { moving, still, system_asks_for_less: matchMedia("(prefers-reduced-motion: reduce)").matches };
    info.still_stops_transitions =
      still.transitions === 0 && still.animations === 0 && (moving.transitions > 0 || info.motion.system_asks_for_less);
    info.focus_on_heading_after_each_change = headingFocused;
    info.focus_ring_visible = ringVisible;
    info.words = Object.keys(WORDS).length;
    return info;
  },
  // The walk through a second, saved, session adds about a minute and a half.
  540000,
);
