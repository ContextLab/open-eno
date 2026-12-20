// The Log in the time zone the run was started in: two sessions are saved (one begun on
// Monday 14 December 2026 at 11:05 UTC, one on Sunday 20 December at 23:58 UTC), and each
// week the Log shows is compared with the days and weeks worked out here from the zone's own
// calendar (`Intl.DateTimeFormat` with the zone named), not with the Log's arithmetic.
import { all, app, click, el, has, sessionEnded, text, until, untilSecond, everyPage } from "./drive.js";
import { invoke, register, sleep } from "./run.js";
import { prepareSession } from "./steps.js";

const STATES = ["focused", "calm", "neither", "no_reading", "baseline"];

/** The calendar day of `unix` in `zone`: `{ day: "2026-12-21", weekday: 0 }` (0 is Monday). */
function calendar(unix, zone) {
  const parts = Object.fromEntries(
    new Intl.DateTimeFormat("en-US", { timeZone: zone, year: "numeric", month: "2-digit", day: "2-digit", weekday: "short", hour: "2-digit", minute: "2-digit", hourCycle: "h23" })
      .formatToParts(new Date(unix * 1000))
      .map((p) => [p.type, p.value]),
  );
  const weekday = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].indexOf(parts.weekday);
  // The Monday of that week, by counting days back on the calendar (noon avoids the hour a
  // clock change adds or takes).
  const noon = Date.UTC(Number(parts.year), Number(parts.month) - 1, Number(parts.day), 12) - weekday * 86400000;
  const monday = new Date(noon).toISOString().slice(0, 10);
  return { day: `${parts.year}-${parts.month}-${parts.day}`, weekday, monday, clock: `${parts.hour}:${parts.minute}` };
}

register(
  "zones",
  async () => {
    const a = app();
    await a.ready;
    const zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
    const info = { zone, offset_minutes_in_december: -new Date(Date.UTC(2026, 11, 20, 23, 58)).getTimezoneOffset(), weeks: [] };
    // A task is begun 150 s into each session: in the late one that is past midnight UTC.
    for (const [source, kind, task] of [["demo20", "focus", "Email"], ["demo_late20", "meditation", "After midnight"]]) {
      await prepareSession({ source, kind, save: true });
      click("start-session");
      await until(() => a.state.session?.live && a.screen() === "session", 15000, "the session to start");
      await untilSecond(150, 60000);
      await a.switchTask(task);
      await sessionEnded(120000);
    }
    const list = await invoke("list_sessions");
    info.sessions = list.sessions.map((s) => s.id).sort();
    const every = [];
    for (const entry of list.sessions) for (const stretch of entry.stretches) every.push({ entry, stretch, began: entry.started_unix + stretch.start_s, at: calendar(entry.started_unix + stretch.start_s, zone) });
    info.stretches = every.length;
    info.task_begun = every.filter((x) => x.stretch.label === "After midnight").map((x) => ({ began_utc: new Date(x.began * 1000).toISOString().slice(0, 16), ...x.at }));
    info.first_stretches = list.sessions
      .map((entry) => ({ id: entry.id, ...calendar(entry.started_unix + entry.stretches[0].start_s, zone) }))
      .sort((x, y) => x.id.localeCompare(y.id));
    info.mondays_with_stretches = [...new Set(every.map((x) => x.at.monday))].sort();

    a.go("log");
    await until(() => a.screen() === "log" && Boolean(a.currentScreen()?.ready), 5000, "the Log");
    await a.currentScreen().ready;
    await until(() => has("entry-table"), 5000, "the entries");
    const newest = every.reduce((x, y) => (y.entry.started_unix > x.entry.started_unix ? y : x));
    info.newest_session_monday = calendar(newest.entry.started_unix, zone).monday;
    info.week_first_shown = el("log-week").dataset.week;

    // Every week from the one before the first stretch to the one after the last.
    const wantedWeeks = [-7, 0, 7, 14].map((days) => new Date(Date.UTC(2026, 11, 14 + days, 12)).toISOString().slice(0, 10));
    while (el("log-week").dataset.week > wantedWeeks[0]) {
      click("log-earlier");
      await sleep(60);
    }
    for (const monday of wantedWeeks) {
      const mine = every.filter((x) => x.at.monday === monday);
      const week = { monday, shown: el("log-week").dataset.week, wanted_rows: mine.length, wrong: [] };
      if (mine.length === 0) {
        week.says_empty = has("log-empty-week") && !has("entry-table");
        if (!week.says_empty) week.wrong.push("a week without stretches does not say so");
      } else {
        const shownRows = everyPage("entry-rows", () => all("entry-row")).map((row) => ({ id: row.dataset.id, day: Number(row.dataset.day), words: row.querySelector('[data-role="log-entry"]').textContent }));
        week.rows = shownRows;
        if (shownRows.length !== mine.length) week.wrong.push(`${shownRows.length} rows for ${mine.length} stretches`);
        const sorted = [...mine].sort((x, y) => y.began - x.began);
        sorted.forEach((x, i) => {
          const row = shownRows[i];
          if (!row || row.id !== x.entry.id || row.day !== x.at.weekday || !row.words.endsWith(x.at.clock)) week.wrong.push([i, row ?? null, x.entry.id, x.at]);
        });
        for (let day = 0; day < 7; day += 1) {
          const cells = [...el(`day-row-${day}`).querySelectorAll("td[data-state]")];
          for (const cell of cells) {
            const wanted = mine.filter((x) => x.at.weekday === day).reduce((sum, x) => sum + x.stretch.state.app[cell.dataset.state], 0);
            if (Number(cell.dataset.seconds) !== wanted) week.wrong.push([day, cell.dataset.state, wanted, cell.dataset.seconds]);
          }
        }
        const bars = a.currentScreen().bars().describe().totals;
        week.bars = bars;
        bars.forEach((total, day) => {
          const wanted = mine.filter((x) => x.at.weekday === day).reduce((sum, x) => sum + STATES.reduce((s, state) => s + x.stretch.state.app[state], 0), 0);
          if (total !== wanted) week.wrong.push(["bar", day, wanted, total]);
        });
      }
      if (week.shown !== monday) week.wrong.push(`the week shown is ${week.shown}`);
      week.words = text("log-week");
      info.weeks.push(week);
      click("log-later");
      await sleep(60);
    }
    info.weeks_wrong = info.weeks.filter((w) => w.wrong.length > 0).map((w) => w.monday);
    return info;
  },
  300000,
);
