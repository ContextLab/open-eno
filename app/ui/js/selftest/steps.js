// Steps several groups of checks share: getting to a Start screen that is ready to start a
// session of a given kind on one of the scenario's sources.
import { app, el, has, openLink, until } from "./drive.js";

/** Settings and choices stored, the source opened, the Start screen shown and ready. */
export async function prepareSession({ source, kind = "focus", measure = "app", save = true, music = false, brain = true }) {
  const a = app();
  await a.ready;
  // A check before this one may have failed with its session still running.
  if (a.state.session?.live) await a.endSession().catch(() => {});
  await until(() => a.sound.status() === "off", 8000, "the sound of the session before to stop").catch(() => {});
  await a.saveSettings({ measure, save_sessions: save });
  await a.saveUi({ kind, planned_s: null, music, brain_view: brain, volume: 0, muted: false, task_labels: [] });
  await openLink(source);
  a.go("start");
  await until(() => has("start-session") && !el("start-session").disabled, 10000, "Start with a source");
}
