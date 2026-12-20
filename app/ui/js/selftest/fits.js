// Whether what is on the screen fits the window: nothing scrolls, nothing is cut off by a
// box that hides its overflow, and every control lies wholly inside the window.
import { shown } from "./drive.js";

const CONTROLS = 'button, a[href], input, select, textarea, [tabindex="0"], [role="tab"]';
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
    if (node.clientWidth <= 1 && node.clientHeight <= 1) continue;
    const cutWide = style.overflowX !== "visible" && node.scrollWidth > node.clientWidth + 1;
    const cutHigh = style.overflowY !== "visible" && node.scrollHeight > node.clientHeight + 1;
    if (cutWide && !cutHigh && style.textOverflow === "ellipsis" && node.title && node.title === node.textContent.trim()) {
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
  return { wrong, ellipsis };
}
