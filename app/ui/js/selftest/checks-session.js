// Session checks: the page drives the session commands as a screen would and reports what
// it received. The backend plays recordings as the link; the scenario file names them.
//
// One check is registered, named after the scenario's `name`:
// session, order, replay, crash, quit, failed_start or log.

import { expect, invoke, listen, register } from "./run.js";

const scenario = await invoke("selftest_scenario");
const EVENTS = ["link", "contact", "trace", "metrics", "session"];
/** Longest one of these checks may take. */
const LIMIT_MS = 60000;

/** The text a command was refused with, or null when it was not refused. */
async function refusal(name, args) {
  try {
    await invoke(name, args);
    return null;
  } catch (error) {
    return String(error);
  }
}

/** Listen to the five events and keep what a test asks about. */
async function watch() {
  const seen = {
    counts: Object.fromEntries(EVENTS.map((name) => [name, 0])),
    links: [],
    phases: [],
    seconds: [],
    contactsBefore: [],
    contacts: [],
    metricsBeforeStart: false,
    lastSession: null,
    asked: false,
    onSecond: null,
    errors: [],
  };
  let ended;
  seen.ended = new Promise((done) => (ended = done));
  let previewed;
  seen.previewed = new Promise((done) => (previewed = done));
  const handlers = {
    link: (p) => seen.links.push({ state: p.state, part: p.part, reason: p.reason, source: p.source }),
    contact: (p) => {
      if (seen.asked) {
        seen.contacts.push(p);
      } else {
        seen.contactsBefore.push(p);
        if (seen.contactsBefore.length === 3) previewed();
      }
    },
    trace: () => {},
    metrics: (p) => {
      if (!seen.asked) seen.metricsBeforeStart = true;
      seen.seconds.push(p.second);
      if (seen.onSecond) seen.onSecond(p.second);
    },
    session: (p) => {
      if (seen.phases[seen.phases.length - 1] !== p.phase) seen.phases.push(p.phase);
      seen.lastSession = p;
      if (p.phase === "ended") ended();
    },
  };
  for (const name of EVENTS) {
    await listen(name, (event) => {
      seen.counts[name] += 1;
      handlers[name](event.payload);
    });
  }
  return seen;
}

// The backend reads the recordings to play from the scenario file itself: the page names
// no path.
const source = () => invoke("selftest_source");

async function session() {
  const seen = await watch();
  const opened = await source();
  await seen.previewed;
  if (scenario.switch_at) {
    seen.onSecond = (second) => {
      if (second === scenario.switch_at + 10) {
        invoke("add_marker", { text: "door" }).catch((e) => seen.errors.push(`add_marker: ${e}`));
      }
    };
  }
  seen.asked = true;
  const started = await invoke("start_session", { args: scenario.args });
  if (scenario.switch_at) {
    // The backend makes the switch when the session reaches that second, so the stretch
    // begins where the session is and not where a call from the page happens to arrive.
    await invoke("selftest_switch_task_at", { label: "read", second: scenario.switch_at });
  }
  await seen.ended;
  const list = await invoke("list_sessions");
  const detail = list.sessions.length ? await invoke("read_session", { id: list.sessions[0].id }) : null;
  const csv = await invoke("selftest_export_csv", { name: "open-eno-work-log.csv" });
  expect(seen.errors.length === 0, "a command during the session was refused", { errors: seen.errors });
  return {
    opened,
    started,
    contacts_before: seen.contactsBefore,
    metrics_before_start: seen.metricsBeforeStart,
    seconds: seen.seconds,
    counts: seen.counts,
    links: seen.links,
    phases: seen.phases,
    last_session: seen.lastSession,
    contacts: seen.contacts,
    visibility: document.visibilityState,
    list,
    detail_seconds: detail ? detail.entry.seconds : null,
    detail_lines: detail ? detail.metrics.length : null,
    csv: { file_name: csv.file_name, rows: csv.rows },
  };
}

async function order() {
  const info = {};
  info.start_without_source = await refusal("start_session", { args: scenario.args });
  info.end_without_session = await refusal("end_session");
  info.switch_without_session = await refusal("switch_task", { label: "x" });
  info.marker_without_session = await refusal("add_marker", { text: "x" });
  // Settings: the page may change them, but not where sessions are saved.
  const loaded = await invoke("load_settings");
  info.loaded = loaded;
  const saved = await invoke("save_settings", { settings: { ...loaded, baseline_s: 90 } });
  info.saved_baseline_s = saved.baseline_s;
  info.sessions_dir_from_page = await refusal("save_settings", {
    settings: { ...saved, sessions_dir: scenario.elsewhere },
  });
  info.bad_baseline = await refusal("save_settings", { settings: { ...saved, baseline_s: 5 } });
  info.after = await invoke("load_settings");
  await source();
  const started = await invoke("start_session", { args: scenario.args });
  info.started = started;
  info.second_start = await refusal("start_session", { args: scenario.args });
  info.source_while_running = await refusal("selftest_source");
  info.replay_while_running = await refusal("selftest_open_replay");
  info.long_marker = await refusal("add_marker", { text: "x".repeat(61) });
  info.marker_with_a_line_break = await refusal("add_marker", { text: "a\nb" });
  const first = await invoke("end_session");
  const second = await invoke("end_session");
  info.ended_by = first.ended_by;
  info.end_twice_same = JSON.stringify(first) === JSON.stringify(second);
  info.switch_after_end = await refusal("switch_task", { label: "x" });
  info.read_bad_id = await refusal("read_session", { id: "../x" });
  info.read_absolute_id = await refusal("read_session", { id: scenario.elsewhere });
  info.reveal_bad_id = await refusal("reveal", { id: "../x" });
  info.reveal_absolute_id = await refusal("reveal", { id: scenario.elsewhere });
  info.reveal_nobody = await refusal("reveal", { id: "nobody" });
  info.reveal_a_link = await refusal("reveal", { id: "a-link" });
  // The self-test's own CSV goes into the run folder under a plain name and nowhere else.
  info.csv_names = {};
  for (const name of scenario.bad_csv_names) {
    info.csv_names[name] = await refusal("selftest_export_csv", { name });
  }
  const csv = await invoke("selftest_export_csv", { name: "log.csv" });
  info.csv = { file_name: csv.file_name, rows: csv.rows };
  return info;
}

async function replay() {
  const seen = await watch();
  const opened = await invoke("selftest_open_replay");
  seen.asked = true;
  const started = await invoke("start_session", { args: scenario.args });
  if (scenario.switch_at) {
    // The backend makes the switch when the session reaches that second, so the stretch
    // begins where the session is and not where a call from the page happens to arrive.
    await invoke("selftest_switch_task_at", { label: "read", second: scenario.switch_at });
  }
  await seen.ended;
  const list = await invoke("list_sessions");
  return {
    replay: opened,
    saved: started.saved,
    folder_name: started.folder_name,
    seconds: seen.seconds,
    links: seen.links,
    last_session: seen.lastSession,
    list,
  };
}

async function crash() {
  await source();
  await invoke("start_session", { args: scenario.args });
  // Never reports: the test ends the app from outside while the session runs.
  await new Promise(() => {});
}

async function quit() {
  const seen = await watch();
  await source();
  if (scenario.quit_at === 0) {
    // The quit is asked for while the start is still under way.
    const starting = invoke("start_session", { args: scenario.args }).catch(() => {});
    invoke("selftest_quit", { how: scenario.how });
    await starting;
    await new Promise(() => {});
  }
  seen.onSecond = (second) => {
    if (second === scenario.quit_at) invoke("selftest_quit", { how: scenario.how });
  };
  await invoke("start_session", { args: scenario.args });
  // Never reports: the app quits while the session runs.
  await new Promise(() => {});
}

async function failed_start() {
  const seen = await watch();
  await source();
  await seen.previewed;
  const refused = await refusal("start_session", { args: { ...scenario.args, planned_s: 0 } });
  // The recording is shown again as before the start was asked for.
  const before = seen.counts.contact;
  await new Promise((done) => setTimeout(done, 1500));
  const after = seen.counts.contact;
  const started = await invoke("start_session", { args: scenario.args });
  await seen.ended;
  return { refused, contact_before: before, contact_after: after, saved: started.saved, links: seen.links };
}

async function log() {
  const list = await invoke("list_sessions");
  const detail = list.sessions.length ? await invoke("read_session", { id: list.sessions[0].id }) : null;
  return { list, detail };
}

const checks = { session, order, replay, crash, quit, failed_start, log };
expect(scenario.name in checks, `no scenario named ${scenario.name}`);
register(scenario.name, checks[scenario.name], LIMIT_MS);
