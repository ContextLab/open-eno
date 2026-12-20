// Whether what is on the screen fits the window: nothing scrolls, nothing is cut off by a
// box that hides its overflow, every control and every piece of text lies wholly inside the
// window (and inside the open dialog), no two controls lie over each other, and nothing is
// squeezed away. A text cut with an ellipsis fits only when it is a name a person typed
// (`data-typed`: a task label, a preset, a folder, a recording) and its title holds it whole;
// the app's own sentences, notes, errors and values must be shown whole.
import { shown } from "./drive.js";

const CONTROLS = 'button, a[href], input, select, textarea, [tabindex="0"], [role="tab"]';
// The least a control may measure either way (a native tick box is 13).
const MIN_CONTROL = 12;
const OWN_BOX = new Set(["INPUT", "SELECT", "TEXTAREA", "CANVAS", "svg", "OPTION"]);
const name = (node) =>
  node.dataset?.role ?? (node.id ? `#${node.id}` : `${node.tagName.toLowerCase()}.${String(node.className?.baseVal ?? node.className).split(" ")[0]}`);

/** The thing inside `node` that reaches farthest to the right or down: what is cut. */
function farthest(node, edge) {
  let far = null;
  let most = -Infinity;
  for (const inner of node.querySelectorAll("*")) {
    const box = inner.getBoundingClientRect();
    if (box.width === 0 && box.height === 0) continue;
    if (box[edge] > most) {
      most = box[edge];
      far = inner;
    }
  }
  return far ? `${name(far)} "${far.textContent.trim().slice(0, 20)}"` : "nothing";
}

/** Whether `node` is, or lies in, a box of one pixel that is there for a screen reader only. */
function forReaderOnly(node) {
  for (let at = node; at && at !== document.body; at = at.parentElement) {
    if (at.classList.contains("visually-hidden")) return true;
    if (at.clientWidth <= 1 && at.clientHeight <= 1 && getComputedStyle(at).overflow !== "visible" && getComputedStyle(at).position === "absolute") return true;
  }
  return false;
}

/** The part of the page a person can reach now: the open dialog, or the whole page. */
export function scope() {
  const open = [...document.querySelectorAll("dialog[open]")];
  return open.length ? open[open.length - 1] : document.body;
}

/**
 * What does not fit, as a list of sentences (empty when everything fits), and the number of
 * labels cut with an ellipsis that carry their whole text as a title.
 */
export function fits() {
  const wrong = [];
  let ellipsis = 0;
  const doc = document.documentElement;
  if (doc.scrollHeight > doc.clientHeight + 1) wrong.push(`document: ${doc.scrollHeight} high in ${doc.clientHeight}`);
  if (doc.scrollWidth > doc.clientWidth + 1) wrong.push(`document: ${doc.scrollWidth} wide in ${doc.clientWidth}`);
  if (doc.clientWidth < innerWidth) wrong.push(`a scroll bar takes ${innerWidth - doc.clientWidth} of the window's width`);
  const root = scope();
  for (const node of [root, ...root.querySelectorAll("*")]) {
    if (OWN_BOX.has(node.tagName) || !shown(node)) continue;
    const style = getComputedStyle(node);
    if (style.display === "inline" || style.display === "contents") continue;
    // A label for a screen reader only is a box of one pixel by intent.
    if (forReaderOnly(node)) continue;
    // A box squeezed to nothing that hides what it holds.
    if (node.clientHeight <= 1 && node.clientWidth > 8 && style.overflowY !== "visible" && node.scrollHeight > 4 && node.textContent.trim()) {
      wrong.push(`${name(node)}: squeezed to ${node.clientHeight} high, holding ${node.scrollHeight}`);
      continue;
    }
    if (node.clientWidth <= 1 && node.clientHeight <= 1) continue;
    const cutWide = style.overflowX !== "visible" && node.scrollWidth > node.clientWidth + 1;
    const cutHigh = style.overflowY !== "visible" && node.scrollHeight > node.clientHeight + 1;
    if (cutWide && !cutHigh && style.textOverflow === "ellipsis" && node.title && node.title === node.textContent.trim() && node.closest("[data-typed]")) {
      ellipsis += 1;
      continue;
    }
    if (cutWide) wrong.push(`${name(node)}: ${node.scrollWidth} wide in ${node.clientWidth} (overflow ${style.overflowX}); farthest: ${farthest(node, "right")}`);
    if (cutHigh) wrong.push(`${name(node)}: ${node.scrollHeight} high in ${node.clientHeight} (overflow ${style.overflowY}); farthest: ${farthest(node, "bottom")}`);
  }
  for (const node of root.querySelectorAll(CONTROLS)) {
    if (!shown(node) || node.disabled && node.tagName === "OPTION") continue;
    const box = node.getBoundingClientRect();
    if (box.width === 0 && box.height === 0) continue;
    if (box.left < -0.5 || box.top < -0.5 || box.right > innerWidth + 0.5 || box.bottom > innerHeight + 0.5) {
      wrong.push(`${name(node)} (${node.textContent.trim().slice(0, 24) || node.tagName.toLowerCase()}): box ${Math.round(box.left)},${Math.round(box.top)} to ${Math.round(box.right)},${Math.round(box.bottom)} outside ${innerWidth}x${innerHeight}`);
    }
  }
  // Every piece of text: inside the window and inside the open dialog, and not squeezed.
  const frame = root === document.body ? null : root.getBoundingClientRect();
  const range = document.createRange();
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const said = new Set();
  for (let text = walker.nextNode(); text; text = walker.nextNode()) {
    const holder = text.parentElement;
    if (!text.nodeValue.trim() || !holder || !shown(holder)) continue;
    if (holder.closest("select, option, [data-typed], canvas, svg, script, style") || forReaderOnly(holder)) continue;
    range.selectNodeContents(text);
    for (const box of range.getClientRects()) {
      if (box.width === 0 && box.height === 0) continue;
      const out = box.left < -0.5 || box.top < -0.5 || box.right > innerWidth + 0.5 || box.bottom > innerHeight + 0.5;
      const outOfDialog = frame && (box.left < frame.left - 0.5 || box.top < frame.top - 0.5 || box.right > frame.right + 0.5 || box.bottom > frame.bottom + 0.5);
      const key = `${name(holder)} "${text.nodeValue.trim().slice(0, 24)}"`;
      if ((out || outOfDialog) && !said.has(key)) {
        said.add(key);
        wrong.push(`text ${key}: ${Math.round(box.left)},${Math.round(box.top)} to ${Math.round(box.right)},${Math.round(box.bottom)} outside the ${out ? `window of ${innerWidth} by ${innerHeight}` : "dialog"}`);
      }
    }
  }
  // Controls: none too small to see or press, no two over each other.
  const controls = [...root.querySelectorAll(CONTROLS)].filter((node) => shown(node) && node.tagName !== "OPTION" && !forReaderOnly(node));
  const boxes = controls.map((node) => node.getBoundingClientRect());
  controls.forEach((node, i) => {
    const box = boxes[i];
    if (box.width === 0 && box.height === 0) return;
    if (box.width < MIN_CONTROL || box.height < MIN_CONTROL) wrong.push(`${name(node)}: only ${Math.round(box.width)} by ${Math.round(box.height)}`);
    for (let j = i + 1; j < controls.length; j += 1) {
      const other = boxes[j];
      if (node.contains(controls[j]) || controls[j].contains(node)) continue;
      // A 3D view is a surface: its labels and its reset button are laid over it by intent.
      if (node.tagName === "CANVAS" || controls[j].tagName === "CANVAS") continue;
      const wide = Math.min(box.right, other.right) - Math.max(box.left, other.left);
      const high = Math.min(box.bottom, other.bottom) - Math.max(box.top, other.top);
      if (wide > 1 && high > 1) wrong.push(`${name(node)} and ${name(controls[j])} lie over each other by ${Math.round(wide)} by ${Math.round(high)}`);
    }
  });
  return { wrong, ellipsis };
}
