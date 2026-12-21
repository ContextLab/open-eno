// What the screens' checks measure on whatever is showing: the contrast of every text and
// control edge (WCAG 2.2's formula, from computed styles), text that is not from the wording
// file, controls without a name, and what Tab can reach.
import { WORDS } from "../wording.js";
import { press, shown } from "./drive.js";
import { sleep } from "./run.js";

const TEXT_LIMIT = 4.5;
const EDGE_LIMIT = 3;
const CONTROLS = "button, input, select, textarea, a[href], [tabindex]:not([tabindex='-1'])";

/** `rgb(…)` or `rgba(…)` as [r, g, b, a]. */
function parse(colour) {
  const m = /rgba?\(([^)]+)\)/.exec(colour);
  if (!m) return [0, 0, 0, 0];
  const parts = m[1].split(/[\s,/]+/).filter(Boolean).map(Number);
  return [parts[0], parts[1], parts[2], parts.length > 3 ? parts[3] : 1];
}

const over = (top, under) => {
  const a = top[3];
  return [0, 1, 2].map((i) => top[i] * a + under[i] * (1 - a)).concat(1);
};

function luminance([r, g, b]) {
  const lin = (v) => {
    const c = v / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

/** The contrast ratio of two opaque colours. */
export function contrast(a, b) {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

/** The colour behind `node`: its ancestors' backgrounds laid over each other. */
function groundOf(node) {
  const layers = [];
  for (let at = node; at && at.nodeType === 1; at = at.parentElement) {
    const bg = parse(getComputedStyle(at).backgroundColor);
    if (bg[3] > 0) layers.push(bg);
    if (bg[3] >= 1) break;
  }
  let ground = [0x12, 0x18, 0x26, 1];
  for (const layer of layers.reverse()) ground = over(layer, ground);
  return ground;
}

/** Whether `node` is, or sits in, something that does nothing at the moment. */
const dimmed = (node) => Boolean(node.closest?.(":disabled, [aria-disabled='true'], .is-off"));

const round = (x) => Math.round(x * 100) / 100;
const hex = (c) => `#${c.slice(0, 3).map((v) => Math.round(v).toString(16).padStart(2, "0")).join("")}`;

/** The roots that are showing: the open dialog when there is one, else the page. */
export function showing() {
  const dialogs = [...document.querySelectorAll("dialog[open]")];
  return dialogs.length ? dialogs[dialogs.length - 1] : document.getElementById("app");
}

/** The visible text nodes under `root`, each with its element. */
export function textNodes(root) {
  const out = [];
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const text = node.textContent.replace(/\s+/g, " ").trim();
    const parent = node.parentElement;
    if (!text || !parent || !shown(parent)) continue;
    if (parent.closest(".visually-hidden, option")) continue;
    if (parent.tagName === "OPTION" || parent.tagName === "SCRIPT" || parent.tagName === "STYLE") continue;
    // Something inside a closed part takes up no room.
    const box = parent.getBoundingClientRect();
    if (box.width === 0 || box.height === 0) continue;
    out.push({ text, parent });
  }
  return out;
}

/** Texts and control edges under `root` whose contrast is below the limits. */
export function contrastAudit(root = showing()) {
  const below = [];
  let texts = 0;
  let edges = 0;
  let lowestText = Infinity;
  let lowestEdge = Infinity;
  for (const { text, parent } of textNodes(root)) {
    if (dimmed(parent)) continue;
    const style = getComputedStyle(parent);
    const ground = groundOf(parent);
    let colour = over(parse(style.color), ground);
    // Opacity of an ancestor thins the text.
    for (let at = parent; at && at.nodeType === 1; at = at.parentElement) {
      const o = Number(getComputedStyle(at).opacity);
      if (o < 1) colour = over([colour[0], colour[1], colour[2], o], ground);
    }
    const ratio = contrast(colour, ground);
    texts += 1;
    lowestText = Math.min(lowestText, ratio);
    if (ratio < TEXT_LIMIT) below.push({ what: "text", text: text.slice(0, 40), ratio: round(ratio), colour: hex(colour), on: hex(ground) });
  }
  for (const control of root.querySelectorAll("button, input, select, textarea")) {
    if (!shown(control) && control.type !== "radio") continue;
    if (dimmed(control) || control.type === "range" || control.type === "hidden") continue;
    // A radio button drawn as a segment or a card: its label carries the edge.
    const drawn = control.type === "radio" && control.nextElementSibling?.tagName === "LABEL" ? control.nextElementSibling : control;
    if (!shown(drawn)) continue;
    const style = getComputedStyle(drawn);
    const outside = groundOf(drawn.parentElement);
    const border = parse(style.borderTopColor);
    const hasBorder = parseFloat(style.borderTopWidth) > 0 && border[3] > 0 && style.borderTopStyle !== "none";
    const fill = parse(style.backgroundColor);
    let edge = null;
    if (hasBorder) edge = over(border, outside);
    else if (fill[3] > 0) edge = over(fill, outside);
    // A control with neither an edge nor a fill is text alone, which the text rule covers.
    if (!edge) continue;
    let ratio = contrast(edge, outside);
    // A filled control is also set off by its fill.
    if (fill[3] > 0) ratio = Math.max(ratio, contrast(over(fill, outside), outside));
    edges += 1;
    lowestEdge = Math.min(lowestEdge, ratio);
    if (ratio < EDGE_LIMIT) {
      below.push({ what: "edge", control: control.dataset.role ?? control.id ?? control.tagName, ratio: round(ratio), colour: hex(edge), on: hex(outside) });
    }
  }
  return { below_limits: below, texts, edges, lowest_text: round(lowestText), lowest_edge: round(lowestEdge) };
}

/** Every string of the wording, however deep. */
function wordsOf(value, into = []) {
  if (typeof value === "string") into.push(value);
  else if (value && typeof value === "object") for (const inner of Object.values(value)) wordsOf(inner, into);
  return into;
}

const ALL_WORDS = wordsOf(WORDS);
const PLAIN = new Set(ALL_WORDS.map((w) => w.trim()));
const escape = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
const TEMPLATES = ALL_WORDS.filter((w) => /\{\w+\}/.test(w)).map(
  (w) => new RegExp(`^${w.split(/\{\w+\}/).map(escape).join("(.+?)")}$`, "s"),
);
const FORMAT_WORDS = new Set(wordsOf(WORDS.format));
const numberLike = (token) => /^[\d.,:;%×–\-+()/]+$/.test(token) || FORMAT_WORDS.has(token);

/**
 * The visible texts under `root` that are neither in the wording file (as they are or as a
 * filled-in template), nor written with numbers and the words of dates and lengths, nor in
 * `fromData` (labels, names and sentences that came from the backend).
 */
export function textAudit(root = showing(), fromData = []) {
  const data = new Set(fromData.filter((t) => typeof t === "string").map((t) => t.replace(/\s+/g, " ").trim()));
  const strange = [];
  for (const { text } of textNodes(root)) {
    if (PLAIN.has(text) || data.has(text)) continue;
    if (text.split(" ").every(numberLike)) continue;
    if (TEMPLATES.some((t) => t.test(text))) continue;
    strange.push(text.slice(0, 80));
  }
  return strange;
}

/** Visible texts under `root` that match `pattern`. */
export function textMatching(pattern, root = showing()) {
  return textNodes(root)
    .map(({ text }) => text)
    .filter((text) => pattern.test(text));
}

/** The name a screen reader would say for a control: its label, its text or its aria name. */
function nameOf(control) {
  const aria = control.getAttribute("aria-label");
  if (aria && aria.trim()) return aria.trim();
  const by = control.getAttribute("aria-labelledby");
  if (by) {
    const text = by
      .split(/\s+/)
      .map((id) => document.getElementById(id)?.textContent ?? "")
      .join(" ")
      .trim();
    if (text) return text;
  }
  if (control.labels?.length) return [...control.labels].map((l) => l.textContent).join(" ").trim();
  if (control.tagName === "BUTTON" || control.tagName === "A") return control.textContent.trim();
  return "";
}

/** The enabled controls that take up room under `root`. */
export function controlsOf(root = showing()) {
  return [...root.querySelectorAll(CONTROLS)].filter((c) => {
    if (c.disabled || c.getAttribute("aria-disabled") === "true") return false;
    if (c.type === "radio") return shown(c.nextElementSibling ?? c);
    return shown(c);
  });
}

export const controlsWithoutName = (root = showing()) =>
  controlsOf(root)
    .filter((c) => !nameOf(c))
    .map((c) => c.dataset.role ?? c.id ?? c.tagName);

const tag = (c) => c.dataset.role ?? c.id ?? `${c.tagName}:${c.textContent.trim().slice(0, 20)}`;

/**
 * Press Tab until the focus comes back to where it began (or `most` times) and say which
 * controls under `root` it never visited. Of a group of radio buttons Tab visits one.
 */
export async function tabAudit(root = showing(), most = 120) {
  const controls = controlsOf(root);
  const visited = new Set();
  let ringSeen = null;
  root.querySelector("h1, h2")?.focus();
  let first = null;
  for (let i = 0; i < most; i += 1) {
    // The key is pressed by the system and reaches the page a little later: on a slow
    // machine later than the wait in `press`. The focus read too early is still on the
    // control before, which ended the walk at its first step once. So the walk waits, a
    // second at most, until the focus has moved (it does not move when one control is all
    // there is).
    const before = document.activeElement;
    await press("tab");
    for (let waited = 0; document.activeElement === before && waited < 1000; waited += 20) await sleep(20);
    const active = document.activeElement;
    if (!active || active === document.body) continue;
    if (first === null) first = active;
    else if (active === first) break;
    visited.add(active);
    if (ringSeen === null) {
      const drawn = active.type === "radio" ? active.nextElementSibling ?? active : active;
      const style = getComputedStyle(drawn);
      const ring = parse(style.outlineColor);
      ringSeen = {
        style: style.outlineStyle,
        width: parseFloat(style.outlineWidth),
        contrast: round(contrast(over(ring, groundOf(drawn.parentElement)), groundOf(drawn.parentElement))),
      };
    }
  }
  const groups = new Set([...visited].filter((c) => c.type === "radio").map((c) => c.name));
  // Of a row of tabs Tab visits the chosen one; the arrow keys reach the others.
  const tabRows = new Set([...visited].filter((c) => c.getAttribute("role") === "tab").map((c) => c.parentElement));
  const missed = controls.filter(
    (c) => !visited.has(c) && !(c.type === "radio" && groups.has(c.name)) && !(c.getAttribute("role") === "tab" && tabRows.has(c.parentElement)),
  );
  return {
    controls: controls.length,
    visited: visited.size,
    missed: missed.map(tag),
    ring: ringSeen,
    ring_visible: Boolean(ringSeen && ringSeen.style === "solid" && ringSeen.width >= 2 && ringSeen.contrast >= 3),
  };
}

/** Elements with a transition or animation that takes time, under the whole page. */
export function motionAudit() {
  let transitions = 0;
  let animations = 0;
  const seconds = (list) => Math.max(0, ...list.split(",").map((t) => parseFloat(t) * (t.trim().endsWith("ms") ? 0.001 : 1)));
  for (const node of document.querySelectorAll("*")) {
    const style = getComputedStyle(node);
    if (seconds(style.transitionDuration) > 0) transitions += 1;
    if (style.animationName !== "none" && seconds(style.animationDuration) > 0) animations += 1;
    for (const pseudo of ["::before", "::after"]) {
      const p = getComputedStyle(node, pseudo);
      if (p.content !== "none" && seconds(p.transitionDuration) > 0) transitions += 1;
    }
  }
  return { transitions, animations };
}
