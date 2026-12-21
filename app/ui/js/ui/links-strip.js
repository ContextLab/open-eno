// The links over a whole session: six rows, one per sensor pair. Each five-second window is
// drawn by its value where the engine drew the pair, and left empty where it did not or
// where there were no links. No hold here: the strip shows each window as it was computed.
// Under the rows, the tasks; across them, a mark at one second.
import { el } from "../dom.js";
import { LINK_PAIRS } from "../scene3d/links.js";
import { WORDS } from "../wording.js";
import { taskColours } from "./index-trace.js";

const WINDOW_S = 5;
const read = (style, name, fallback) => style.getPropertyValue(name).trim() || fallback;

export function createLinksStrip(container, { onPick } = {}) {
  const canvas = el("canvas", { class: "links-strip-canvas", role: "links-strip", aria_role: "img", "aria-label": WORDS.network.strip });
  const names = el(
    "div",
    { class: "links-strip-names", "aria-hidden": "true" },
    LINK_PAIRS.map(([a, b]) => el("span", { text: `${a} – ${b}` })),
  );
  const root = el("div", { class: "links-strip" }, [names, canvas]);
  container.append(root);

  let windows = [];
  let stretches = [];
  let seconds = 0;
  let band = "alpha";
  let mark = null;
  let drawn = null;

  const geometry = () => {
    const width = canvas.clientWidth;
    const height = canvas.clientHeight;
    const strip = 10;
    const rows = { top: 0, bottom: height - strip - 6 };
    const row = (rows.bottom - rows.top) / 6;
    const to = Math.max(60, Math.ceil(seconds / 60) * 60);
    const x = (second) => (second / to) * width;
    return { width, height, strip, rows, row, to, x };
  };

  function draw() {
    const g = geometry();
    const cells = [0, 1, 2, 3, 4, 5].map(() => []);
    for (const w of windows) w.drawn[band].forEach((on, pair) => on && cells[pair].push(w.window_end_s));
    drawn = {
      windows: windows.length,
      rows: 6,
      band,
      cells,
      first_window_end_s: windows.length ? windows[0].window_end_s : null,
      to: g.to,
      mark,
    };
    if (!g.width || !g.height) return;
    const ratio = window.devicePixelRatio || 1;
    if (canvas.width !== Math.round(g.width * ratio) || canvas.height !== Math.round(g.height * ratio)) {
      canvas.width = Math.round(g.width * ratio);
      canvas.height = Math.round(g.height * ratio);
    }
    const c = canvas.getContext("2d");
    c.setTransform(ratio, 0, 0, ratio, 0, 0);
    c.clearRect(0, 0, g.width, g.height);
    const style = getComputedStyle(canvas);
    const colours = { rule: read(style, "--navy-3", "#2f3b5c"), link: read(style, "--cobalt-light", "#a9c0ff"), mark: read(style, "--amber", "#f2b33d") };
    // Row rules.
    c.fillStyle = colours.rule;
    for (let i = 1; i <= 6; i += 1) c.fillRect(0, Math.round(g.rows.top + i * g.row) - 1, g.width, 1);
    // The windows: stronger values are more opaque.
    c.fillStyle = colours.link;
    for (const w of windows) {
      const left = g.x(Math.max(0, w.window_end_s - WINDOW_S));
      const wide = Math.max(1, g.x(w.window_end_s) - left - 1);
      w.drawn[band].forEach((on, pair) => {
        if (!on) return;
        const value = Math.max(0, Math.min(1, w.value[band][pair]));
        c.globalAlpha = 0.35 + 0.65 * value;
        c.fillRect(left, g.rows.top + pair * g.row + 3, wide, g.row - 7);
      });
    }
    c.globalAlpha = 1;
    // The tasks.
    const fills = taskColours(stretches);
    stretches.forEach((stretch, i) => {
      const start = Math.max(0, stretch.start_s);
      const end = Math.min(g.to, stretch.end_s ?? seconds);
      if (end <= start) return;
      c.fillStyle = fills.get(stretch.label ?? null) ?? colours.rule;
      c.fillRect(g.x(start) + (i ? 1 : 0), g.height - g.strip, Math.max(1, g.x(end) - g.x(start) - (i ? 1 : 0)), g.strip);
    });
    if (mark !== null) {
      c.fillStyle = colours.mark;
      c.fillRect(Math.round(g.x(mark)), 0, 1, g.height);
    }
  }

  const observer = new ResizeObserver(() => draw());
  observer.observe(canvas);
  canvas.addEventListener("click", (event) => {
    const g = geometry();
    if (!g.width) return;
    const second = Math.round((event.offsetX / g.width) * g.to);
    onPick?.(Math.max(1, Math.min(seconds, second)));
  });

  return {
    root,
    canvas,
    /** The windows (`linkWindows`), the task stretches, the session's length and the band. */
    set(nextWindows, nextStretches, nextSeconds, nextBand) {
      windows = nextWindows;
      stretches = nextStretches ?? [];
      seconds = nextSeconds;
      band = nextBand;
      draw();
    },
    setBand(next) {
      band = next;
      draw();
    },
    setMark(second) {
      mark = second;
      draw();
    },
    /** What the last drawing held. */
    describe: () => drawn,
    /** Where a window's cell of a pair lies in the canvas, in CSS pixels: its middle. */
    cellAt(window_end_s, pair) {
      const g = geometry();
      return { x: (g.x(Math.max(0, window_end_s - WINDOW_S)) + g.x(window_end_s)) / 2, y: g.rows.top + (pair + 0.5) * g.row };
    },
    dispose() {
      observer.disconnect();
      root.remove();
    },
  };
}
