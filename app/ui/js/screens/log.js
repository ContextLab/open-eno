// The work log: the saved sessions' task stretches by week, by day and by label, the
// stretches themselves (each opens its session's Summary), the folders the backend left
// out, the quick-switch labels, and the CSV export.
import { button, el, group } from "../dom.js";
import { day as dayWords, isoDay, span, time } from "../format.js";
import { byDay, byLabel, rows, stretchesIn, weekAfter, weekOf } from "../model/log.js";
import { BAR_ORDER, barLegend, createDayBars } from "../ui/day-bars.js";
import { createPager } from "../ui/pager.js";
import { createTabs } from "../ui/tabs.js";
import { WORDS, say } from "../wording.js";

const W = WORDS.log;

/** How many rows of the sessions table show at a time. */
export const ENTRIES_SHOWN = 7;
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
  frame.standardNav(app, { here: "log", roles: { start: "log-new" } });

  let list = { sessions: [], skipped: [] };
  let week = weekOf(Date.now() / 1000);
  let filter; // undefined: every label
  // The page of the sessions list, kept while the week and the label stay the same: saving a
  // setting or reading the folder again draws the screen anew and must not turn the page back.
  let entryPage = { of: "", page: 0 };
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
  const labelsText = el("textarea", { class: "log-labels-text", role: "labels-text", id: "log-labels", rows: "12", maxlength: "800", "aria-describedby": "log-labels-hint" });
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
  const desk = el("section", { class: "desk log-desk" }, [
    el("div", { class: "log-week-row" }, [earlier, weekWords, later]),
    el("div", { class: "log-actions" }, [exportResult, exportButton]),
  ]);
  // One part shows at a time: by day, by task, the sessions, the labels, and the folders
  // that could not be read when there are any.
  const dayPanel = el("div", { class: "log-panel", role: "log-by-day" });
  const taskPanel = el("div", { class: "log-panel paged", role: "log-by-label" });
  const entriesPanel = el("div", { class: "log-panel paged", role: "log-entries" });
  const skippedPanel = el("div", { class: "log-panel paged", role: "log-skipped" });
  const holder = el("div", { class: "log", role: "log-content" });
  let tabs = null;
  let hadSkipped = null;
  function buildTabs() {
    const has = list.skipped.length > 0;
    if (tabs && has === hadSkipped) return;
    hadSkipped = has;
    const chosen = tabs?.selected();
    tabs = createTabs({
      role: "log-view",
      label: W.heading,
      onchange: (id) => {
        if (id !== "labels") return;
        labelsStatus.textContent = "";
        labelsText.value = (app.state.ui.task_labels ?? []).join("\n");
      },
      tabs: [
        { id: "days", text: W.by_day, content: dayPanel },
        { id: "tasks", text: W.by_label, content: taskPanel },
        { id: "sessions", text: W.entries, content: entriesPanel },
        { id: "labels", text: W.edit_labels, content: labelsBox },
        has ? { id: "skipped", text: W.skipped, content: skippedPanel } : null,
      ].filter(Boolean),
    });
    if (chosen) tabs.select(chosen);
    holder.replaceChildren(desk, tabs.element);
  }
  frame.body.replaceChildren(holder);
  labelsText.value = (app.state.ui.task_labels ?? []).join("\n");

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
    buildTabs();
    const nothing = list.sessions.length === 0 ? ["log-empty", W.empty] : stretchesIn(list.sessions, week).length === 0 ? ["log-empty-week", W.empty_week] : null;
    if (nothing) {
      // The same sentence in each of the three parts; the first carries the name.
      dayPanel.replaceChildren(el("p", { class: "log-empty", role: nothing[0], text: nothing[1] }));
      taskPanel.replaceChildren(el("p", { class: "log-empty", text: nothing[1] }));
      entriesPanel.replaceChildren(el("p", { class: "log-empty", text: nothing[1] }));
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
    const labelBody = el("tbody", {});
    const labelTable = el("table", { class: "table table-fixed", role: "label-table" }, [
      el("thead", {}, [
        el("tr", {}, [
          el("th", { scope: "col", text: W.columns.task }),
          el("th", { scope: "col", class: "num", text: W.columns.time }),
          el("th", { scope: "col", class: "num", text: WORDS.states.focused }),
          el("th", { scope: "col", class: "num", text: WORDS.states.calm }),
        ]),
      ]),
      labelBody,
    ]);
    const labelPager = createPager({ role: "label-rows", perPage: 9, render: (shown) => labelBody.replaceChildren(...shown) });
    labelPager.set(
        labels.map((row, i) => {
          const tr = el("tr", { role: `label-row-${i}` }, [
            el("td", { class: "label-cell cut", "data-typed": "", title: row.label ?? WORDS.session.task_none, text: row.label ?? WORDS.session.task_none }),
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
    );

    // The stretches, newest first, filtered by label.
    // "" stands for every task, "none" for no task, "label:…" for a label.
    const keyOf = (value) => (value === undefined ? "" : value === null ? "none" : `label:${value}`);
    const filterSelect = el(
      "select",
      { class: "select", role: "label-filter", id: "log-filter" },
      [el("option", { value: "", text: W.all_labels }), ...labels.map((row) => el("option", { value: keyOf(row.label ?? null), text: row.label ?? WORDS.session.task_none }))],
    );
    filterSelect.value = keyOf(filter);
    filterSelect.addEventListener("change", () => {
      const key = filterSelect.value;
      filter = key === "" ? undefined : key === "none" ? null : key.slice(6);
      render();
      holder.querySelector('[data-role="label-filter"]')?.focus();
    });
    const filters = el("div", { class: "field log-filters" }, [el("label", { class: "field-label", for: "log-filter", text: W.columns.task }), filterSelect]);
    const entries = rows(list.sessions, week, filter, m);
    const entryBody = el("tbody", {});
    const entryTable = el("table", { class: "table table-fixed log-entry-table", role: "entry-table" }, [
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
      entryBody,
    ]);
    // What a session file says there is to know is shown whole, in a dialog, for the session
    // whose "Note" was pressed.
    const noteButton = (row) => {
      const b = el("button", { type: "button", class: "tag tag-button log-tag", role: "entry-note", text: W.note, "aria-haspopup": "dialog" });
      b.addEventListener("click", () =>
        app.open("message", {
          heading: W.note,
          lead: say(WORDS.start.session_line, { day: dayWords(row.started_unix), time: time(row.started_unix) }),
          text: row.note,
        }),
      );
      return b;
    };
    const entryPager = createPager({ role: "entry-rows", perPage: ENTRIES_SHOWN, render: (shown) => entryBody.replaceChildren(...shown), onPage: (page) => (entryPage.page = page) });
    const kept = entryPage.page;
    entryPager.set(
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
            el("td", { class: "log-kind-cell" }, [
              el("span", { text: WORDS.kinds[row.kind] ?? "" }),
              row.unfinished ? el("span", { class: "tag log-tag", role: "entry-unfinished", text: W.unfinished }) : null,
              row.unrecorded_parts > 0 ? el("span", { class: "tag log-tag", role: "entry-part-missing", title: say(W.part_missing_title, { n: row.unrecorded_parts }), text: W.part_missing }) : null,
              row.note ? noteButton(row) : null,
            ]),
            el("td", { class: "label-cell cut", "data-typed": "", role: "entry-label", title: row.label ?? WORDS.session.task_none, text: row.label ?? WORDS.session.task_none }),
            el("td", { class: "num", text: span(row.seconds) }),
            el("td", { class: "num", text: row.kind === "record_only" ? WORDS.format.none : span(row.focused) }),
            el("td", { class: "num", text: row.kind === "record_only" ? WORDS.format.none : span(row.calm) }),
          ]);
          tr.dataset.label = row.label ?? "";
          tr.dataset.day = String(row.day);
          tr.dataset.id = row.id;
          return tr;
        }),
    );
    dayPanel.replaceChildren(el("div", { class: "log-days" }, [barsBox, dayTable]));
    taskPanel.replaceChildren(labelTable, labelPager.element);
    const pageOf = `${week.start ?? JSON.stringify(week)} ${filter ?? ""}`;
    if (entryPage.of === pageOf) entryPager.go(kept);
    entryPage = { of: pageOf, page: entryPager.page() };
    entriesPanel.replaceChildren(filters, entryTable, el("div", { class: "log-foot" }, [entryPager.element]));
  }

  // A table like the Log's others: the folder by its name, and beside it, whole, why it was
  // left out. Five to a page: a reason may take two lines.
  const skippedBody = el("tbody", { role: "skipped-list" });
  const skippedTable = el("table", { class: "table table-fixed log-skipped", role: "skipped-table" }, [
    el("thead", {}, [el("tr", {}, [el("th", { scope: "col", class: "log-skipped-folder", text: W.skipped_folder }), el("th", { scope: "col", text: W.skipped_reason })])]),
    skippedBody,
  ]);
  const skippedPager = createPager({
    role: "skipped",
    perPage: 5,
    render: (shown) =>
      skippedBody.replaceChildren(
        ...shown.map((s) =>
          el("tr", { role: "skipped-folder" }, [el("td", { class: "label-cell cut", "data-typed": "", title: s.folder, text: s.folder }), el("td", { class: "log-skipped-reason", text: s.reason })]),
        ),
      ),
  });
  skippedPanel.replaceChildren(el("p", { class: "group-note", text: W.skipped_note }), skippedTable, skippedPager.element);
  function renderSkipped() {
    skippedPager.set(list.skipped);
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
