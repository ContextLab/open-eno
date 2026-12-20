// What the screens' checks use to drive the page as a person would: finding elements by
// their `data-role`, real key presses and pictures from the backend, and waiting.
import { invoke, sleep } from "./run.js";

let mounted = null;
/** The app the page mounted, for the checks. */
export const app = () => mounted;
export const setApp = (next) => (mounted = next);

/** Every element with that role that is in the page. */
export const all = (role, root = document) => [...root.querySelectorAll(`[data-role="${role}"]`)];

/** The one element with `data-role="<role>"`; fails if there is none or several. */
export function el(role, root = document) {
  const found = all(role, root);
  if (found.length !== 1) throw new Error(`${found.length} elements have the role ${role}`);
  return found[0];
}

export const has = (role, root = document) => all(role, root).length > 0;
export const text = (role, root = document) => el(role, root).textContent.trim();

/** Whether an element takes up room on the page. */
export const shown = (node) => node.getClientRects().length > 0 && getComputedStyle(node).visibility !== "hidden";

export function click(role, root = document) {
  const node = el(role, root);
  if (node.disabled) throw new Error(`${role} is disabled`);
  node.click();
  return node;
}

/**
 * What `read()` gives on every page of the list paged by `pager` (its role), first page to
 * last, by pressing its own buttons; the list is left on its first page. With one page, or
 * no pager, it is `read()` once.
 */
export function everyPage(pager, read) {
  const prev = document.querySelector(`[data-role="${pager}-prev"]`);
  const next = document.querySelector(`[data-role="${pager}-next"]`);
  if (!prev || !next || next.parentElement.hidden) return [...read()];
  while (!prev.disabled) prev.click();
  const out = [...read()];
  while (!next.disabled) {
    next.click();
    out.push(...read());
  }
  while (!prev.disabled) prev.click();
  return out;
}

/** Have the backend press a real key in the app's window; with `role`, on that element. */
export async function press(key, role, count = 1) {
  if (role) el(role).focus();
  await invoke("selftest_key", { key, count });
  await sleep(60 + 25 * count);
}

/** Press Tab until the element with `role` has the focus; false when it never gets it. */
export async function tabTo(role, most = 80) {
  for (let i = 0; i < most; i += 1) {
    if (document.activeElement?.dataset?.role === role) return true;
    await press("tab");
  }
  return document.activeElement?.dataset?.role === role;
}

/** Put `value` into a text field the way typing does: the field's value, then its events. */
export function type(role, value) {
  const node = el(role);
  node.focus();
  const setter = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(node), "value").set;
  setter.call(node, value);
  node.dispatchEvent(new Event("input", { bubbles: true }));
  return node;
}

/** Wait until `fn()` gives something truthy, looking every 25 ms; fails after `ms`. */
export async function until(fn, ms = 10000, what = "the awaited state") {
  const end = performance.now() + ms;
  for (;;) {
    const value = await fn();
    if (value) return value;
    if (performance.now() > end) throw new Error(`${what} did not come within ${ms / 1000} s`);
    await sleep(25);
  }
}

/** Two animation frames, or 500 ms when the window gets none (hidden or covered). */
export const settle = () =>
  Promise.race([new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))), sleep(500)]);

/** A picture of the visible web view saved as `<name>.png`; `region` is an element. */
export async function snap(name, region, { viewport = false } = {}) {
  await settle();
  await sleep(120);
  let part = null;
  if (region) {
    const box = region.getBoundingClientRect();
    part = [box.left / innerWidth, box.top / innerHeight, box.width / innerWidth, box.height / innerHeight];
  }
  // `viewport`: a picture of what the page lays out in and no more.
  const answer = await invoke("selftest_snapshot", { name, region: part, viewport: viewport ? [innerWidth, innerHeight] : null });
  return { ...answer, device_pixel_ratio: devicePixelRatio };
}

/** Give the window an inner size in points and wait for the page to follow. */
/**
 * Where the window is and the room the screen has for windows, as the backend sees them, with
 * the page's own size: a display too small for the window that was asked for is known by it.
 */
export const room = async () => ({ ...(await invoke("selftest_room")), inner: [innerWidth, innerHeight] });

export async function size(width, height) {
  await invoke("selftest_resize", { width, height });
  await until(() => innerWidth === width && innerHeight === height, 3000, `the size ${width} by ${height}`).catch(() => {});
  await settle();
  await sleep(150);
}

/**
 * Give the page itself this size: the window is made larger by whatever the system keeps
 * of it (a title bar took 32 points of the height on one system).
 */
export async function viewportSize(width, height) {
  await invoke("selftest_resize", { width, height });
  await until(() => innerWidth === width, 3000, `the width ${width}`).catch(() => {});
  await settle();
  await sleep(150);
  if (innerHeight !== height || innerWidth !== width) {
    await invoke("selftest_resize", { width: width + (width - innerWidth), height: height + (height - innerHeight) });
    await until(() => innerWidth === width && innerHeight === height, 3000, `a page of ${width} by ${height}`).catch(() => {});
  }
  await settle();
  await sleep(150);
}

/** A usable WebGL context exists in this web view (one runner hands over a lost one). */
export function webglWorks() {
  const probe = document.createElement("canvas");
  const gl = probe.getContext("webgl2") ?? probe.getContext("webgl");
  return gl !== null && !gl.isContextLost() && gl.getShaderPrecisionFormat(gl.VERTEX_SHADER, gl.HIGH_FLOAT) !== null;
}

let replayWhich = "demo";
/** Which of the scenario's recordings the next "Open a recording" opens. */
export const setReplay = (which) => (replayWhich = which);

/**
 * The commands that show a system panel, replaced for the run: the backend's self-test
 * commands do what the real ones do once a person has chosen, with a recording the scenario
 * names and a file in the run's own folder.
 */
export const ROUTES = {
  open_replay: ({ speed }) => invoke("selftest_open_replay", { which: replayWhich, speed }),
  export_csv: () => invoke("selftest_export_csv", { name: "open-eno-work-log.csv" }),
};

/** Open one of the scenario's sources as the link (a session on it may be saved). */
export async function openLink(which) {
  const info = await invoke("selftest_source", { which });
  await app().refresh();
  return info;
}

/** Wait until the running session has ended and its summary has arrived. */
export const sessionEnded = (ms = 120000) =>
  until(() => app().state.session && !app().state.session.live && app().state.session.ended_summary, ms, "the end of the session");

/** Wait until the session has the line of `second`. */
export const untilSecond = (second, ms = 120000) =>
  until(() => (app().state.session?.second ?? 0) >= second, ms, `second ${second}`);
