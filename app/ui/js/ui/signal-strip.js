// The four signals as small traces, drawn on a 2D canvas each time data arrives (never in an
// animation frame). The names of the sensors are text beside the canvas.
import { el } from "../dom.js";
import { say, WORDS } from "../wording.js";

/** Seconds of signal the strip holds. */
const SECONDS = 10;
const ORDER = ["A2", "A1", "C4", "C3"];
const SHOWN = ["C3", "C4", "A1", "A2"];

export function createSignalStrip(container) {
  const canvas = el("canvas", { class: "strip-canvas", role: "signal-canvas" });
  canvas.setAttribute("role", "img");
  canvas.setAttribute("aria-label", say(WORDS.fit.signals_note, { n: SECONDS }));
  const names = el(
    "div",
    { class: "strip-names", "aria-hidden": "true" },
    SHOWN.map((name) => el("span", { text: WORDS.sensors[name] })),
  );
  const note = el("p", { class: "field-note", text: say(WORDS.fit.signals_note, { n: SECONDS }) });
  const root = el("div", { class: "strip", role: "signal-strip" }, [el("div", { class: "strip-rows" }, [names, canvas]), note]);
  container.append(root);
  /** One list of values for each sensor, and the rate they came at. */
  const kept = Object.fromEntries(ORDER.map((name) => [name, []]));
  let rate = 25;
  let nextSample = null;
  let drawn = 0;

  function draw() {
    const width = canvas.clientWidth;
    const height = canvas.clientHeight;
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
    const line = style.getPropertyValue("--cobalt-light").trim() || "#a9c0ff";
    const rule = style.getPropertyValue("--navy-3").trim() || "#2f3b5c";
    const rowHeight = height / SHOWN.length;
    const most = Math.round(SECONDS * rate);
    drawn = 0;
    SHOWN.forEach((name, row) => {
      const mid = rowHeight * (row + 0.5);
      c.strokeStyle = rule;
      c.lineWidth = 1;
      c.beginPath();
      c.moveTo(0, mid);
      c.lineTo(width, mid);
      c.stroke();
      const values = kept[name];
      if (values.length < 2) return;
      // Each row is scaled to its own largest swing, and never finer than 25 µV.
      let reach = 25;
      for (const v of values) if (Number.isFinite(v) && Math.abs(v) > reach) reach = Math.abs(v);
      c.strokeStyle = line;
      c.lineWidth = 1.25;
      c.beginPath();
      let pen = false;
      const start = most - values.length;
      for (let i = 0; i < values.length; i += 1) {
        const v = values[i];
        if (!Number.isFinite(v)) {
          pen = false;
          continue;
        }
        const x = ((start + i) / (most - 1)) * width;
        const y = mid - (v / reach) * (rowHeight * 0.42);
        if (pen) c.lineTo(x, y);
        else c.moveTo(x, y);
        pen = true;
      }
      c.stroke();
      drawn += 1;
    });
  }

  return {
    root,
    /** Take one `trace` event. A jump in its place on the timeline leaves a gap. */
    push(trace) {
      if (!trace || !Array.isArray(trace.points) || !trace.points.length) return;
      rate = 250 / (trace.samples_per_point || 10);
      const most = Math.round(SECONDS * rate);
      const jumped = nextSample !== null && trace.first_sample !== nextSample;
      if (nextSample !== null && trace.first_sample < nextSample) for (const name of ORDER) kept[name].length = 0;
      else if (jumped) for (const name of ORDER) kept[name].push(NaN);
      for (const point of trace.points) ORDER.forEach((name, i) => kept[name].push(point[i]));
      for (const name of ORDER) if (kept[name].length > most) kept[name].splice(0, kept[name].length - most);
      nextSample = trace.first_sample + trace.points.length * (trace.samples_per_point || 10);
      draw();
    },
    clear() {
      for (const name of ORDER) kept[name].length = 0;
      nextSample = null;
      draw();
    },
    /** How many of the four traces the last drawing held. */
    drawn: () => drawn,
    redraw: draw,
    dispose() {
      root.remove();
    },
  };
}
