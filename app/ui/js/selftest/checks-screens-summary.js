// The Summary on the sessions the Session checks saved: every number shown is compared with
// what the backend answers for that session, asked here apart from the screen.
import { clock, count, span } from "../format.js";
import { tally, trace as traceOf } from "../model/tally.js";
import { createIndexTrace } from "../ui/index-trace.js";
import { say, WORDS } from "../wording.js";
import { contrastAudit, textMatching } from "./audit.js";
import { all, app, click, el, has, size, snap, text, until, everyPage } from "./drive.js";
import { invoke, register, sleep } from "./run.js";

const W = WORDS.summary;
const MARKUP_LABEL = 'Read, "notes" <b>';
const LABELS = ["focused", "calm", "neither", "no_reading"];
// A place on the disk, as any of the systems writes one.
const PATH = /(^|[\s"'(])(\/[\w.-]+){2,}|[A-Za-z]:\\|~\//;
const number = (words) => Number(String(words).replace(/[^\d.-]/g, ""));

async function open(params) {
  const a = app();
  a.go("summary", params);
  await until(() => a.screen() === "summary" && a.currentScreen()?.view?.() !== null && has("task-table"), 15000, "the Summary");
  return a.currentScreen();
}

/** What the screen shows of one saved session, beside what the backend says of it. */
async function saved(entry, measure) {
  const detail = await invoke("read_session", { id: entry.id });
  await open({ id: entry.id });
  const states = entry.kind !== "record_only";
  const inState = entry.kind === "meditation" ? "calm" : "focused";
  const which = entry.kind === "meditation" ? "calm" : "focus";
  const info = { id: entry.id, kind: entry.kind, backend_seconds: entry.seconds, backend_scores: entry.scores };
  info.state_totals_present = has("totals");
  const shownTotals = states ? Object.fromEntries(LABELS.map((name) => [name, { seconds: Number(el(`totals-${name}`).dataset.seconds), words: el(`totals-${name}`).querySelector("dd span").textContent }])) : null;
  info.shown_totals = shownTotals;
  info.length_words_shown = text("summary-when").includes(span(entry.actual_s));
  info.totals_equal_backend_seconds =
    info.length_words_shown &&
    (states
      ? LABELS.every((name) => shownTotals[name].seconds === entry.seconds[measure][name] && shownTotals[name].words === span(entry.seconds[measure][name]))
      : !info.state_totals_present);
  if (states) {
    info.totals_sum = LABELS.reduce((sum, name) => sum + shownTotals[name].seconds, 0);
    info.totals_sum_to_length = info.totals_sum === Math.round(entry.actual_s);
    info.other_measure_equals_backend = ["baseline", ...LABELS].every((name) => !has(`other-${name}`) || Number(el(`other-${name}`).dataset.seconds) === entry.seconds.own[name]);
  }
  // The table by task.
  const rows = everyPage("task-rows", () => all("task-table")[0].querySelectorAll("tbody tr"));
  info.task_rows = rows.length;
  info.task_labels = [...rows].map((row) => row.querySelector('[data-role="task-cell-label"]').textContent);
  info.task_table_equals_backend_tasks =
    rows.length === detail.tasks.length &&
    detail.tasks.every((task, i) => {
      const row = rows[i];
      const cell = (name) => row.querySelector(`[data-role="task-cell-${name}"]`)?.textContent ?? null;
      const score = task.scores.counted_s > 0 ? String(task.scores[which]) : WORDS.format.none;
      return (
        cell("label") === (task.label ?? WORDS.session.task_none) &&
        cell("time") === span(task.seconds) &&
        (states ? cell("state") === span(task.state[measure][inState]) && cell("score") === score : cell("state") === null && cell("score") === null)
      );
    });
  info.table_holds_no_markup = all("task-table")[0].querySelector("b") === null;
  // The recording.
  info.samples_shown = number(text("rec-samples"));
  info.lost_samples_shown = number(text("rec-lost"));
  info.markers_shown = number(text("rec-markers"));
  info.samples_and_lost_equal_entry =
    text("rec-samples") === count(entry.samples) && text("rec-lost") === count(entry.lost) && info.markers_shown === detail.markers.length && text("rec-folder") === entry.id;
  info.paths_in_text = textMatching(PATH);
  info.shows_a_path = info.paths_in_text.length > 0;
  info.first_minute = textMatching(/first minute/i);
  info.contrast = contrastAudit();
  return { info, detail };
}

async function pictures(name, widths = [1440, 1024]) {
  const taken = [];
  for (const width of widths) {
    await size(width, width === 1440 ? 900 : 700);
    window.scrollTo(0, 0);
    await sleep(700);
    const whole = document.documentElement.scrollHeight;
    let part = 0;
    for (let top = 0; part < 4; top += innerHeight - 80) {
      window.scrollTo(0, top);
      await sleep(250);
      part += 1;
      const picture = `${name}_${width}_${part}`;
      await snap(picture);
      taken.push(picture);
      if (top + innerHeight >= whole) break;
    }
  }
  await size(1280, 800);
  window.scrollTo(0, 0);
  return taken;
}

register(
  "summary",
  async () => {
    const a = app();
    await a.ready;
    const out = { pictures: [] };
    // The session that has just ended: the Focus session on the desk recording, not saved,
    // whose baseline never closed.
    const live = a.state.session;
    if (!live || live.live || !live.ended_summary) throw new Error("no session has just ended in this run");
    await a.saveSettings({ measure: "app" });
    const listed = (await invoke("list_sessions")).sessions;
    {
      const e = live.ended_summary;
      await open({ live: true });
      const words = has("baseline-words") ? text("baseline-words") : "";
      out.desk_as_focus = {
        id: live.id,
        kind: live.kind,
        baseline: e.baseline,
        baseline_end_s: e.baseline_end_s,
        baseline_words: words,
        baseline_never_words_shown:
          e.baseline_end_s === null && words === say(WORDS.own.baseline_never, { k: e.baseline.readings_s, needed: e.baseline.needed }),
        totals_equal_summary: LABELS.every((name) => Number(el(`totals-${name}`).dataset.seconds) === e.seconds.app[name]),
        task_rows: everyPage("task-rows", () => all("task-table")[0].querySelectorAll("tbody tr")).length,
        score_text: text("score-focus"),
        contrast: contrastAudit(),
      };
      out.not_saved = {
        saved: e.saved,
        words: has("summary-not-saved") ? text("summary-not-saved") : "",
        says_not_saved: e.saved === false && has("summary-not-saved") && text("summary-not-saved") === W.not_saved && !has("reveal-session"),
        in_list_sessions: listed.some((entry) => entry.id === live.id),
        shows_a_path: textMatching(PATH).length > 0,
      };
      out.first_minute_in_text = textMatching(/first minute/i);
      out.pictures.push(...(await pictures("summary_not_saved")));
    }

    const pick = {
      focus: listed.find((entry) => entry.kind === "focus" && entry.tasks.some((task) => task.label === MARKUP_LABEL)),
      meditation: listed.find((entry) => entry.kind === "meditation"),
      desk: listed.find((entry) => entry.kind === "record_only"),
    };
    for (const [name, entry] of Object.entries(pick)) if (!entry) throw new Error(`no saved ${name} session in this run`);

    // Focus.
    {
      const { info, detail } = await saved(pick.focus, "app");
      info.score_text = text("score-focus");
      info.second_score_text = text("score-calm");
      const words = el("explain-score-focus-words");
      const hiddenBefore = words.hidden;
      click("explain-score-focus");
      const wanted = [
        say(WORDS.score.explain.focus, { n: pick.focus.scores.focus }),
        say(WORDS.score.explain.not_clean, { k: pick.focus.scores.not_clean_s, m: pick.focus.scores.counted_s }),
        WORDS.score.explain.method,
      ].join(" ");
      info.explanation = words.textContent;
      info.what_is_this_opens_the_explanation =
        hiddenBefore && !words.hidden && words.textContent === wanted && el("explain-score-focus").getAttribute("aria-expanded") === "true";
      out.pictures.push((await snap("summary_what_is_this_1280"), "summary_what_is_this_1280"));
      click("explain-score-focus");
      info.what_is_this_closes_again = words.hidden;
      info.not_clean_count_shown = Number(el("score-not-clean").dataset.count);
      info.not_clean_words = text("score-not-clean");
      info.not_clean_words_equal_backend = info.not_clean_words === say(WORDS.score.not_clean, { k: pick.focus.scores.not_clean_s, m: pick.focus.scores.counted_s });
      info.baseline_words = text("baseline-words");
      info.baseline_end_s = detail.session.baseline_end_s;
      info.baseline_words_name_the_closing_second = info.baseline_words === say(WORDS.own.baseline_closed, { clock: clock(detail.session.baseline_end_s) });
      info.longest_shown = text("summary-longest");
      info.longest_equals_backend = info.longest_shown === span(detail.longest_s.app.focused);
      const drawn = a.currentScreen().trace().describe();
      info.trace = { seconds: drawn.seconds, with_value: drawn.with_value, empty: drawn.empty.length, strip: drawn.strip, level: drawn.level, columns: drawn.columns ?? null, points_drawn: drawn.points_drawn ?? null };
      info.trace_covers_the_session = drawn.seconds === detail.metrics.length && drawn.strip === detail.entry.tasks.length;
      const mean = a.currentScreen().mean();
      info.brain = { seconds: mean?.seconds ?? 0, windows: mean?.windows ?? 0, panel: has("brain-panel"), explore: has("explore-network") };
      out.focus = info;
      out.first_minute_in_text.push(...info.first_minute);
      out.pictures.push(...(await pictures("summary_focus")));

      // The same session with the baseline-relative measure shown first.
      await a.saveSettings({ measure: "own" });
      await open({ id: pick.focus.id });
      const own = pick.focus.seconds.own;
      out.focus_own_first = {
        totals_equal_backend_own: ["baseline", ...LABELS].every((name) => Number(el(`totals-${name}`).dataset.seconds) === own[name]),
        totals_come_before_scores: Boolean(el("totals").compareDocumentPosition(el("scores")) & Node.DOCUMENT_POSITION_FOLLOWING),
        scores_in_the_second_row: el("other-measure").contains(el("scores")),
        score_text: text("score-focus"),
        task_state_cells_equal_backend_own: detail.tasks.every(
          (task, i) => everyPage("task-rows", () => all("task-table")[0].querySelectorAll("tbody tr"))[i].querySelector('[data-role="task-cell-state"]').textContent === span(task.state.own.focused),
        ),
        contrast: contrastAudit(),
      };
      out.first_minute_in_text.push(...textMatching(/first minute/i));
      out.pictures.push(...(await pictures("summary_focus_own", [1440])));
      await a.saveSettings({ measure: "app" });

      // Eight hours of lines: the demo's real lines, repeated.
      const lines = [];
      for (let i = 0; lines.length < 28800; i += 1) {
        const line = detail.metrics[i % detail.metrics.length];
        lines.push({ ...line, second: lines.length + 1 });
      }
      const canvas = document.createElement("canvas");
      canvas.style.cssText = "position:fixed;left:0;top:0;width:900px;height:140px;visibility:hidden";
      document.body.append(canvas);
      const long = createIndexTrace(canvas, { kind: "focus", measure: "app" });
      const times = [];
      for (let i = 0; i < 5; i += 1) {
        const t0 = performance.now();
        long.set(lines, [{ label: null, start_s: 0, end_s: 28800 }], { level: 0.4 });
        times.push(performance.now() - t0);
      }
      const t1 = performance.now();
      const counted = tally(lines, "app");
      const tallyMs = performance.now() - t1;
      const d = long.describe();
      out.eight_hours = {
        lines: lines.length,
        trace_draw_ms: Math.max(...times),
        trace_draw_ms_each: times.map((t) => Math.round(t * 10) / 10),
        tally_ms: tallyMs,
        tally_focused: counted.focused,
        points: traceOf(lines, "focus", "app").length,
        columns: d.columns ?? null,
        points_drawn: d.points_drawn ?? null,
        at_most_two_points_a_column: d.columns > 0 && d.points_drawn <= 2 * d.columns,
      };
      long.dispose();
      canvas.remove();
    }

    // Meditation.
    {
      const { info } = await saved(pick.meditation, "app");
      info.score_text = text("score-calm");
      info.first_score_is_calm = Boolean(el("score-calm").compareDocumentPosition(el("score-focus")) & Node.DOCUMENT_POSITION_FOLLOWING);
      out.meditation = info;
      out.first_minute_in_text.push(...info.first_minute);
      out.pictures.push(...(await pictures("summary_meditation", [1440])));
    }

    // Record only.
    {
      const { info } = await saved(pick.desk, "app");
      info.scores_present = has("scores");
      info.trace_present = has("summary-trace");
      info.brain_present = has("brain-panel");
      out.desk = info;
      out.first_minute_in_text.push(...info.first_minute);
      out.pictures.push(...(await pictures("summary_record_only")));
    }

    // From the Summary: Done goes to Start.
    click("summary-done");
    await until(() => a.screen() === "start", 5000, "Start after Done");
    out.done_goes_to_start = true;
    return out;
  },
  240000,
);
