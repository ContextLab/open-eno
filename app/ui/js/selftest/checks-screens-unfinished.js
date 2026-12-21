// The second run on that sessions folder: the session that was cut short is offered on
// Start and in the Log, marked unfinished, and its Summary opens.
import { WORDS } from "../wording.js";
import { all, app, click, has, text, until, everyPage } from "./drive.js";
import { invoke, register, sleep } from "./run.js";
import { snap } from "./drive.js";

register(
  "unfinished",
  async () => {
    const a = app();
    await a.ready;
    const info = {};
    const list = await invoke("list_sessions");
    info.sessions_listed = list.sessions.length;
    info.skipped = list.skipped;
    info.entry = list.sessions[0] ? { id: list.sessions[0].id, finished: list.sessions[0].finished, actual_s: list.sessions[0].actual_s, ended_by: list.sessions[0].ended_by } : null;
    a.go("start");
    await until(() => has("recent-session"), 10000, "the session on Start");
    info.marked_unfinished_on_start = all("recent-session").length === 1 && all("recent-unfinished").length === 1 && text("recent-unfinished") === WORDS.start.unfinished;
    await snap("unfinished_start");
    a.go("log");
    await until(() => has("entry-row"), 10000, "the session in the Log");
    info.marked_unfinished_in_log = everyPage("entry-rows", () => all("entry-unfinished")).length === everyPage("entry-rows", () => all("entry-row")).length && text("entry-unfinished") === WORDS.log.unfinished;
    await snap("unfinished_log");
    click("log-entry");
    await until(() => a.screen() === "summary" && a.currentScreen()?.view?.(), 15000, "the Summary");
    await sleep(100);
    const view = a.currentScreen().view();
    info.summary_words = text("summary-recorded");
    info.summary_opened_and_says_unfinished = view.id === list.sessions[0].id && info.summary_words.startsWith(WORDS.summary.unfinished);
    info.seconds_shown = Math.round(view.actual_s);
    info.lines = view.lines.length;
    await snap("unfinished_summary");
    return info;
  },
  60000,
);
