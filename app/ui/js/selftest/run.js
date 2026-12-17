// The self-test runner. Checks register themselves; run() calls each in turn, catches what it
// throws, and hands every result to the backend in one report, which ends the app.
//
// register(name, fn): fn is async and returns an object of what it measured; it throws to fail.

const checks = [];
const consoleLines = [];

window.addEventListener("error", (e) => consoleLines.push(`error: ${e.message} (${e.filename}:${e.lineno})`));
window.addEventListener("unhandledrejection", (e) => consoleLines.push(`unhandled rejection: ${e.reason}`));

export const invoke = (name, args) => window.__TAURI__.core.invoke(name, args);
export const listen = (name, fn) => window.__TAURI__.event.listen(name, fn);
export const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

export function register(name, fn) {
  checks.push({ name, fn });
}

/** Fail the check this is called from unless `condition` holds. */
export function expect(condition, message, info) {
  if (!condition) {
    const error = new Error(message);
    error.info = info;
    throw error;
  }
}

export async function run() {
  const results = [];
  const status = document.getElementById("status");
  for (const { name, fn } of checks) {
    if (status) status.textContent = `Running ${name}.`;
    try {
      results.push({ name, pass: true, info: (await fn()) ?? {} });
    } catch (error) {
      results.push({ name, pass: false, info: { error: String(error.message ?? error), ...(error.info ?? {}) } });
    }
  }
  if (status) status.textContent = "Done.";
  await invoke("selftest_report", { results, console: consoleLines, userAgent: navigator.userAgent });
}
