// A run of its own: what the Session screen shows when the page did not get every event (it
// was held back, or it was loaded while the session ran), and when the session began a new
// part with a new baseline. The screen is compared with what the backend says.
import { mountApp } from "../app.js";
import { setHeld } from "../backend.js";
import { clock } from "../format.js";
import { labelOf } from "../model/tally.js";
import { WORDS, say } from "../wording.js";
import { ROUTES, all, app, click, el, everyPage, has, sessionEnded, setApp, size, snap, text, until, untilSecond, viewportSize } from "./drive.js";
import { fits } from "./fits.js";
import { invoke, register, sleep } from "./run.js";
import { prepareSession } from "./steps.js";

const W = WORDS.session;

/** What the desk shows now, and what the backend's own numbers would have it show. */
async function compare(measure = "app", kind = "focus") {
  const now = await invoke("current_state");
  const shown = {
    clock: text("session-clock"),
    state: text("session-state"),
    in_state: Number(el("time-in-state").dataset.seconds),
    task: text("task-current"),
  };
  const wanted = {
    clock: clock(now.session.second),
    state: WORDS.states[labelOf(now.metrics, measure)],
    in_state: now.session.seconds[measure][kind === "meditation" ? "calm" : "focused"],
    task: now.session.task ?? W.task_none,
  };
  return { shown, wanted, equal: JSON.stringify(shown) === JSON.stringify(wanted), second: now.session.second, phase: now.session.phase };
}

/** Compare until the two agree, for at most `ms`. */
async function agree(ms = 1000) {
  const t0 = performance.now();
  let last = null;
  while (performance.now() - t0 < ms) {
    last = await compare();
    if (last.equal) return { ...last, after_ms: Math.round(performance.now() - t0) };
    await sleep(20);
  }
  return { ...last, after_ms: null };
}

// The page gets no events for a minute of an unsaved session: its lines are nowhere to be
// read back. The clock and the time under the label must be the backend's all the same.
register(
  "held_back",
  async () => {
    const a = app();
    await prepareSession({ source: "demo4", kind: "focus", measure: "app", save: false, music: false });
    const info = {};
    click("start-session");
    await until(() => a.state.session?.live && a.screen() === "session", 15000, "the session to start");
    try {
      await untilSecond(70, 60000);
      await a.switchTask("Held back");
      const from = (await invoke("current_state")).session.second;
      setHeld(true);
      for (;;) {
        const now = await invoke("current_state");
        if (!now.session || now.session.second >= from + 60 || now.session.phase === "ended") break;
        await sleep(50);
      }
      info.held_from_second = from;
      info.page_had_second_while_held = a.state.session.second;
      info.lines_the_page_had_while_held = a.state.session.lines.length;
      info.backend_second_at_release = (await invoke("current_state")).session.second;
      setHeld(false);
      await a.refresh();
      info.at_release = await agree(1000);
      info.missed_words = text("missed-words");
      info.missed_sentence_names_the_gap = /seconds \d+ to \d+/.test(info.missed_words);
      // And it stays right: twenty seconds on, with only the lines since.
      await untilSecond(info.backend_second_at_release + 20, 30000);
      info.twenty_seconds_on = await agree(1000);
      info.lines_the_page_has = a.state.session.lines.length;
      info.page_misses_lines = info.lines_the_page_has < info.twenty_seconds_on.second - 30;
      info.screen_equals_backend_at_release = info.at_release.equal;
      info.screen_equals_backend_twenty_seconds_on = info.twenty_seconds_on.equal;
      await snap("held_back_1440");
    } finally {
      setHeld(false);
      await a.endSession().catch(() => {});
    }
    a.go("start");
    return info;
  },
  150000,
);

// A gap of 300 s between two parts: longer than a baseline is kept for. The session goes on
// in a new part with a new baseline, and the gap has no lines at all.
register(
  "new_baseline",
  async () => {
    const a = app();
    await prepareSession({ source: "demo_gap20", kind: "focus", measure: "app", save: true, music: false });
    const info = {};
    click("start-session");
    await until(() => a.state.session?.live && a.screen() === "session", 15000, "the session to start");
    try {
      await until(() => a.state.session.phase === "reconnecting", 60000, "the link to be lost");
      const at = a.state.session.second;
      info.second_when_lost = at;
      info.baseline_words_before = text("baseline-words");
      await until(() => a.state.session.phase !== "reconnecting" && a.state.session.second > at + 2, 60000, "the session to go on");
      await sleep(80);
      const now = await invoke("current_state");
      const b = now.session.baseline;
      info.session_event = { second: now.session.second, phase: now.session.phase, baseline: b, baseline_from_s: now.session.baseline_from_s, gap_without_lines: now.session.seconds.gap_without_lines };
      info.new_part_begins_after_the_gap = now.session.baseline_from_s >= at + 300 && now.session.seconds.gap_without_lines >= 299;
      info.phase_is_baseline_again = now.session.phase === "baseline" && b.closed_at_s === null;
      // The words on the desk, read together with the session they are about.
      let seen = null;
      for (let i = 0; i < 40 && !seen?.equal; i += 1) {
        const s = a.state.session;
        const wanted = say(W.baseline_again, { now: clock(s.second - s.baseline_from_s), end: clock(s.baseline.setting_s) });
        seen = { words: text("baseline-words"), wanted, clock: text("session-clock"), clock_wanted: clock(s.second), equal: text("baseline-words") === wanted && text("session-clock") === clock(s.second) };
        if (!seen.equal) await sleep(25);
      }
      info.after_the_gap = seen;
      info.says_a_new_baseline_with_its_own_progress = seen.equal;
      info.progress_is_within_the_setting = a.state.session.second - a.state.session.baseline_from_s <= b.setting_s;
      info.missed_words = text("missed-words");
      info.no_held_back_sentence = info.missed_words === "";
      info.agrees_with_backend = await agree(1000);
      await snap("new_baseline_1440");
      // The new baseline closes in its turn.
      await until(() => a.state.session.baseline?.closed_at_s !== null || !a.state.session.live, 60000, "the new baseline to close");
      const closed = a.state.session.baseline.closed_at_s;
      info.new_baseline_closed_at = closed;
      info.baseline_from_s = a.state.session.baseline_from_s;
      info.closed_no_sooner_than_its_setting = closed !== null && closed - a.state.session.baseline_from_s >= b.setting_s;
      info.closed_words = a.state.session.live ? text("baseline-words") : null;
      info.closed_words_right = info.closed_words === null || info.closed_words === say(W.baseline_closed, { clock: clock(a.state.session.baseline.closed_at_s) });
      await sessionEnded(60000);
    } finally {
      await a.endSession().catch(() => {});
    }
    a.go("start");
    return info;
  },
  200000,
);

// The same long gap, with the page held back from before its end until some seconds into the
// new part: the first lines of the new part never reach the page. The seconds of the gap had
// no line and are not called missed; the seconds after it that the page did not get are.
register(
  "gap_then_held",
  async () => {
    const a = app();
    await prepareSession({ source: "demo_gap20", kind: "focus", measure: "app", save: false, music: false });
    const info = {};
    click("start-session");
    await until(() => a.state.session?.live && a.screen() === "session", 15000, "the session to start");
    try {
      await until(() => a.state.session.phase === "reconnecting", 60000, "the link to be lost");
      info.last_line_before_the_gap = a.state.session.lines.at(-1).second;
      setHeld(true);
      let now = null;
      for (;;) {
        now = await invoke("current_state");
        if (!now.session || now.session.phase === "ended") break;
        if (now.session.baseline_from_s > 0 && now.session.second >= now.session.baseline_from_s + 4) break;
        await sleep(20);
      }
      info.backend_at_release = { second: now.session?.second, baseline_from_s: now.session?.baseline_from_s, phase: now.session?.phase };
      setHeld(false);
      const from = now.session.baseline_from_s;
      await until(() => a.state.session.lines.at(-1).second > from && a.state.session.baseline_from_s === from, 20000, "a line of the new part and its session event");
      await sleep(80);
      const s = a.state.session;
      info.first_line_the_page_got_after_the_gap = s.lines.find((line) => line.second > from).second;
      info.first_lines_of_the_new_part_never_arrived = info.first_line_the_page_got_after_the_gap > from + 1;
      info.missed = s.missed.map((run) => [...run]);
      info.missed_is_only_what_followed_the_gap =
        s.missed.length === 1 && s.missed[0][0] === from + 1 && s.missed[0][1] === info.first_line_the_page_got_after_the_gap - 1;
      info.missed_words = text("missed-words");
      info.words_name_those_seconds = info.missed_words === say(W.missed, { from: from + 1, to: info.first_line_the_page_got_after_the_gap - 1 });
    } finally {
      setHeld(false);
      await a.endSession().catch(() => {});
    }
    a.go("start");
    return info;
  },
  150000,
);

// The app is mounted again while a session runs, as a page that loads then: it must show
// that session and be able to end it.
register(
  "loaded_during_a_session",
  async () => {
    let a = app();
    await prepareSession({ source: "demo4", kind: "focus", measure: "app", save: true, music: false });
    const info = {};
    click("start-session");
    await until(() => a.state.session?.live && a.screen() === "session", 15000, "the session to start");
    const id = a.state.session.id;
    await untilSecond(30, 60000);
    await a.switchTask("Before the page loaded");
    await untilSecond(40, 60000);
    // The page goes; the session does not.
    a.dispose();
    const root = document.getElementById("app");
    root.replaceChildren();
    a = mountApp(root, { routes: ROUTES });
    setApp(a);
    await a.ready;
    await sleep(300);
    try {
      info.screen_after_loading = a.screen();
      info.session_known = a.state.session?.id === id && a.state.session?.live === true;
      info.shows_the_session = a.screen() === "session" && has("end-session") && !el("end-session").disabled;
      if (info.shows_the_session) {
        info.at_load = await agree(1500);
        info.screen_equals_backend_after_loading = info.at_load.equal;
        info.heading = text("heading");
        info.lines_read_back = a.state.session.lines.length;
        info.lines_read_back_from_the_saved_session = a.state.session.lines.length >= 30;
        await snap("loaded_during_session_1440");
        click("end-session");
        await until(() => a.screen() === "summary" && a.currentScreen()?.view?.(), 20000, "the Summary");
        info.ended_and_summary_shown = a.currentScreen().view().id === id;
      } else {
        info.start_refused = await a.call("start_session", { args: { kind: "focus", planned_s: null, task: null, save: false, sound: null } }).then(
          () => "started",
          (e) => String(e),
        );
      }
    } finally {
      const now = await invoke("current_state");
      if (now.running) await invoke("end_session").catch(() => {});
    }
    a.go("start");
    return info;
  },
  150000,
);

/** Open the Log's sessions, find the session `id`, press its "Note" and read what is shown. */
async function noteInLog(a, id, said, info, picture) {
  a.go("log");
  await until(() => a.screen() === "log" && Boolean(a.currentScreen()?.ready), 5000, "the Log");
  await a.currentScreen().ready;
  await until(() => has("entry-table"), 5000, "the entries");
  el("log-view-tab-sessions").click();
  const rows = everyPage("entry-rows", () => all("entry-row")).filter((row) => row.dataset.id === id);
  info.rows_of_the_session = rows.length;
  const note = rows[0]?.querySelector('[data-role="entry-note"]');
  info.note_button = Boolean(note);
  if (note) {
    // The row may be on a later page: go to it, then press its button.
    while (!note.isConnected && !el("entry-rows-next").disabled) el("entry-rows-next").click();
    note.click();
    await until(() => a.dialog() === "message", 5000, "the note's dialog");
    info.note_words = text("message-words");
    info.note_words_are_the_backends_sentence = info.note_words === said;
    // Shown whole: nothing of it is cut, at the smallest window and at the larger one.
    info.note_fits = {};
    for (const [w, h] of [
      [1024, 668],
      [1440, 868],
    ]) {
      await viewportSize(w, h);
      const box = el("message-words");
      info.note_fits[w] = { wrong: fits().wrong, cut: box.scrollWidth > box.clientWidth + 1 || box.scrollHeight > box.clientHeight + 1, lines: Math.round(box.getBoundingClientRect().height / parseFloat(getComputedStyle(box).lineHeight)) };
      await snap(`${picture}_${w}`, null, { viewport: true });
    }
    all("dialog-close").at(-1)?.click();
    await until(() => a.dialog() === null, 5000, "the dialog to close");
    await size(1280, 800);
  }
  return rows;
}

// The folder of a session's second part cannot be made: that part has no recording. The Log
// marks the session and shows what its file says, as the Summary does.
register(
  "log_notes",
  async () => {
    const a = app();
    await prepareSession({ source: "demo_parts20", kind: "focus", measure: "app", save: true, music: false });
    const info = {};
    click("start-session");
    await until(() => a.state.session?.live && a.screen() === "session", 15000, "the session to start");
    const id = a.state.session.id;
    await invoke("selftest_block_next_part", { id });
    await sessionEnded(90000);
    await until(() => a.screen() === "summary" && a.currentScreen()?.view?.(), 20000, "the Summary");
    const list = await invoke("list_sessions");
    const entry = list.sessions.find((s) => s.id === id);
    info.entry = entry ? { parts: entry.parts, unrecorded_parts: entry.unrecorded_parts, note: entry.note, save_error: entry.save_error } : null;
    info.backend_says_one_part_has_no_recording = entry?.parts === 2 && entry?.unrecorded_parts === 1;
    const said = [entry?.note, entry?.save_error].filter(Boolean).join(" ");
    info.backend_has_a_sentence = said.length > 0;
    const rows = await noteInLog(a, id, said, info, "log_note");
    info.every_row_marks_the_part = rows.length > 0 && rows.every((row) => row.querySelector('[data-role="entry-part-missing"]')?.textContent === WORDS.log.part_missing);
    info.mark_title = rows[0]?.querySelector('[data-role="entry-part-missing"]')?.title ?? null;
    a.go("start");
    return info;
  },
  150000,
);

// A session that reaches the longest it may last is ended by the app, which writes why in the
// session's file (`note`). The Log shows that sentence whole.
register(
  "session_note",
  async () => {
    const a = app();
    await prepareSession({ source: "demo4", kind: "focus", measure: "app", save: true, music: false });
    const info = {};
    await invoke("selftest_session_limit", { seconds: 20 });
    click("start-session");
    await until(() => a.state.session?.live && a.screen() === "session", 15000, "the session to start");
    const id = a.state.session.id;
    await sessionEnded(90000);
    const list = await invoke("list_sessions");
    const entry = list.sessions.find((s) => s.id === id);
    info.entry = entry ? { note: entry.note, save_error: entry.save_error, actual_s: entry.actual_s, ended_by: entry.ended_by } : null;
    const said = [entry?.note, entry?.save_error].filter(Boolean).join(" ");
    info.note_is_the_engines = typeof entry?.note === "string" && entry.note.startsWith("The session was ended:");
    await noteInLog(a, id, said, info, "log_real_note");
    a.go("start");
    return info;
  },
  150000,
);
