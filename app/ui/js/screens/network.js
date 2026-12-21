// The Network screen: one session's brain view after the fact. A scrubber moves through the
// session's seconds; the brain panel shows the line of that second with the links held as
// they were during the session; a strip shows every link window as it was computed; a table
// gives one pair's mean in each task.
import { button, el, group } from "../dom.js";
import { percent } from "../format.js";
import { AREA_ORDER } from "../model/areas.js";
import { linkWindows, meanByStretch, sessionMean } from "../model/links-by-task.js";
import { meanLine } from "../model/session-mean.js";
import { stretchAt } from "../model/tally.js";
import { LINK_PAIRS } from "../scene3d/links.js";
import { createBrainPanel, linkValue } from "../ui/brain-panel.js";
import { createLinksStrip } from "../ui/links-strip.js";
import { createPager } from "../ui/pager.js";
import { createTabs } from "../ui/tabs.js";
import { WORDS, areaName, say } from "../wording.js";

const W = WORDS.network;
/** How long one second of the session takes while it plays, in milliseconds. */
export const PLAY_STEP_MS = 50;

const pairName = ([a, b]) => say(WORDS.brain.link_name, { a: WORDS.sensors[a], b: WORDS.sensors[b] });

/** Where second `t` lies, in words: the minute, the second and the task. */
export function positionWords(t, stretches) {
  const stretch = stretches.length ? stretches[stretchAt(stretches, t - 1)] : null;
  return say(W.position_words, { minute: Math.floor(t / 60), second: t % 60, task: stretch?.label ?? WORDS.session.task_none });
}

function build(app, frame, data, params) {
  const { lines, stretches } = data;
  const last = lines.length ? lines[lines.length - 1].second : 0;
  const windows = linkWindows(lines);
  let t = Math.min(Math.max(1, params.second ?? Math.min(last, 130)), Math.max(1, last));
  let timer = null;
  let pair = 0;

  frame.standardNav(app, { back: { role: "network-back", go: () => app.go("summary", params.from ?? (data.id ? { id: data.id } : { live: true })) } });

  // The scrubber.
  const range = el("input", { type: "range", class: "slider network-range", role: "scrubber", min: "1", max: String(Math.max(1, last)), step: "1", value: String(t), "aria-label": W.position });
  const words = el("p", { class: "network-position figure", "data-typed": "", role: "position-words", "aria-live": "off" });
  const still = () => Boolean(app.state.still);
  const play = button(still() ? W.step : W.play, { role: "network-play", kind: "primary" });
  const desk = el("section", { class: "desk network-desk" }, [
    el("div", { class: "network-scrub" }, [el("div", { class: "network-scrub-head" }, [el("h2", { class: "group-heading", text: W.position }), words]), range]),
    play,
  ]);

  const panelBox = el("div", { class: "network-brain" });
  const brain = createBrainPanel(panelBox, { app });

  // The session's average, beside the scrubbed values.
  const average = el("section", { class: "network-average", role: "average" });
  function showAverage() {
    const mean = sessionMean(lines, brain.band());
    const areaRows = AREA_ORDER.map((id, i) =>
      el("li", { class: "brain-row" }, [el("span", { class: "brain-name", text: areaName(id) }), el("span", { class: "brain-value figure", role: `average-area-${id}`, text: mean.shares ? percent(mean.shares[i]) : "" })]),
    );
    const linkRows = LINK_PAIRS.map((p, i) =>
      el("li", { class: "brain-row" }, [
        el("span", { class: "brain-name", text: pairName(p) }),
        el("span", { class: "brain-value figure", role: `average-link-${i}`, text: mean.links ? linkValue(mean.links.values[i]) : "" }),
      ]),
    );
    average.replaceChildren(
      el("p", { class: "group-note", text: W.average_note }),
      el("div", { class: "network-average-lists" }, [
        el("div", {}, [el("h3", { class: "brain-heading", text: WORDS.brain.areas }), el("ul", { class: "brain-list" }, areaRows)]),
        el("div", {}, [el("h3", { class: "brain-heading", text: WORDS.brain.links }), mean.links ? el("ul", { class: "brain-list" }, linkRows) : el("p", { class: "field-note", text: W.no_links })]),
      ]),
    );
  }

  // The links over the session, and what follows from them.
  const hasLinks = windows.length > 0;
  let strip = null;
  const strongest = el("ul", { class: "network-strongest", role: "strongest-list" });
  const strongestNone = el("p", { class: "field-note", role: "strongest-none", text: W.strongest_none });
  const byTaskBody = el("tbody", {});
  const pairSelect = el(
    "select",
    { class: "select", role: "pair-select", id: "network-pair" },
    LINK_PAIRS.map((p, i) => el("option", { value: String(i), text: pairName(p) })),
  );
  pairSelect.addEventListener("change", () => {
    pair = Number(pairSelect.value);
    showByTask();
  });
  function showByTask() {
    const rows = meanByStretch(windows, stretches, brain.band(), pair).map((row, i) => {
      const tr = el("tr", { role: `by-task-row-${i}` }, [
        el("td", { class: "label-cell cut", "data-typed": "", title: row.label ?? WORDS.session.task_none, text: row.label ?? WORDS.session.task_none }),
        el("td", { class: "num", role: "by-task-mean", text: row.mean === null ? WORDS.format.none : linkValue(row.mean) }),
        el("td", { class: "num", role: "by-task-windows", text: String(row.windows) }),
      ]);
      tr.dataset.mean = row.mean === null ? "" : String(row.mean);
      tr.dataset.windows = String(row.windows);
      return tr;
    });
    byTaskPager.set(rows);
  }
  const byTaskPager = createPager({ role: "by-task", perPage: 8, render: (shown) => byTaskBody.replaceChildren(...shown) });
  // One part shows at a time under the position: the brain view, the links over the
  // session, the mean of a link by task, and the session's average.
  const parts = [{ id: "brain", text: WORDS.brain.heading, content: panelBox }];
  if (hasLinks) {
    const stripBox = el("div", {});
    strip = createLinksStrip(stripBox, { onPick: (second) => move(second) });
    strip.set(windows, stretches, last, brain.band());
    const C = W.by_task_columns;
    parts.push(
      {
        id: "links",
        text: W.strip,
        content: el("div", { class: "network-links" }, [
          el("section", { role: "network-strip" }, [el("p", { class: "group-note", text: W.strip_note }), stripBox]),
          group(W.strongest, [strongestNone, strongest], { role: "network-strongest" }),
        ]),
      },
      {
        id: "tasks",
        text: W.by_task,
        content: el("section", { class: "paged network-by-task", role: "network-by-task" }, [
          el("div", { class: "field network-pair" }, [el("label", { class: "field-label", for: "network-pair", text: W.pair }), pairSelect]),
          el("table", { class: "table table-fixed", role: "by-task-table" }, [
            el("thead", {}, [el("tr", {}, [el("th", { scope: "col", text: C.label }), el("th", { scope: "col", class: "num", text: C.mean }), el("th", { scope: "col", class: "num", text: C.windows })])]),
            byTaskBody,
          ]),
          byTaskPager.element,
        ]),
      },
    );
  } else {
    parts.push({ id: "links", text: W.strip, content: el("p", { class: "network-none", role: "no-links", text: W.no_links }) });
  }
  parts.push({ id: "average", text: W.average, content: average });
  const tabs = createTabs({ role: "network-view", label: W.heading, tabs: parts });

  function show() {
    range.value = String(t);
    const text = positionWords(t, stretches);
    words.textContent = text;
    words.title = text;
    range.setAttribute("aria-valuetext", text);
    brain.setLines(lines, t);
    strip?.setMark(t);
    if (hasLinks) {
      const held = brain.values().links;
      const shown = held.values === null ? [] : LINK_PAIRS.map((p, i) => ({ p, i, value: held.values[i] })).filter((row) => held.shown[row.i]);
      shown.sort((a, b) => b.value - a.value);
      strongest.replaceChildren(
        ...shown.map((row) => {
          const li = el("li", { class: "brain-row", role: "strongest-row" }, [el("span", { class: "brain-name", text: pairName(row.p) }), el("span", { class: "brain-value figure", text: linkValue(row.value) })]);
          li.dataset.pair = String(row.i);
          return li;
        }),
      );
      strongestNone.hidden = shown.length > 0;
    }
  }
  function move(second) {
    t = Math.max(1, Math.min(Math.max(1, last), Math.round(second)));
    show();
  }
  function stopPlaying() {
    if (timer === null) return;
    clearInterval(timer);
    timer = null;
    play.textContent = still() ? W.step : W.play;
    play.dataset.playing = "false";
  }
  play.dataset.playing = "false";
  play.addEventListener("click", () => {
    if (still()) {
      // Reduced motion: one second a press.
      stopPlaying();
      move(t + 1);
      return;
    }
    if (timer !== null) return stopPlaying();
    if (t >= last) move(1);
    play.textContent = W.pause;
    play.dataset.playing = "true";
    timer = setInterval(() => {
      if (t >= last) return stopPlaying();
      move(t + 1);
    }, PLAY_STEP_MS);
  });
  range.addEventListener("input", () => {
    stopPlaying();
    move(Number(range.value));
  });

  // The band is the panel's; the strip, the table and the average follow it.
  let band = brain.band();
  const follow = () => {
    if (brain.band() === band) return;
    band = brain.band();
    strip?.setBand(band);
    showByTask();
    showAverage();
    show();
  };
  panelBox.addEventListener("change", () => queueMicrotask(follow));
  const stop = app.subscribe((topic) => {
    if (topic === "still") {
      stopPlaying();
      play.textContent = still() ? W.step : W.play;
    }
  });

  frame.body.replaceChildren(el("div", { class: "network" }, [desk, tabs.element]));
  showByTask();
  show();

  return {
    data,
    tabs,
    brain,
    strip,
    second: () => t,
    move,
    windows,
    dispose() {
      stopPlaying();
      stop();
      brain.dispose();
      strip?.dispose();
    },
  };
}

/** `params`: `{ id }` for a saved session, `{ live: true }` for the one that just ended; `from` is where Back goes. */
export function createNetwork(app, frame, params = {}) {
  frame.heading(W.heading);
  frame.body.classList.add("screen-network");
  const loading = el("p", { class: "field-note", role: "network-loading", text: WORDS.summary.loading });
  frame.body.replaceChildren(loading);
  frame.standardNav(app, { back: { role: "network-back", go: () => app.go(params.id || params.live ? "summary" : "start", params.from ?? params) } });
  let built = null;
  let disposed = false;
  const ready = (async () => {
    let data = null;
    if (params.id) {
      try {
        const detail = await app.call("read_session", { id: params.id });
        data = { id: detail.entry.id, lines: detail.metrics, stretches: detail.entry.tasks.map((s) => ({ label: s.label ?? null, start_s: s.start_s, end_s: s.end_s })) };
      } catch (error) {
        loading.textContent = "";
        return;
      }
    } else if (params.live && app.state.session?.ended_summary) {
      const s = app.state.session;
      data = { id: null, lines: s.lines, stretches: s.stretches.map((x, i) => ({ label: x.label ?? null, start_s: x.start_s, end_s: s.stretches[i + 1]?.start_s ?? s.ended_summary.actual_s })) };
    }
    if (disposed) return;
    if (!data) {
      loading.textContent = WORDS.summary.nothing;
      return;
    }
    built = build(app, frame, data, params);
  })();
  return {
    ready,
    built: () => built,
    mean: () => (built ? meanLine(built.data.lines) : null),
    dispose() {
      disposed = true;
      built?.dispose();
    },
  };
}
