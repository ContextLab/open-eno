// The self-test runner. Checks register themselves; run() calls each in turn, catches what it
// throws, and hands every result to the backend in one report, which ends the app.
//
// register(name, fn, limitMs): fn is async and returns an object of what it measured; it throws
// to fail. A check still running after limitMs has failed.

/** Longest one check may take unless it asks for more. */
const CHECK_LIMIT_MS = 20000;

const checks = [];
const consoleLines = [];

window.addEventListener("error", (e) => consoleLines.push(`error: ${e.message} (${e.filename}:${e.lineno})`));
window.addEventListener("unhandledrejection", (e) => consoleLines.push(`unhandled rejection: ${e.reason}`));

export const invoke = (name, args) => window.__TAURI__.core.invoke(name, args);
export const listen = (name, fn) => window.__TAURI__.event.listen(name, fn);
export const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

export function register(name, fn, limitMs = CHECK_LIMIT_MS) {
  checks.push({ name, fn, limitMs });
}

/** Fail the check this is called from unless `condition` holds. */
export function expect(condition, message, info) {
  if (!condition) {
    const error = new Error(message);
    error.info = info;
    throw error;
  }
}

function limited(promise, ms) {
  let timer;
  const late = new Promise((_, fail) => {
    timer = setTimeout(() => fail(new Error(`not finished after ${ms / 1000} s`)), ms);
  });
  return Promise.race([promise, late]).finally(() => clearTimeout(timer));
}

/** How the page stood when a check ran: a hidden or unfocused window changes what timers do. */
const standing = () => ({ visibility: document.visibilityState, focused: document.hasFocus() });

const loadFailures = [];

/** A module of checks that could not be loaded: reported as a failed check. */
export function noteLoadFailure(module, error) {
  loadFailures.push({ name: `load ${module}`, pass: false, info: { error: String(error?.message ?? error) } });
}

/** Run the registered checks, or of them only those `only` names (a Set). */
export async function run(only = null) {
  const results = [...loadFailures];
  if (only) {
    const known = new Set(checks.map((check) => check.name));
    for (const name of only) if (!known.has(name)) results.push({ name: `no check named ${name}`, pass: false, info: {} });
    checks.splice(0, checks.length, ...checks.filter((check) => only.has(check.name)));
  }
  const status = document.getElementById("status");
  const progress = (running) =>
    invoke("selftest_progress", { results, console: consoleLines, running }).catch(() => {});
  for (const { name, fn, limitMs } of checks) {
    if (status) status.textContent = `Running ${name}.`;
    await progress(name);
    const before = standing();
    const started = performance.now();
    let entry;
    try {
      entry = { name, pass: true, info: (await limited(fn(), limitMs)) ?? {} };
    } catch (error) {
      entry = { name, pass: false, info: { error: String(error.message ?? error), ...(error.info ?? {}) } };
    }
    entry.info.page = { before, after: standing(), took_ms: Math.round(performance.now() - started) };
    results.push(entry);
  }
  if (status) status.textContent = "Done.";
  await progress(null);
  await invoke("selftest_report", { results, console: consoleLines, userAgent: navigator.userAgent });
}
