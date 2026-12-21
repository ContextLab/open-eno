// A run of its own, in which the window is hidden: first hidden for 20 s of a session and
// shown again, then hidden for a whole session. A hidden window gets no animation frames and
// may be held back; the screen must be right all the same.
import { clock } from "../format.js";
import { labelOf, tally } from "../model/tally.js";
import { WORDS } from "../wording.js";
import { app, click, el, has, sessionEnded, text, until, untilSecond } from "./drive.js";
import { invoke, register, sleep } from "./run.js";
import { prepareSession } from "./steps.js";

register(
  "shown_again",
  async () => {
    const a = app();
    await prepareSession({ source: "demo16", kind: "focus", measure: "app", save: false, music: false });
    const info = {};
    click("start-session");
    await until(() => a.state.session?.live && a.screen() === "session", 15000, "the session to start");
    await untilSecond(70, 60000);
    await a.switchTask("Hidden for a while");
    await invoke("selftest_window", { shown: false, afterMs: 0 });
    await until(() => document.visibilityState === "hidden", 5000, "the window to hide");
    const hiddenAt = (await invoke("current_state")).session.second;
    // Twenty seconds of the session, by the backend's count.
    for (;;) {
      const now = await invoke("current_state");
      if (!now.session || now.session.second >= hiddenAt + 20 || now.session.phase === "ended") break;
      await sleep(50);
    }
    const seenWhileHidden = a.state.session.second;
    await invoke("selftest_window", { shown: true, afterMs: 0 });
    await until(() => document.visibilityState === "visible", 5000, "the window to show");
    const t0 = performance.now();
    let agreed = null;
    let last = null;
    while (performance.now() - t0 < 1000 && agreed === null) {
      const now = await invoke("current_state");
      const shown = {
        clock: text("session-clock"),
        state: text("session-state"),
        in_state: Number(el("time-in-state").dataset.seconds),
        task: text("task-current"),
        task_clock: text("task-clock"),
      };
      const wanted = {
        clock: clock(now.session.second),
        state: WORDS.states[labelOf(now.metrics, "app")],
        in_state: now.session.seconds.app.focused,
        task: now.session.task,
        task_clock: clock(now.session.task_s),
      };
      last = { shown, wanted };
      if (shown.clock === wanted.clock && shown.state === wanted.state && shown.in_state === wanted.in_state && shown.task === wanted.task && shown.task_clock.endsWith(wanted.task_clock)) {
        agreed = Math.round(performance.now() - t0);
      } else await sleep(20);
    }
    info.hidden_from_second = hiddenAt;
    info.page_had_second_while_hidden = seenWhileHidden;
    info.agreed_after_ms = agreed;
    info.last_comparison = last;
    info.screen_equals_current_state_within_a_second = agreed !== null;
    info.missed_words = text("missed-words");
    click("end-session");
    await sessionEnded(20000);
    a.go("start");
    return info;
  },
  120000,
);

register(
  "hidden_session",
  async () => {
    const a = app();
    await prepareSession({ source: "demo20", kind: "focus", measure: "app", save: true, music: false });
    const info = {};
    // Animation frames asked for while the window is hidden.
    let asked = 0;
    const real = window.requestAnimationFrame;
    window.requestAnimationFrame = (fn) => {
      if (document.visibilityState === "hidden") asked += 1;
      return real.call(window, fn);
    };
    let clockText = null;
    let inState = null;
    const stop = a.subscribe((topic) =>
      queueMicrotask(() => {
        if (topic !== "metrics" || a.screen() !== "session" || !has("session-clock")) return;
        clockText = text("session-clock");
        inState = Number(el("time-in-state").dataset.seconds);
      }),
    );
    try {
      click("start-session");
      await invoke("selftest_window", { shown: false, afterMs: 1000 });
      await until(() => a.state.session?.live && a.screen() === "session", 15000, "the session to start");
      const id = a.state.session.id;
      await sessionEnded(120000);
      const s = a.state.session;
      info.hidden_during = document.visibilityState;
      info.lines_received = s.lines.length;
      info.missed = s.missed;
      info.clock_text_at_end = clockText;
      const counted = tally(s.lines, "app");
      info.time_in_state = { shown: inState, tally: counted.focused, backend: s.ended_summary.seconds.app.focused };
      info.time_in_state_equals_tally = inState === counted.focused && counted.focused === s.ended_summary.seconds.app.focused;
      await until(() => a.screen() === "summary" && a.currentScreen()?.view?.() && has("totals"), 20000, "the Summary");
      const saved = await invoke("read_session", { id });
      const names = ["focused", "calm", "neither", "no_reading"];
      info.summary_totals = Object.fromEntries(names.map((name) => [name, Number(el(`totals-${name}`).dataset.seconds)]));
      info.summary_totals_equal_saved = names.every((name) => info.summary_totals[name] === saved.entry.seconds.app[name]) && saved.metrics.length === 300;
      await sleep(500);
      info.animation_frames_requested_by_screens = asked;
    } finally {
      stop();
      window.requestAnimationFrame = real;
    }
    return info;
  },
  180000,
);
