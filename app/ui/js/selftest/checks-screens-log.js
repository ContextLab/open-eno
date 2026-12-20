// The Log on the sessions this run saved: its sums by day and by label are compared with
// sums made here by plain loops over what `list_sessions` answers.
import { span } from "../format.js";
import { byDay, byLabel, rows, weekOf } from "../model/log.js";
import { say, WORDS } from "../wording.js";
import { contrastAudit } from "./audit.js";
import { all, app, click, el, has, size, snap, text, type, until, everyPage } from "./drive.js";
import { invoke, register, sleep } from "./run.js";

const W = WORDS.log;
const STATES = ["focused", "calm", "neither", "no_reading"];

async function openLog() {
  const a = app();
  a.go("log");
  await until(() => a.screen() === "log" && Boolean(a.currentScreen()?.ready), 5000, "the Log").catch((error) => {
    throw new Error(`${error.message}; the alert line says: ${a.frame.alertText()}`);
  });
  await a.currentScreen().ready;
  return a.currentScreen();
}

register(
  "log",
  async () => {
    const a = app();
    await a.ready;
    await a.saveSettings({ measure: "app" });
    await size(1440, 900);
    const info = { pictures: [] };
    const list = await invoke("list_sessions");
    let screen = await openLog();
    await until(() => has("entry-table"), 5000, "the entries");

    // The week shown: the one of the newest session, from Monday.
    info.week_shown = el("log-week").dataset.week;
    info.week_words = text("log-week");
    const monday = new Date(2026, 11, 14).getTime() / 1000;
    const nextMonday = new Date(2026, 11, 21).getTime() / 1000;
    const mine = [];
    let everyStretch = 0;
    for (const entry of list.sessions) {
      for (const stretch of entry.stretches) {
        everyStretch += 1;
        const began = entry.started_unix + stretch.start_s;
        if (began >= monday && began < nextMonday) mine.push({ entry, stretch, began, day: (new Date(began * 1000).getDay() + 6) % 7 });
      }
    }
    info.sessions = list.sessions.length;
    info.stretches_in_list_sessions = everyStretch;
    info.stretches_in_list_sessions_this_week = mine.length;
    info.entries_rows = everyPage("entry-rows", () => all("entry-row")).length;

    // By day.
    const dayWrong = [];
    for (let day = 0; day < 7; day += 1) {
      for (const state of STATES) {
        const wanted = mine.filter((x) => x.day === day).reduce((sum, x) => sum + x.stretch.state.app[state], 0);
        const cell = el(`day-row-${day}`).querySelector(`td[data-state="${state}"]`);
        const words = wanted > 0 ? span(wanted) : WORDS.format.none;
        if (Number(cell.dataset.seconds) !== wanted || cell.textContent !== words) dayWrong.push([day, state, wanted, cell.dataset.seconds, cell.textContent]);
      }
    }
    info.day_totals_wrong = dayWrong;
    info.days_with_time = [0, 1, 2, 3, 4, 5, 6].filter((day) => mine.some((x) => x.day === day));
    info.day_totals_equal_sum_of_stretches = dayWrong.length === 0 && info.days_with_time.length >= 2;
    const bars = screen.bars().describe();
    info.bars = bars.totals;
    info.bars_equal_day_totals = bars.totals.every((total, day) => total === mine.filter((x) => x.day === day).reduce((sum, x) => sum + ["baseline", ...STATES].reduce((s, state) => s + x.stretch.state.app[state], 0), 0));

    // By label.
    const labels = [...new Set(mine.map((x) => x.stretch.label ?? null))];
    const labelRows = everyPage("label-rows", () => all("label-table")[0].querySelectorAll("tbody tr"));
    const labelWrong = [];
    for (const label of labels) {
      const of = mine.filter((x) => (x.stretch.label ?? null) === label);
      const wanted = {
        seconds: of.reduce((sum, x) => sum + (x.stretch.end_s - x.stretch.start_s), 0),
        focused: of.reduce((sum, x) => sum + x.stretch.state.app.focused, 0),
        calm: of.reduce((sum, x) => sum + x.stretch.state.app.calm, 0),
      };
      const row = labelRows.find((r) => r.dataset.label === (label ?? "") && r.cells[0].textContent === (label ?? WORDS.session.task_none));
      if (!row || Math.abs(Number(row.dataset.seconds) - wanted.seconds) > 1e-6 || Number(row.dataset.focused) !== wanted.focused || Number(row.dataset.calm) !== wanted.calm || row.cells[1].textContent !== span(wanted.seconds) || row.cells[2].textContent !== span(wanted.focused)) {
        labelWrong.push([label, wanted, row?.dataset.seconds]);
      }
    }
    info.labels = labels;
    info.label_totals_wrong = labelWrong;
    info.label_totals_equal_sum_of_stretches = labelWrong.length === 0 && labelRows.length === labels.length && labels.length >= 3;

    // The session that began late on Sunday 20 December.
    const late = list.sessions.find((entry) => new Date(entry.started_unix * 1000).getUTCDate() === 20);
    info.late_session = late?.id ?? null;
    info.late_session_day_index = late ? Number(everyPage("entry-rows", () => all("entry-row")).find((row) => row.dataset.id === late.id)?.dataset.day) : null;

    info.contrast = contrastAudit();
    info.pictures.push((await snap("log_1440"), "log_1440"));
    el("log-view-tab-sessions").click();
    await sleep(250);
    info.pictures.push((await snap("log_1440_2"), "log_1440_2"));

    // A filter by label.
    // The task is chosen from a list, as a person does: its value, then its change event.
    const choose = (value) => {
      const select = el("label-filter");
      select.value = value;
      select.dispatchEvent(new Event("change", { bubbles: true }));
    };
    el("log-view-tab-sessions").click();
    choose("label:Email");
    await sleep(60);
    const filtered = everyPage("entry-rows", () => all("entry-row"));
    info.filtered_rows = filtered.length;
    info.filter_by_label_rows_all_have_label =
      filtered.length > 0 &&
      filtered.length === mine.filter((x) => x.stretch.label === "Email").length &&
      filtered.every((row) => row.dataset.label === "Email" && row.querySelector('[data-role="entry-label"]').textContent === "Email") &&
      el("label-filter").value === "label:Email";
    choose("");
    await sleep(60);
    info.all_rows_again = everyPage("entry-rows", () => all("entry-row")).length === mine.length;
    // Newest first, on the screen: the rows' sessions in the order shown are those of the
    // week sorted by their start, latest first.
    info.newest_first = (() => {
      const wanted = rows(list.sessions, weekOf(monday + 3600), undefined, "app");
      const sorted = [...wanted].sort((x, y) => y.started_unix - x.started_unix).map((r) => r.id);
      const onScreen = everyPage("entry-rows", () => all("entry-row")).map((row) => row.dataset.id);
      return onScreen.length === sorted.length && onScreen.length > 1 && onScreen.every((id, i) => id === sorted[i]);
    })();

    // The week after holds what began in it: the late session ran past midnight, and where
    // midnight falls depends on the time zone (the test runs in UTC, where one stretch began
    // on Monday 21 December).
    click("log-later");
    await sleep(60);
    const after = list.sessions.flatMap((entry) => entry.stretches.map((stretch) => entry.started_unix + stretch.start_s)).filter((began) => began >= nextMonday);
    info.week_after = el("log-week").dataset.week;
    info.stretches_begun_after_the_week = after.length;
    info.week_after_rows = has("entry-table") ? everyPage("entry-rows", () => all("entry-row")).map((row) => [row.dataset.id, Number(row.dataset.day)]) : [];
    info.week_after_holds_what_began_in_it =
      info.week_after === "2026-12-21" &&
      info.week_after_rows.length === after.length &&
      info.week_after_rows.every(([id, day]) => id === late?.id && day === 0) &&
      (after.length > 0 || has("log-empty-week"));
    // The week after that is empty and says so.
    click("log-later");
    await sleep(60);
    info.later_week = el("log-week").dataset.week;
    info.later_week_is_empty_and_says_so = info.later_week === "2026-12-28" && has("log-empty-week") && text("log-empty-week") === W.empty_week && !has("entry-table");
    info.pictures.push((await snap("log_empty_week_1440"), "log_empty_week_1440"));
    click("log-earlier");
    await sleep(60);
    click("log-earlier");
    await sleep(60);
    info.back_to_the_week = el("log-week").dataset.week === "2026-12-14" && has("entry-table");

    // The CSV: two presses, one file.
    click("export-csv");
    click("export-csv");
    await until(() => text("export-result") !== "", 10000, "the export's result");
    info.csv = {
      words: text("export-result"),
      rows: Number(el("export-result").dataset.rows),
      file_name_shown: el("export-result").dataset.file,
      words_equal_template: text("export-result") === say(W.exported, { file: "open-eno-work-log.csv", rows: everyStretch }),
      commands_sent: screen.exports(),
      two_presses_one_file: screen.exports() === 1,
      shows_a_path: /[\\/]/.test(text("export-result")),
    };
    info.pictures.push((await snap("log_export_1440"), "log_export_1440"));

    // The quick-switch labels.
    const before = a.state.ui.task_labels ?? [];
    el("log-view-tab-labels").click();
    await sleep(60);
    const long = "x".repeat(70);
    type("labels-text", `Email\n  Email  \n\nWriting, "draft" <i>\n${long}`);
    click("labels-save");
    await until(() => text("labels-status") !== "", 5000, "the labels to be saved");
    info.labels_saved = a.state.ui.task_labels;
    info.labels_saved_as_written = JSON.stringify(a.state.ui.task_labels) === JSON.stringify(["Email", 'Writing, "draft" <i>', "x".repeat(60)]);
    info.pictures.push((await snap("log_labels_1440"), "log_labels_1440"));
    await a.saveUi({ task_labels: before });
    el("log-view-tab-sessions").click();

    // An entry opens its session's Summary.
    const first = all("log-entry")[0];
    const id = first.dataset.id;
    info.entry_name = first.getAttribute("aria-label");
    first.click();
    await until(() => a.screen() === "summary" && a.currentScreen()?.view?.(), 15000, "the Summary of the entry");
    info.entry_opened_its_summary = a.currentScreen().view().id === id && info.entry_name === say(W.open_session, { id });
    screen = await openLog();
    await until(() => has("entry-table"), 5000, "the entries again");

    // A folder that holds a session file nothing can read.
    await invoke("selftest_broken_folder", { present: true });
    await screen.reload();
    info.skipped = all("skipped-folder").map((li) => li.textContent);
    const listed = (await invoke("list_sessions")).skipped;
    info.skipped_by_backend = listed;
    info.skipped_folder_named =
      listed.length === 1 && all("skipped-folder").length === 1 && all("skipped-folder")[0].children[0].textContent === "broken-session" && all("skipped-folder")[0].children[1].textContent === listed[0].reason;
    el("log-view-tab-skipped").click();
    await sleep(250);
    info.pictures.push((await snap("log_skipped_1440"), "log_skipped_1440"));
    await invoke("selftest_broken_folder", { present: false });
    await screen.reload();
    info.skipped_gone_after = all("skipped-folder").length === 0;

    await size(1024, 700);
    await sleep(300);
    info.pictures.push((await snap("log_1024"), "log_1024"));
    el("log-view-tab-sessions").click();
    await sleep(250);
    info.pictures.push((await snap("log_1024_2"), "log_1024_2"));
    await size(1440, 900);

    // Two hundred sessions: this run's real entries, repeated, each a day before the last.
    const many = [];
    for (let i = 0; many.length < 200; i += 1) {
      const entry = list.sessions[i % list.sessions.length];
      many.push({ ...entry, id: `${entry.id}-${i}`, started_unix: entry.started_unix - 86400 * Math.floor(i / list.sessions.length) });
    }
    const t0 = performance.now();
    screen.show({ sessions: many, skipped: [] });
    const renderMs = performance.now() - t0;
    const t1 = performance.now();
    const week = screen.week();
    byDay(many, week, "app");
    byLabel(many, week, "app");
    rows(many, week, undefined, "app");
    const modelMs = performance.now() - t1;
    let weeksMs = 0;
    for (let i = 0; i < 6; i += 1) {
      const t2 = performance.now();
      click("log-earlier");
      weeksMs = Math.max(weeksMs, performance.now() - t2);
    }
    info.two_hundred_sessions = { sessions: many.length, render_ms: renderMs, model_ms: modelMs, slowest_week_change_ms: weeksMs, rows_shown: everyPage("entry-rows", () => all("entry-row")).length, render_ms_under_200: renderMs < 200 && weeksMs < 200 };

    // No session at all.
    screen.show({ sessions: [], skipped: [] });
    info.empty_says_so = has("log-empty") && text("log-empty") === W.empty;
    info.pictures.push((await snap("log_empty_1440"), "log_empty_1440"));
    await screen.ready;
    await size(1280, 800);
    a.go("start");
    return info;
  },
  120000,
);
