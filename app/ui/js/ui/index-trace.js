// The value of each second of a session as a line over time, drawn on a 2D canvas each time
// data arrives (never in an animation frame). What it shows is also given as numbers by
// `describe()`, and the screens put the latest value beside it as text.
import { trace } from "../model/tally.js";

const read = (style, name, fallback) => style.getPropertyValue(name).trim() || fallback;
/** The fill of each task's part of the strip under the chart, in turn. */
const TASK_FILLS = ["#6876a0", "#a9c0ff", "#3ed6c8", "#8f9bbb", "#d5dbea"];

/**
 * A chart on `canvas` for a session of `kind` under `measure` (`app` or `own`).
 * `window_seconds`: how many of the latest seconds are shown; null shows them all.
 */
/**
 * The fill of each task label in the strip: labels take the fills in the order they first
 * appear, and the same label always has the same fill. Returns a Map from label to colour.
 */
export function taskColours(stretches) {
  const colours = new Map();
  for (const stretch of stretches ?? []) {
    const label = stretch.label ?? null;
    if (label !== null && !colours.has(label)) colours.set(label, TASK_FILLS[colours.size % TASK_FILLS.length]);
  }
  return colours;
}

export function createIndexTrace(canvas, { kind, measure, window_seconds = null } = {}) {
  let lines = [];
  let stretches = null;
  let levels = {};
  let drawn = null;
  let mark = null;

  // A chart on a tab that is not shown is not drawn: it is drawn once when its tab is chosen,
  // or when someone asks what it holds.
  let pending = false;
  let draws = 0;
  function draw(forced = false) {
    if (!forced && canvas.closest(".is-away")) {
      pending = true;
      return;
    }
    pending = false;
    draws += 1;
    canvas.dataset.draws = String(draws);
    const width = canvas.clientWidth;
    const height = canvas.clientHeight;
    const points = trace(lines, kind, measure);
    const last = points.length ? points[points.length - 1].second : 0;
    const from = window_seconds && last > window_seconds ? last - window_seconds : 0;
    // The chart is as wide as the session so far, to the next whole minute.
    const to = Math.max(60, Math.ceil(last / 60) * 60);
    const shown = points.filter((p) => p.second > from);
    const values = shown.filter((p) => p.value !== null).map((p) => p.value);
    const level = levels.level ?? null;
    // The range: wide enough for the values, the level and (own) the baseline at 0.
    let low = measure === "own" ? -2 : 0;
    let high = level !== null ? level * 1.35 : 1;
    for (const v of values) {
      if (v < low) low = v;
      if (v > high) high = v;
    }
    if (measure === "own") {
      low = Math.max(low, -8);
      high = Math.min(Math.max(high, 4.5), 12);
    }
    drawn = {
      from,
      to,
      seconds: shown.length,
      with_value: values.length,
      empty: shown.filter((p) => p.value === null).map((p) => p.second),
      dimmed: shown.filter((p) => p.value !== null && !p.clean).map((p) => p.second),
      level,
      baseline_line_at: measure === "own" ? 0 : null,
      baseline_shaded_until: measure === "own" ? (levels.baseline_closed_at ?? null) : null,
      runs: 0,
      strip: stretches ? stretches.length : 0,
      low,
      high,
    };
    if (!width || !height) return;
    const ratio = window.devicePixelRatio || 1;
    if (canvas.width !== Math.round(width * ratio) || canvas.height !== Math.round(height * ratio)) {
      canvas.width = Math.round(width * ratio);
      canvas.height = Math.round(height * ratio);
    }
    const c = canvas.getContext("2d");
    c.setTransform(ratio, 0, 0, ratio, 0, 0);
    c.clearRect(0, 0, width, height);
    const style = getComputedStyle(canvas);
    const colours = {
      line: read(style, "--text", "#ffffff"),
      dim: read(style, "--not-clean", "#8f9bbb"),
      rule: read(style, "--navy-3", "#2f3b5c"),
      level: read(style, "--amber", "#f2b33d"),
      shade: read(style, "--navy-2", "#1d2740"),
      base: read(style, "--slider-track", "#8794bd"),
    };
    const strip = stretches ? 10 : 0;
    const plot = { left: 0, right: width, top: 6, bottom: height - strip - (strip ? 6 : 2) };
    const x = (second) => plot.left + ((second - from) / (to - from)) * (plot.right - plot.left);
    const y = (value) => plot.bottom - ((Math.max(low, Math.min(high, value)) - low) / (high - low)) * (plot.bottom - plot.top);

    // The baseline period, shaded up to the second it closed.
    if (drawn.baseline_shaded_until !== null && drawn.baseline_shaded_until > from) {
      c.fillStyle = colours.shade;
      c.fillRect(x(from), plot.top, x(drawn.baseline_shaded_until) - x(from), plot.bottom - plot.top);
    }
    c.lineWidth = 1;
    c.strokeStyle = colours.rule;
    c.beginPath();
    c.moveTo(plot.left, plot.bottom + 0.5);
    c.lineTo(plot.right, plot.bottom + 0.5);
    c.stroke();
    if (measure === "own") {
      c.strokeStyle = colours.base;
      c.beginPath();
      c.moveTo(plot.left, Math.round(y(0)) + 0.5);
      c.lineTo(plot.right, Math.round(y(0)) + 0.5);
      c.stroke();
    }
    if (level !== null) {
      c.strokeStyle = colours.level;
      c.setLineDash([5, 4]);
      c.beginPath();
      c.moveTo(plot.left, Math.round(y(level)) + 0.5);
      c.lineTo(plot.right, Math.round(y(level)) + 0.5);
      c.stroke();
      c.setLineDash([]);
    }
    // The values: seconds without one are left empty and never joined across; a second that
    // was not clean is drawn dimmed.
    c.lineWidth = 1.5;
    c.lineJoin = "round";
    const columns = Math.max(1, Math.round(plot.right - plot.left));
    drawn.columns = columns;
    drawn.points_drawn = 0;
    if (shown.length > 2 * columns) {
      drawColumns(c, shown, { x, y, columns, from, to, colours });
      return finish(c, { x, plot, height, strip, last, colours });
    }
    let previous = null;
    for (const p of shown) {
      if (p.value !== null) drawn.points_drawn += 1;
      if (p.value === null) {
        previous = null;
        continue;
      }
      if (previous === null || previous.second !== p.second - 1) {
        drawn.runs += 1;
        // A second on its own still shows, as a dot.
        c.fillStyle = p.clean ? colours.line : colours.dim;
        c.fillRect(x(p.second) - 0.75, y(p.value) - 0.75, 1.5, 1.5);
      } else {
        c.strokeStyle = p.clean && previous.clean ? colours.line : colours.dim;
        c.beginPath();
        c.moveTo(x(previous.second), y(previous.value));
        c.lineTo(x(p.second), y(p.value));
        c.stroke();
      }
      previous = p;
    }
    finish(c, { x, plot, height, strip, last, colours });
  }

  /**
   * A long session: more seconds than twice the pixel columns. Each column draws its lowest
   * and its highest value (two points), joined to the next column unless a second without a
   * value lies between; a column whose seconds are all without a value stays empty.
   */
  function drawColumns(c, shown, { x, y, columns, from, to, colours }) {
    const per = (to - from) / columns;
    let previous = null;
    let i = 0;
    for (let column = 0; column < columns && i < shown.length; column += 1) {
      const until = from + (column + 1) * per;
      let low = Infinity;
      let high = -Infinity;
      let clean = true;
      let gap = false;
      let lastValue = null;
      let firstValue = null;
      for (; i < shown.length && shown[i].second <= until; i += 1) {
        const p = shown[i];
        if (p.value === null) {
          gap = true;
          continue;
        }
        if (firstValue === null) firstValue = p.value;
        lastValue = p.value;
        if (p.value < low) low = p.value;
        if (p.value > high) high = p.value;
        if (!p.clean) clean = false;
      }
      if (lastValue === null) {
        previous = null;
        continue;
      }
      const px = x(from + (column + 0.5) * per);
      drawn.points_drawn += 2;
      if (previous === null) drawn.runs += 1;
      c.strokeStyle = clean && (previous === null || previous.clean) ? colours.line : colours.dim;
      c.beginPath();
      if (previous !== null) {
        c.moveTo(previous.px, y(previous.value));
        c.lineTo(px, y(firstValue));
      }
      c.moveTo(px, y(low));
      c.lineTo(px, y(high) - 0.01);
      c.stroke();
      previous = gap ? null : { px, value: lastValue, clean };
    }
  }

  function finish(c, { x, plot, height, strip, last, colours }) {
    const from = drawn.from;
    const to = drawn.to;
    // Under it, a strip by task.
    if (stretches) {
      const fills = taskColours(stretches);
      stretches.forEach((stretch, i) => {
        const start = Math.max(from, stretch.start_s);
        const end = Math.min(to, stretch.end_s ?? last);
        if (end <= start) return;
        c.fillStyle = fills.get(stretch.label ?? null) ?? colours.rule;
        c.fillRect(x(start) + (i ? 1 : 0), height - strip, Math.max(1, x(end) - x(start) - (i ? 1 : 0)), strip);
      });
    }
    // A mark at one second (the Network screen's position).
    if (mark !== null && mark > from && mark <= to) {
      c.strokeStyle = colours.level;
      c.lineWidth = 1;
      c.beginPath();
      c.moveTo(Math.round(x(mark)) + 0.5, plot.top);
      c.lineTo(Math.round(x(mark)) + 0.5, height);
      c.stroke();
    }
  }

  const observer = new ResizeObserver(() => draw());
  observer.observe(canvas);
  const onShown = () => {
    if (pending && !canvas.closest(".is-away")) draw();
  };
  document.addEventListener("tab-shown", onShown);

  return {
    /**
     * The lines so far; `stretches` (`[{ label, start_s, end_s }]`, or null for no strip);
     * `levels`: `{ level, baseline_closed_at }`.
     */
    set(nextLines, nextStretches = null, nextLevels = {}) {
      lines = nextLines;
      stretches = nextStretches;
      levels = nextLevels ?? {};
      draw();
    },
    /** Draw a mark at `second` (null for none). */
    setMark(second) {
      mark = second;
      draw();
    },
    /** What the last drawing held, as numbers. */
    describe() {
      if (pending) draw(true);
      return drawn;
    },
    /** The second at a horizontal place in the canvas (CSS pixels from its left edge). */
    secondAt(px) {
      if (!drawn || !canvas.clientWidth) return null;
      return Math.round(drawn.from + (px / canvas.clientWidth) * (drawn.to - drawn.from));
    },
    dispose() {
      observer.disconnect();
      document.removeEventListener("tab-shown", onShown);
    },
  };
}
