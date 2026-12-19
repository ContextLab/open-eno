// Checks of the shell: the totals the page adds up against the backend's, and (run last,
// when every screen exists) each screen reached and used by keyboard, with its contrast, its
// wording and its controls looked at.
import { AREA_ORDER, areaShares } from "../model/areas.js";
import { byStretch, tally } from "../model/tally.js";
import { app, openLink, sessionEnded } from "./drive.js";
import { expect, invoke, register } from "./run.js";

const KEYS = ["focused", "calm", "neither", "no_reading", "baseline", "unassigned", "no_index"];
const LABELS = ["focused", "calm", "neither", "no_reading", "baseline", "unassigned"];

register(
  "tally",
  async () => {
    const a = app();
    await a.ready;
    await a.saveUi({ kind: "focus", planned_s: null, music: false, brain_view: true });
    await a.saveSettings({ save_sessions: true, measure: "app" });
    await openLink("demo50");
    const started = await a.startSession();
    expect(started && started.saved, "the session was not started as a saved one", { started });
    await invoke("selftest_switch_task_at", { label: "Email", second: 100 });
    await invoke("selftest_switch_task_at", { label: "Reading", second: 180 });
    await sessionEnded(60000);
    const session = a.state.session;
    const lines = session.lines;
    const list = await invoke("list_sessions");
    const entry = list.sessions.find((s) => s.id === session.id);
    expect(entry, "the session is not in the Log", { id: session.id, ids: list.sessions.map((s) => s.id) });
    const info = {
      session_id: session.id,
      lines: lines.length,
      stretches: entry.stretches.map((s) => [s.label, s.start_s, s.end_s]),
      page_stretches: session.stretches,
    };
    for (const measure of ["app", "own"]) {
      const t = tally(lines, measure);
      const backend = session.seconds[measure];
      const parts = byStretch(lines, entry.stretches, measure);
      info[measure] = {
        ...t,
        backend,
        parts_sum_to_lines: LABELS.reduce((sum, key) => sum + t[key], 0) === lines.length,
        equals_backend_seconds: KEYS.every((key) => t[key] === backend[key]),
        by_stretch_equals_backend_stretches:
          parts.length === entry.stretches.length &&
          parts.every((part, i) => KEYS.every((key) => part[key] === entry.stretches[i].state[measure][key])),
        by_stretch: parts,
      };
    }
    const bySecond = new Map(lines.map((line) => [line.second, line]));
    const range = (from, to) => Array.from({ length: to - from + 1 }, (_, i) => from + i);
    info.own.no_index_covers_255_to_285 = range(255, 285).every((s) => bySecond.has(s) && bySecond.get(s).focus === null);
    info.own.no_index_seconds = lines.filter((l) => l.focus === null).map((l) => l.second);
    info.app_null_seconds_in_251_to_290 = range(251, 290).filter((s) => bySecond.has(s) && bySecond.get(s).app === null);
    info.baseline_closed_at_s = session.baseline.closed_at_s;
    info.scores = session.ended_summary.scores;
    info.longest_s = session.ended_summary.longest_s;
    info.links_drawn = lines
      .filter((l) => l.links)
      .map((l) => [l.second, l.links.drawn.theta.filter(Boolean).length, l.links.drawn.alpha.filter(Boolean).length, l.links.drawn.beta.filter(Boolean).length]);
    info.contact_classes = [...new Set(lines.map((l) => JSON.stringify(l.contact)))];
    info.area_order = AREA_ORDER;
    info.area_shares = {};
    for (const second of [60, 120, 200]) {
      const line = bySecond.get(second);
      info.area_shares[second] = Object.fromEntries(["theta", "alpha", "beta"].map((band) => [band, areaShares(line.areas, band)]));
    }
    // Where the labels fall, for the report.
    const runs = (measure, wanted) => {
      const out = [];
      for (const line of lines) {
        const label = measure === "own" ? (line.in_baseline ? "baseline" : line.state) : line.app_state;
        if (label !== wanted) continue;
        const last = out[out.length - 1];
        if (last && last[1] === line.second - 1) last[1] = line.second;
        else out.push([line.second, line.second]);
      }
      return out;
    };
    info.runs = {
      app: { focused: runs("app", "focused"), calm: runs("app", "calm"), no_reading: runs("app", "no_reading") },
      own: { focused: runs("own", "focused"), calm: runs("own", "calm"), no_reading: runs("own", "no_reading") },
    };
    return info;
  },
  120000,
);
