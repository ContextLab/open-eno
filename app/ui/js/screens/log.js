// The work log: the saved sessions' task stretches by week, by day and by label, the
// stretches themselves (each opens its session's Summary), the folders the backend left
// out, the quick-switch labels, and the CSV export.
import { button, el, group } from "../dom.js";
import { day as dayWords, isoDay, span, time } from "../format.js";
import { byDay, byLabel, rows, stretchesIn, weekAfter, weekOf } from "../model/log.js";
import { BAR_ORDER, barLegend, createDayBars } from "../ui/day-bars.js";
import { WORDS, say } from "../wording.js";
import { standardNav } from "./start.js";

const W = WORDS.log;
/** The quick-switch list holds at most this many labels. */
export const MAX_LABELS = 12;
const DAY_NAMES = [1, 2, 3, 4, 5, 6, 0].map((i) => WORDS.format.days[i]);

/** The labels of a text with one label on each line: trimmed, none empty, none twice, each at most 60 characters. */
export function labelsFromText(text) {
  const out = [];
  for (const line of String(text).split(/\r?\n/)) {
    const label = [...line.replace(/[\u0000-\u001f\u007f]/g, " ").trim()].slice(0, 60).join("").trim();
    if (label && !out.includes(label)) out.push(label);
  }
  return out.slice(0, MAX_LABELS);
}

export function createLog(app, frame) {
  frame.heading(W.heading);
  frame.body.classList.add("screen-log");
  frame.nav.append(button(WORDS.nav.new_session, { role: "log-new", kind: "primary", onclick: () => app.go("start") }));
  standardNav(app, frame, { log: false });

  let list = { sessions: [], skipped: [] };
  let week = weekOf(Date.now() / 1000);
  let filter; // undefined: every label
  let exports = 0;
  let exporting = null;
  let bars = null;
  let disposed = false;
  const measure = () => (app.state.settings?.measure === "own" ? "own" : "app");

  const weekWords = el("h2", { class: "log-week", role: "log-week", "aria-live": "polite" });
  const earlier = button(W.earlier, { role: "log-earlier", onclick: () => move(-1) });
  const later = button(W.later, { role: "log-later", onclick: () => move(1) });
  const exportResult = el("p", { class: "field-note", role: "export-result", "aria-live": "polite" });
  const exportButton = button(W.export, {
    role: "export-csv",
    onclick: () => {
      // Pressed twice, the file is still written once.
      if (exporting) return;
      exports += 1;
      exporting = app
        .call("export_csv")
        .then(
          (written) => {
            if (written) {
              exportResult.textContent = say(W.exported, { file: written.file_name, rows: written.rows });
              exportResult.dataset.file = written.file_name;
              exportResult.dataset.rows = String(written.rows);
            }
          },
          () => {},
        )
        .finally(() => (exporting = null));
    },
  });

  // The quick-switch labels.
  const labelsText = el("textarea", { class: "log-labels-text", role: "labels-text", id: "log-labels", rows: "6", maxlength: "800", "aria-describedby": "log-labels-hint" });
  const labelsStatus = el("span", { class: "field-note", role: "labels-status", "aria-live": "polite" });
  const labelsBox = el("section", { class: "log-labels", role: "labels-box" }, [
    el("label", { class: "group-heading", for: "log-labels", text: W.labels_heading }),
    el("p", { class: "field-note", id: "log-labels-hint", text: W.labels_hint }),
    labelsText,
    el("div", { class: "actions" }, [
      button(W.labels_save, {
        role: "labels-save",
        kind: "primary",
        onclick: () => {
          const labels = labelsFromText(labelsText.value);
          app.saveUi({ task_labels: labels }).then(() => {
            labelsText.value = labels.join("\n");
            labelsStatus.textContent = WORDS.settings.saved;
          });
        },
      }),
      labelsStatus,
    ]),
  ]);
  labelsBox.hidden = true;
  const editLabels = button(W.edit_labels, {
    role: "edit-labels",
    "aria-expanded": "false",
    onclick: () => {
      labelsBox.hidden = !labelsBox.hidden;
      editLabels.setAttribute("aria-expanded", String(!labelsBox.hidden));
      labelsStatus.textContent = "";
      if (!labelsBox.hidden) {
        labelsText.value = (app.state.ui.task_labels ?? []).join("\n");
        labelsText.focus();
      }
    },
  });

  const desk = el("section", { class: "desk log-desk" }, [
    el("div", { class: "log-week-row" }, [earlier, weekWords, later]),
    el("div", { class: "log-actions" }, [editLabels, exportButton]),
    exportResult,
  ]);
  const content = el("div", { class: "log-content", role: "log-content" });
  const skipped = el("div", {});
  frame.body.replaceChildren(desk, labelsBox, content, skipped);

  function move(n) {
    week = weekAfter(week, n);
    filter = undefined;
    render();
  }

  function render() {
    const m = measure();
    weekWords.textContent = say(W.week, { day: dayWords(week.start_unix) });
    weekWords.dataset.week = isoDay(week.start_unix);
    bars?.dispose();
    bars = null;
    if (list.sessions.length === 0) {
      content.replaceChildren(el("p", { class: "log-empty", role: "log-empty", text: W.empty }));
      return;
    }
    const inWeek = stretchesIn(list.sessions, week);
    if (inWeek.length === 0) {
      content.replaceChildren(el("p", { class: "log-empty", role: "log-empty-week", text: W.empty_week }));
      return;
    }
    const days = byDay(list.sessions, week, m);
    const shownStates = BAR_ORDER.filter((name) => name !== "baseline" || days.some((d) => d.baseline > 0));

    // By day: the bars and the same numbers.
    const barsBox = el("div", { class: "log-bars" });
    bars = createDayBars(barsBox);
    bars.set(days, DAY_NAMES);
    barsBox.append(barLegend(days));
    const dayTable = el("table", { class: "table", role: "day-table" }, [
      el("thead", {}, [el("tr", {}, [el("th", { scope: "col", text: W.columns.day }), ...shownStates.map((name) => el("th", { scope: "col", class: "num", text: WORDS.states[name] }))])]),
      el(
        "tbody",
        {},
        days.map((d, i) => {
          const tr = el("tr", { role: `day-row-${i}` }, [
            el("th", { scope: "row", text: dayWords(week.days[i]) }),
            ...shownStates.map((name) => {
              const td = el("td", { class: "num", text: d[name] > 0 ? span(d[name]) : WORDS.format.none });
              td.dataset.state = name;
              td.dataset.seconds = String(d[name]);
              return td;
            }),
          ]);
          return tr;
        }),
      ),
    ]);

    // By label.
    const labels = byLabel(list.sessions, week, m);
    const labelTable = el("table", { class: "table", role: "label-table" }, [
      el("thead", {}, [
        el("tr", {}, [
          el("th", { scope: "col", text: W.columns.task }),
          el("th", { scope: "col", class: "num", text: W.columns.time }),
          el("th", { scope: "col", class: "num", text: WORDS.states.focused }),
          el("th", { scope: "col", class: "num", text: WORDS.states.calm }),
        ]),
      ]),
      el(
        "tbody",
        {},
        labels.map((row, i) => {
          const tr = el("tr", { role: `label-row-${i}` }, [
            el("td", { class: "label-cell", text: row.label ?? WORDS.session.task_none }),
            el("td", { class: "num", text: span(row.seconds) }),
            el("td", { class: "num", text: span(row.focused) }),
            el("td", { class: "num", text: span(row.calm) }),
          ]);
          tr.dataset.label = row.label ?? "";
          tr.dataset.seconds = String(row.seconds);
          tr.dataset.focused = String(row.focused);
          tr.dataset.calm = String(row.calm);
          return tr;
        }),
      ),
    ]);

    // The stretches, newest first, filtered by label.
    const filterButton = (text, value) => {
      const b = button(text, { role: "label-filter", "aria-pressed": String(filter === value), onclick: () => ((filter = value), render()) });
      b.classList.add("chip");
      b.dataset.label = value === undefined ? "" : (value ?? "");
      b.dataset.all = String(value === undefined);
      return b;
    };
    const filters = el("div", { class: "log-filters", aria_role: "group", "aria-label": W.columns.task }, [
      filterButton(W.all_labels, undefined),
      ...labels.map((row) => filterButton(row.label ?? WORDS.session.task_none, row.label)),
    ]);
    const entries = rows(list.sessions, week, filter, m);
    const entryTable = el("table", { class: "table", role: "entry-table" }, [
      el("thead", {}, [
        el("tr", {}, [
          el("th", { scope: "col", text: W.columns.when }),
          el("th", { scope: "col", text: W.columns.kind }),
          el("th", { scope: "col", text: W.columns.task }),
          el("th", { scope: "col", class: "num", text: W.columns.time }),
          el("th", { scope: "col", class: "num", text: WORDS.states.focused }),
          el("th", { scope: "col", class: "num", text: WORDS.states.calm }),
        ]),
      ]),
      el(
        "tbody",
        {},
        entries.map((row) => {
          const open = el("button", {
            type: "button",
            class: "link-button",
            role: "log-entry",
            text: say(WORDS.start.session_line, { day: dayWords(row.started_unix), time: time(row.started_unix) }),
            "aria-label": say(W.open_session, { id: row.id }),
            onclick: () => app.go("summary", { id: row.id }),
          });
          open.dataset.id = row.id;
          const tr = el("tr", { role: "entry-row" }, [
            el("td", {}, [open]),
            el("td", {}, [el("span", { text: WORDS.kinds[row.kind] ?? "" }), row.unfinished ? el("span", { class: "tag log-tag", role: "entry-unfinished", text: W.unfinished }) : null]),
            el("td", { class: "label-cell", role: "entry-label", text: row.label ?? WORDS.session.task_none }),
            el("td", { class: "num", text: span(row.seconds) }),
            el("td", { class: "num", text: row.kind === "record_only" ? WORDS.format.none : span(row.focused) }),
            el("td", { class: "num", text: row.kind === "record_only" ? WORDS.format.none : span(row.calm) }),
          ]);
          tr.dataset.label = row.label ?? "";
          tr.dataset.day = String(row.day);
          tr.dataset.id = row.id;
          return tr;
        }),
      ),
    ]);

    content.replaceChildren(
      group(W.by_day, [el("div", { class: "log-days" }, [barsBox, dayTable])], { role: "log-by-day" }),
      group(W.by_label, [labelTable], { role: "log-by-label" }),
      group(W.entries, [filters, entryTable], { role: "log-entries" }),
    );
  }

  function renderSkipped() {
    skipped.replaceChildren(
      ...(list.skipped.length
        ? [group(
            W.skipped,
            [
              el(
                "ul",
                { class: "log-skipped", role: "skipped-list" },
                list.skipped.map((s) => el("li", { role: "skipped-folder" }, [el("span", { class: "log-skipped-folder", text: s.folder }), el("span", { class: "field-note", text: s.reason })])),
              ),
            ],
            { role: "log-skipped" },
          )]
        : []),
    );
  }

  /** Show `next` (`{ sessions, skipped }`), at the week of its newest session. */
  function show(next, { keepWeek = false } = {}) {
    list = { sessions: next.sessions ?? [], skipped: next.skipped ?? [] };
    if (!keepWeek && list.sessions.length) week = weekOf(Math.max(...list.sessions.map((s) => s.started_unix)));
    filter = undefined;
    render();
    renderSkipped();
  }

  async function load(options) {
    try {
      const next = await app.call("list_sessions");
      if (!disposed) show(next, options);
    } catch (error) {
      // `call` has said what went wrong.
    }
  }
  render();
  const ready = load();
  const stop = app.subscribe((topic) => {
    if (topic === "settings" && !disposed) render();
  });

  return {
    ready,
    show,
    reload: () => load({ keepWeek: true }),
    week: () => week,
    list: () => list,
    exports: () => exports,
    exporting: () => exporting,
    bars: () => bars,
    dispose() {
      disposed = true;
      stop();
      bars?.dispose();
    },
  };
}
