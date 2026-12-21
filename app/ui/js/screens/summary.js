// The Summary of one session: of a saved one from its folder (`read_session`), of one that
// was not saved from what the engine answered when it ended. The totals, the scores and the
// table by task are the backend's. From the saved lines the page counts one thing itself:
// the seconds of the last baseline that had a value (`fromDetail`), and it averages the
// lines for the brain view.
import { button, el, group } from "../dom.js";
import { clock, count, day, share, span, time } from "../format.js";
import { meanLine } from "../model/session-mean.js";
import { createBrainPanel } from "../ui/brain-panel.js";
import { createIndexTrace, taskColours } from "../ui/index-trace.js";
import { createPager } from "../ui/pager.js";
import { whatIsThis } from "../ui/settings-dialog.js";
import { createTabs } from "../ui/tabs.js";
import { WORDS, say } from "../wording.js";
import { APP_LEVELS, traceLegend } from "./session.js";

const W = WORDS.summary;

/** How many tasks the table shows at a time. */
export const TASKS_SHOWN = 9;
const LABELS = ["focused", "calm", "neither", "no_reading"];

/** The start of a session from its id (`2026-12-14T10-05-00Z-focus`), in seconds since 1970. */
export function startFromId(id) {
  const m = /^(\d{4})-(\d{2})-(\d{2})T(\d{2})-(\d{2})-(\d{2})Z/.exec(String(id));
  return m ? Date.UTC(+m[1], +m[2] - 1, +m[3], +m[4], +m[5], +m[6]) / 1000 : null;
}

/** A saved session, as the screen shows one. */
function fromDetail(detail) {
  const { entry, session } = detail;
  const last = session.parts[session.parts.length - 1];
  const from = last ? Math.round(last.first_session_sample / 250) : 0;
  return {
    id: entry.id,
    kind: entry.kind,
    started_unix: entry.started_unix,
    actual_s: entry.actual_s,
    finished: entry.finished,
    ended_by: entry.ended_by,
    seconds: entry.seconds,
    scores: entry.scores,
    longest_s: detail.longest_s,
    baseline_end_s: session.baseline_end_s ?? null,
    baseline: {
      needed: session.analysis?.numbers?.min_baseline_values ?? 45,
      // As the engine counts them: the seconds of the baseline that had a value.
      readings_s: detail.metrics.filter((l) => l.second > from && l.in_baseline === true && l.focus !== null && l.focus !== undefined).length,
    },
    enter_sd: session.analysis?.numbers?.enter_sd ?? null,
    tasks: detail.tasks,
    stretches: entry.tasks.map((t) => ({ label: t.label ?? null, start_s: t.start_s, end_s: t.end_s })),
    lines: detail.metrics,
    parts: session.parts,
    samples: entry.samples,
    lost: entry.lost,
    markers: detail.markers,
    saved: true,
    save_error: entry.save_error,
    note: entry.note,
    cut: detail.cut,
  };
}

/** A session that has just ended and was not saved (or could not be read back). */
function fromLive(s) {
  const e = s.ended_summary;
  return {
    id: s.id,
    kind: s.kind,
    started_unix: startFromId(s.id),
    actual_s: e.actual_s,
    finished: true,
    ended_by: e.ended_by,
    seconds: e.seconds,
    scores: e.scores,
    longest_s: e.longest_s,
    baseline_end_s: e.baseline_end_s ?? null,
    baseline: e.baseline,
    enter_sd: s.numbers?.enter_sd ?? null,
    tasks: e.tasks,
    stretches: s.stretches.map((t, i) => ({ label: t.label ?? null, start_s: t.start_s, end_s: s.stretches[i + 1]?.start_s ?? e.actual_s })),
    lines: s.lines,
    parts: null,
    samples: null,
    lost: null,
    markers: null,
    saved: false,
    save_error: e.save_error,
    note: e.note,
    cut: null,
  };
}

function scoreBlock(view, which, large) {
  const n = view.scores[which];
  const none = !(view.scores.counted_s > 0) || n === null || n === undefined;
  const words = none
    ? WORDS.score.explain.none
    : [
        say(WORDS.score.explain[which], { n }),
        say(WORDS.score.explain.not_clean, { k: view.scores.not_clean_s, m: view.scores.counted_s }),
        WORDS.score.explain.method,
      ];
  const what = whatIsThis("", `explain-score-${which}`, none ? WORDS.score[`none_${which}`] : say(WORDS.score[which], { n }));
  // The score counts every second with a value; the labels call the unusable ones "No
  // reading". Both are as defined, and where they differ the explanation says so.
  if (!none && view.scores.not_clean_s > 0) {
    what.also.textContent = WORDS.score.explain.counted;
    what.also.hidden = false;
  }
  // One sentence to an element, with a space between them.
  what.words.replaceChildren(...[].concat(words).flatMap((sentence, i) => (i ? [" ", el("span", { text: sentence })] : [el("span", { text: sentence })])));
  return el("div", { class: `score${large ? " score-first" : ""}` }, [
    el("div", { class: "score-line" }, [
      el("p", { class: "score-text", role: `score-${which}`, text: none ? WORDS.score[`none_${which}`] : say(WORDS.score[which], { n }) }),
      what.link,
    ]),
    what.box,
  ]);
}

function totals(seconds, { role, small = false, baseline = false }) {
  const names = baseline && seconds.baseline > 0 ? ["baseline", ...LABELS] : LABELS;
  const whole = names.reduce((sum, name) => sum + seconds[name], 0);
  const items = names.map((name) => {
    const item = el("div", { class: `total total-${name}`, role: `${role}-${name}` }, [
      el("dt", { text: WORDS.states[name] }),
      el("dd", {}, [
        el("span", { class: small ? "figure" : "total-figure", text: span(seconds[name]) }),
        small ? null : el("span", { class: "total-share", text: share(seconds[name], whole) }),
      ]),
    ]);
    item.dataset.seconds = String(seconds[name]);
    return item;
  });
  const bar = small
    ? null
    : el(
        "div",
        { class: "totals-bar", "aria-hidden": "true" },
        names.map((name) => {
          if (!(seconds[name] > 0)) return null;
          const part = el("span", { class: `totals-part total-${name}` });
          part.style.flexGrow = String(seconds[name]);
          return part;
        }),
      );
  return el("div", { class: `totals${small ? " totals-small" : ""}`, role }, [bar, el("dl", { class: "totals-list" }, items)]);
}

function taskTable(view, measure) {
  const C = W.task_columns;
  const states = view.kind !== "record_only";
  const inState = view.kind === "meditation" ? "calm" : "focused";
  const which = view.kind === "meditation" ? "calm" : "focus";
  const head = el("tr", {}, [
    el("th", { scope: "col", text: C.label }),
    el("th", { scope: "col", class: "num", text: C.time }),
    states ? el("th", { scope: "col", class: "num", text: C.in_state[view.kind] }) : null,
    states ? el("th", { scope: "col", class: "num", text: C.score }) : null,
  ]);
  const fills = taskColours(view.stretches);
  const rows = view.tasks.map((task, i) => {
    // The mark of the task in the strip under the trace.
    const chip = el("span", { class: "task-chip", "aria-hidden": "true" });
    if (fills.has(task.label ?? null)) chip.style.background = fills.get(task.label);
    const row = el("tr", { role: `task-row-${i}` }, [
      el("td", { class: "label-cell cut", "data-typed": "", title: task.label ?? WORDS.session.task_none }, [chip, el("span", { role: "task-cell-label", text: task.label ?? WORDS.session.task_none })]),
      el("td", { class: "num", role: "task-cell-time", text: span(task.seconds) }),
      states ? el("td", { class: "num", role: "task-cell-state", text: span(task.state[measure][inState]) }) : null,
      states
        ? el("td", { class: "num", role: "task-cell-score", text: task.scores.counted_s > 0 ? String(task.scores[which]) : WORDS.format.none })
        : null,
    ]);
    row.dataset.seconds = String(task.seconds);
    if (states) row.dataset.state = String(task.state[measure][inState]);
    if (states) row.dataset.score = task.scores.counted_s > 0 ? String(task.scores[which]) : "";
    return row;
  });
  const body = el("tbody", {});
  const pager = createPager({ role: "task-rows", perPage: TASKS_SHOWN, render: (shown) => body.replaceChildren(...shown) });
  pager.set(rows);
  return el("div", { class: "paged" }, [el("table", { class: "table table-fixed", role: "task-table" }, [el("thead", {}, [head]), body]), pager.element]);
}

function recording(app, view) {
  const fact = (name, value, role) => [el("dt", { text: name }), el("dd", { role, text: value })];
  const missing = view.parts.map((part, i) => (part.recorded === false ? say(W.part_not_recorded, { part: part.dir ?? `part-${i + 1}` }) : null)).filter(Boolean);
  const status = el("span", { class: "field-note", role: "reveal-status" });
  const missingBox = el("div", { class: "rec-missing" });
  const missingPager = createPager({
    role: "rec-missing",
    perPage: 4,
    render: (shown) => missingBox.replaceChildren(...shown.map((sentence) => el("p", { class: "field-note", role: "rec-part-missing", text: sentence }))),
  });
  missingPager.set(missing);
  return el("div", { class: "summary-recording" }, [
    el("dl", { class: "facts" }, [
      ...fact(W.folder, view.id, "rec-folder"),
      ...fact(W.channels, W.channels_value, "rec-channels"),
      ...fact(W.samples, count(view.samples), "rec-samples"),
      ...fact(W.lost, count(view.lost), "rec-lost"),
      ...fact(W.markers, count(view.markers.length), "rec-markers"),
      ...fact(W.parts_label, count(view.parts.length), "rec-parts"),
    ]),
    missingBox,
    missingPager.element,
    view.cut ? el("p", { class: "field-note", role: "summary-cut", text: view.cut }) : null,
    el("div", { class: "actions" }, [
      button(W.reveal, {
        role: "reveal-session",
        onclick: () =>
          app.call("reveal", { id: view.id }).then(
            () => (status.textContent = ""),
            () => {},
          ),
      }),
      status,
    ]),
  ]);
}

function build(app, frame, view, params) {
  const measure = app.state.settings?.measure === "own" ? "own" : "app";
  const other = measure === "own" ? "app" : "own";
  const states = view.kind !== "record_only";
  const which = view.kind === "meditation" ? "calm" : "focus";
  const second = which === "calm" ? "focus" : "calm";
  const length = view.actual_s;

  const when =
    view.started_unix === null
      ? say(W.kind_line_no_day, { kind: WORDS.kinds[view.kind], span: span(length) })
      : say(W.kind_line, { kind: WORDS.kinds[view.kind], day: day(view.started_unix), time: time(view.started_unix), span: span(length) });
  const partsCount = view.parts ? view.parts.length : (view.parts_count ?? 1);
  const recorded = !view.finished ? W.unfinished : partsCount > 1 ? say(W.parts, { n: partsCount }) : view.saved ? W.whole : "";
  const facts = el("div", { class: "summary-facts" }, [
    el("p", { class: "summary-when", role: "summary-when", text: when }),
    el(
      "p",
      { class: "field-note", role: "summary-recorded" },
      [recorded, view.ended_by ? W.ended_by[view.ended_by] : ""].filter(Boolean).flatMap((sentence, i) => (i ? [" ", el("span", { text: sentence })] : [el("span", { text: sentence })])),
    ),
    view.saved ? null : el("p", { class: "summary-note", role: "summary-not-saved", text: W.not_saved }),
    view.note ? el("p", { class: "summary-note", role: "summary-note", text: view.note }) : null,
    view.save_error ? el("p", { class: "summary-note", role: "summary-save-error", text: view.save_error }) : null,
  ]);

  const scores = (large) =>
    el("div", { class: `scores${large ? "" : " scores-small"}`, role: "scores" }, [
      scoreBlock(view, which, large),
      scoreBlock(view, second, false),
      (() => {
        const line = el("p", { class: "field-note", role: "score-not-clean", text: say(WORDS.score.not_clean, { k: view.scores.not_clean_s, m: view.scores.counted_s }) });
        line.dataset.count = String(view.scores.not_clean_s);
        return line;
      })(),
    ]);

  const usableSeconds = view.seconds.app.focused + view.seconds.app.calm + view.seconds.app.neither + view.seconds.app.baseline;
  const usable = el("p", { class: "summary-usable", role: "summary-usable", text: say(W.usable_line, { n: length > 0 ? Math.round((100 * usableSeconds) / Math.round(length)) : 0 }) });

  // The top of the screen: what the shown measure says first.
  const first = !states ? usable : measure === "app" ? scores(true) : totals(view.seconds.own, { role: "totals", baseline: true });
  const desk = el("section", { class: `desk summary-desk${states && measure === "own" ? " summary-desk-stacked" : ""}` }, [el("div", { class: "summary-first" }, [first]), facts]);

  const baselineWords =
    view.baseline_end_s !== null
      ? say(WORDS.own.baseline_closed, { clock: clock(view.baseline_end_s) })
      : say(WORDS.own.baseline_never, { k: view.baseline.readings_s, needed: view.baseline.needed });
  const longest = view.longest_s[measure][which === "calm" ? "calm" : "focused"];
  const underTotals = el("dl", { class: "facts summary-under" }, [
    el("dt", { text: W.longest[view.kind] ?? "" }),
    el("dd", { role: "summary-longest", text: span(longest) }),
    el("dt", { text: W.baseline }),
    el("dd", { role: "baseline-words", text: baselineWords }),
  ]);
  const otherRow = el("div", { class: "summary-other", role: "other-measure" }, [
    el("h3", { class: "summary-small-heading", text: W.other_measure }),
    other === "own" ? totals(view.seconds.own, { role: "other", small: true, baseline: true }) : el("div", {}, [scores(false), totals(view.seconds.app, { role: "other", small: true })]),
  ]);
  const totalsGroup = states
    ? group(W.totals, [measure === "app" ? totals(view.seconds.app, { role: "totals" }) : null, underTotals, otherRow].filter(Boolean), { role: "summary-totals" })
    : null;

  // The whole session's trace, with the tasks under it.
  let trace = null;
  let traceGroup = null;
  if (states) {
    const canvas = el("canvas", { class: "trace-canvas summary-trace", role: "summary-trace", aria_role: "img", "aria-label": W.trace });
    const level = measure === "own" ? view.enter_sd : APP_LEVELS[view.kind];
    traceGroup = el("section", { class: "summary-trace-group", role: "summary-trace-group" }, [
      canvas,
      el("p", { class: "field-note trace-legend", role: "trace-legend", text: traceLegend(view.kind, measure, level) }),
    ]);
    trace = createIndexTrace(canvas, { kind: view.kind, measure });
    trace.set(view.lines, view.stretches, {
      level: measure === "own" ? view.enter_sd : APP_LEVELS[view.kind],
      baseline_closed_at: view.baseline_end_s,
    });
  }

  const tasks = el("section", { class: "summary-tasks", role: "summary-tasks" }, [taskTable(view, measure)]);

  // The brain view of the session's mean.
  let brain = null;
  let brainGroup = null;
  const mean = states ? meanLine(view.lines) : null;
  if (states) {
    const box = el("div", { class: "summary-brain" });
    const explore = button(W.explore, { role: "explore-network", onclick: () => app.go("network", view.saved ? { id: view.id, from: params } : { live: true, from: params }) });
    brainGroup = el("section", { class: "summary-brain-group", role: "summary-brain-group" }, [
      el("div", { class: "summary-brain-head" }, [el("p", { class: "group-note", text: mean ? W.brain_note : W.brain_none }), explore]),
      box,
    ]);
    if (mean) {
      brain = createBrainPanel(box, { app });
      brain.setLines([mean], mean.second);
    } else {
      explore.disabled = true;
    }
  }

  const rec = view.saved ? el("section", { class: "summary-rec", role: "summary-recording" }, [recording(app, view)]) : null;

  // One part of the Summary shows at a time; the first holds what the session came to.
  const overview = el("div", { class: "summary-overview" }, [desk, totalsGroup].filter(Boolean));
  const tabs = createTabs({
    role: "summary-view",
    label: W.heading,
    tabs: [
      { id: "overview", text: W.tabs.overview, content: overview },
      traceGroup ? { id: "trace", text: W.tabs.trace, content: traceGroup } : null,
      { id: "tasks", text: W.tabs.tasks, content: tasks },
      brainGroup ? { id: "brain", text: W.tabs.brain, content: brainGroup } : null,
      rec ? { id: "recording", text: W.tabs.recording, content: rec } : null,
    ].filter(Boolean),
  });
  frame.standardNav(app, { roles: { start: "summary-done" } });
  frame.body.classList.add("screen-summary");
  frame.body.replaceChildren(tabs.element);
  return { trace, brain, mean, view };
}

/** The Summary. `params`: `{ id }` for a saved session, `{ live: true }` for the one that just ended. */
export function createSummary(app, frame, params = {}) {
  frame.heading(W.heading);
  frame.body.classList.add("screen-summary");
  const loading = el("p", { class: "field-note", role: "summary-loading", text: W.loading });
  frame.body.replaceChildren(loading);
  frame.standardNav(app, { roles: { start: "summary-done" } });
  let built = null;
  let disposed = false;
  const live = app.state.session && !app.state.session.live && app.state.session.ended_summary ? app.state.session : null;
  const id = params.id ?? (params.live && live?.ended_summary?.saved ? live.id : null);

  const show = (view) => {
    if (disposed) return;
    built = build(app, frame, view, params);
  };
  const ready = (async () => {
    if (id !== null) {
      try {
        show(fromDetail(await app.call("read_session", { id })));
        return;
      } catch (error) {
        // `call` has said what went wrong; a session that just ended is still shown.
        if (!(params.live && live)) {
          loading.textContent = "";
          return;
        }
      }
    }
    if (live) show({ ...fromLive(live), parts_count: live.ended_summary.parts, saved_but_unread: live.ended_summary.saved });
    else {
      loading.textContent = W.nothing;
    }
  })();

  return {
    ready,
    view: () => built?.view ?? null,
    trace: () => built?.trace ?? null,
    brain: () => built?.brain ?? null,
    mean: () => built?.mean ?? null,
    dispose() {
      disposed = true;
      built?.trace?.dispose();
      built?.brain?.dispose();
    },
  };
}
