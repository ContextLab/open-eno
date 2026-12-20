// The app: the shared state, the events of the backend, and the switch between screens.
//
// Screens draw from `state` and call the functions here. The page can miss events (a hidden
// page may be held back whole), so nothing here assumes it saw every one: on load and each
// time the page becomes visible again the backend is asked where things stand.
import { call as backendCall, on, setRoutes } from "./backend.js";
import { createFrame } from "./screens/frame.js";
import { createSound } from "./sound/sound.js";
import { defaultsFor, normalise } from "./sound/settings.js";
import { parseSaved } from "./sound/presets.js";
import { DIALOGS, SCREENS } from "./screens/index.js";
import { WORDS } from "./wording.js";

/** What `Settings.ui` holds when the settings file has none of it. */
const UI_DEFAULTS = {
  kind: "focus",
  planned_s: 1500,
  music: true,
  brain_view: true,
  volume: 0.4,
  muted: false,
  sound: {},
  sound_presets: [],
  task_labels: [],
  replay_speed: 1,
  band: "alpha",
  show_links: true,
};

const KINDS = ["focus", "meditation", "record_only"];
const LENGTHS = [900, 1500, 2700, null];
const SPEEDS = [1, 4, 16];

/** `ui` as the screens can use it: every key there, each of a usable kind. */
function repairUi(ui) {
  const from = ui !== null && typeof ui === "object" ? ui : {};
  const out = { ...UI_DEFAULTS, ...from };
  if (!KINDS.includes(out.kind)) out.kind = UI_DEFAULTS.kind;
  if (!LENGTHS.includes(out.planned_s)) out.planned_s = UI_DEFAULTS.planned_s;
  if (!SPEEDS.includes(out.replay_speed)) out.replay_speed = 1;
  for (const flag of ["music", "brain_view", "muted", "show_links"]) out[flag] = Boolean(out[flag]);
  if (typeof out.volume !== "number" || !(out.volume >= 0 && out.volume <= 1)) out.volume = UI_DEFAULTS.volume;
  if (!["theta", "alpha", "beta"].includes(out.band)) out.band = "alpha";
  out.task_labels = (Array.isArray(out.task_labels) ? out.task_labels : [])
    .filter((label) => typeof label === "string" && label.trim().length > 0 && [...label].length <= 60)
    .slice(0, 12);
  out.sound = out.sound !== null && typeof out.sound === "object" ? out.sound : {};
  out.sound_presets = parseSaved(JSON.stringify(Array.isArray(out.sound_presets) ? out.sound_presets : []));
  return out;
}

/** A self-test page says so on its root element; the app's own page does not. */
const SELFTEST = document.documentElement.hasAttribute("data-selftest");

/**
 * Mount the app in `root`. `still` true stops everything that moves on its own; left out, it
 * follows the system's reduced-motion setting. `routes` replaces single backend commands (see
 * backend.js).
 */
export function mountApp(root, { still, routes, screens = SCREENS, dialogs = DIALOGS } = {}) {
  setRoutes(routes);
  const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
  // true: held still; false: moving whatever the system asks (a self-test page only); null: as
  // the system asks.
  let forcedStill = still === true ? true : null;
  const listeners = new Set();
  const stops = [];
  let frame = createFrame(root);
  let current = null;
  let currentName = null;
  let openDialogs = [];
  let disposed = false;
  let starting = false;
  let ending = null;
  let saving = Promise.resolve();
  let refreshing = null;

  const state = {
    still: forcedStill ?? motion.matches,
    settings: null,
    ui: { ...UI_DEFAULTS },
    source: null,
    link: null,
    contact: null,
    session: null,
    /** The newest trace points, for the small signal strips: `{ first_sample, samples_per_point, points }`. */
    trace: null,
  };

  const notify = (topic, detail) => {
    for (const fn of [...listeners]) {
      try {
        fn(topic, detail);
      } catch (error) {
        console.error(error);
      }
    }
  };

  const applyStill = () => {
    state.still = forcedStill ?? motion.matches;
    root.dataset.still = String(state.still);
    document.documentElement.dataset.still = String(state.still);
    notify("still");
  };
  const onMotion = () => applyStill();
  motion.addEventListener("change", onMotion);
  stops.push(() => motion.removeEventListener("change", onMotion));
  root.dataset.still = String(state.still);
  document.documentElement.dataset.still = String(state.still);

  const sound = createSound();

  /** Call a command; a refusal is shown in the alert line and thrown on. */
  async function call(command, args) {
    try {
      return await backendCall(command, args);
    } catch (error) {
      const sentence = typeof error === "string" ? error : String(error?.message ?? error);
      frame.alert(sentence);
      throw error;
    }
  }

  function setSettings(settings) {
    state.settings = settings;
    state.ui = repairUi(settings.ui);
    notify("settings");
  }

  /** Store a change of the settings; changes are stored one after the other. */
  function saveSettings(patch) {
    if (!state.settings) return Promise.resolve();
    // Shown at once; the stored answer replaces it.
    state.settings = { ...state.settings, ...patch };
    if (patch.ui) state.ui = repairUi(state.settings.ui);
    notify("settings");
    saving = saving
      .catch(() => {})
      .then(() => call("save_settings", { settings: state.settings }))
      .then((stored) => {
        // The folder is the backend's to say; everything else is as the page has it now.
        state.settings = { ...state.settings, sessions_dir: stored.sessions_dir };
        return stored;
      });
    return saving.catch(() => {});
  }

  const saveUi = (patch) => saveSettings({ ui: { ...state.ui, ...patch } });

  /**
   * A choice that changes many times a second while a slider is dragged: shown and used at
   * once, and stored once, a little after the last change.
   */
  let storeSoon = 0;
  function keepUi(patch) {
    if (!state.settings) return;
    state.settings = { ...state.settings, ui: { ...state.ui, ...patch } };
    state.ui = repairUi(state.settings.ui);
    notify("settings");
    clearTimeout(storeSoon);
    storeSoon = setTimeout(() => {
      storeSoon = 0;
      saveSettings({});
    }, 300);
  }

  /** The sound settings of a session kind: the stored ones, repaired, or the kind's defaults. */
  const soundSettings = (kind) => normalise(state.ui.sound?.[kind] ?? defaultsFor(kind), kind);

  // --- the session -----------------------------------------------------------------------

  /** The change of playback speed that was asked for last; a session waits for it. */
  let speedChange = Promise.resolve();

  /** Resolves when the sound of the last session has stopped. */
  let soundStopping = Promise.resolve();

  function newSession(started, args) {
    state.session = {
      id: started.id,
      kind: args.kind,
      planned_s: args.planned_s ?? null,
      measure: started.measure,
      numbers: started.numbers,
      saved: started.saved,
      folder_name: started.folder_name,
      baseline_s: started.baseline_s,
      music: false,
      live: true,
      lines: [],
      /** Seconds the page knows it has no line of, as `[from, to]` runs. */
      missed: [],
      stretches: [{ label: args.task ?? null, start_s: 0 }],
      markers: [],
      phase: "baseline",
      second: 0,
      task: args.task ?? null,
      task_s: 0,
      baseline: { setting_s: started.baseline_s, readings_s: 0, needed: 45, closed_at_s: null },
      /** The session second at which the open baseline began (after a long gap, not 0). */
      baseline_from_s: 0,
      /** The backend's counts by label, and the session second they were counted up to. */
      seconds: null,
      seconds_at: 0,
      /** True for a session the page did not start itself: it was running when the page loaded. */
      joined: false,
      save_error: null,
      note: null,
      ended_by: null,
      ended_summary: null,
    };
  }

  /**
   * What arrived between asking for a session and the answer: the first lines of a fast
   * source can come before `start_session` answers. They are taken once the session is made.
   */
  let early = [];

  function takeLine(line) {
    const s = state.session;
    if (starting && !(s && s.live)) {
      early.push(["line", line]);
      return;
    }
    if (!s || !s.live) return;
    const last = s.lines.length ? s.lines[s.lines.length - 1].second : 0;
    if (!(line.second > last)) return;
    // A run of seconds without a line. (A long gap in the signal has no lines either: the
    // `session` event that follows names its end, and its seconds are then taken out again.)
    if (line.second > last + 1 && (last > 0 || s.joined)) {
      const run = afterGap([last + 1, line.second - 1], s.baseline_from_s);
      if (run) s.missed.push(run);
    }
    s.lines.push(line);
    if (line.second > s.second) s.second = line.second;
    if (s.music) sound.onMetrics(line);
    notify("metrics", line);
  }

  function takeSession(event) {
    const s = state.session;
    if (starting && !(s && s.live)) {
      early.push(["session", event]);
      return;
    }
    if (!s || event.id !== s.id) return;
    if (!s.live && event.phase !== "ended") return;
    const before = s.phase;
    s.phase = event.phase;
    s.second = Math.max(s.second, event.second);
    s.baseline = event.baseline;
    s.baseline_from_s = event.baseline_from_s ?? 0;
    // The seconds of a long gap were never sent: they are not seconds the page missed.
    // What the page did miss after the gap (the first lines of the new part) stays.
    if (s.baseline_from_s > 0) s.missed = s.missed.map((run) => afterGap(run, s.baseline_from_s)).filter(Boolean);
    s.seconds = event.seconds;
    s.seconds_at = event.second;
    s.save_error = event.save_error ?? null;
    s.note = event.note ?? null;
    s.ended_by = event.ended_by ?? null;
    s.saved = event.saved;
    s.task_s = event.task_s;
    // A task switch the backend made (or answered) begins a stretch where it says.
    const open = s.stretches[s.stretches.length - 1];
    const label = event.task ?? null;
    const start = Math.max(0, event.second - event.task_s);
    // (The answer to the page's own `switch_task` has already begun it, at its exact place.)
    if (label !== open.label) {
      if (start > open.start_s) s.stretches.push({ label, start_s: start });
      else open.label = label;
    }
    s.task = label;
    if (s.music && s.live) {
      if (event.phase === "reconnecting" && before !== "reconnecting") sound.pause();
      if (event.phase !== "reconnecting" && event.phase !== "ended" && before === "reconnecting") sound.resume().catch(() => {});
    }
    notify("session", event);
    if (event.phase === "ended" && s.live) finish().catch(() => {});
  }

  /** Start a session on the open source with the choices of the Start screen. */
  async function startSession() {
    if (starting || state.session?.live) return null;
    starting = true;
    const ui = state.ui;
    const kind = ui.kind;
    const music = kind !== "record_only" && ui.music;
    const sounds = music ? soundSettings(kind) : null;
    // Sound starts inside the click that starts the session: an audio context made later
    // may not be allowed to run.
    // The sound of a session that has just ended may still be fading out.
    const soundStarted = music
      ? soundStopping
          .then(() => sound.start({ kind, settings: sounds, volume: ui.volume, muted: ui.muted }))
          .then(
          () => true,
          () => false,
        )
      : Promise.resolve(false);
    const args = {
      kind,
      planned_s: ui.planned_s,
      task: null,
      save: Boolean(state.settings?.save_sessions),
      sound: sounds,
    };
    try {
      // A change of speed still on its way is let finish: the session plays at the speed
      // that was chosen.
      await speedChange.catch(() => {});
      frame.alert("");
      const started = await call("start_session", { args });
      newSession(started, args);
      state.session.music = music;
      const arrived = early;
      early = [];
      for (const [what, payload] of arrived) (what === "line" ? takeLine : takeSession)(payload);
      await soundStarted;
      notify("session");
      go("session");
      return started;
    } catch (error) {
      await soundStarted;
      if (music) sound.stop().catch(() => {});
      return null;
    } finally {
      starting = false;
      early = [];
    }
  }

  /** End the session and show its summary. Asked twice, the command is still sent once. */
  function finish() {
    const s = state.session;
    if (!s || !s.live) return Promise.resolve(null);
    if (ending) return ending;
    notify("ending");
    ending = (async () => {
      try {
        const summary = await call("end_session");
        s.live = false;
        s.phase = "ended";
        s.ended_summary = summary;
        s.seconds = summary.seconds;
        s.ended_by = summary.ended_by;
        s.save_error = summary.save_error ?? s.save_error;
        s.note = summary.note ?? s.note;
        if (s.music) soundStopping = sound.stop().catch(() => {});
        for (const dialog of [...openDialogs]) dialog.close();
        notify("session");
        go("summary", { live: true });
        return summary;
      } catch (error) {
        // The session is still running: its screen offers to end it again.
        notify("not_ended");
        throw error;
      } finally {
        ending = null;
      }
    })();
    return ending;
  }

  async function switchTask(label) {
    const stretch = await call("switch_task", { label });
    const s = state.session;
    if (s && s.live) {
      const open = s.stretches[s.stretches.length - 1];
      const before = s.stretches[s.stretches.length - 2];
      const label = stretch.label ?? null;
      // A `session` event may already have begun this stretch, at a whole second: the
      // answer gives its exact place.
      if (open.label === label && s.stretches.length > 1 && stretch.start_s > before.start_s) open.start_s = stretch.start_s;
      else if (stretch.start_s > open.start_s) s.stretches.push({ label, start_s: stretch.start_s });
      else open.label = label;
      s.task = stretch.label ?? null;
      s.task_s = Math.max(0, s.second - stretch.start_s);
      notify("session");
    }
    return stretch;
  }

  async function addMarker(text) {
    const placed = await call("add_marker", { text });
    if (state.session) state.session.markers.push({ text, session_s: placed.session_s });
    return placed;
  }

  // --- the source ------------------------------------------------------------------------

  /** Let the person choose a recording and open it at the chosen speed. */
  async function openRecording() {
    const info = await call("open_replay", { speed: state.ui.replay_speed });
    if (!info) return null;
    state.source = info;
    state.may_save = false;
    state.contact = null;
    state.trace = null;
    notify("source");
    return info;
  }

  /** Play the open recording again at another speed; the choice is kept for the next one. */
  function setReplaySpeed(speed) {
    const change = (async () => {
      await saveUi({ replay_speed: speed });
      if (!state.source || state.session?.live || starting) return state.source;
      const info = await call("set_replay_speed", { speed });
      state.source = info;
      state.contact = null;
      state.trace = null;
      notify("source");
      return info;
    })();
    speedChange = change;
    return change;
  }

  // --- where things stand ----------------------------------------------------------------

  /**
   * A run of seconds without a line, less the long gap that ends at second `from` (where the
   * backend says the new baseline starts): the gap's seconds never had a line, so they were
   * not missed. Whatever lies after `from` in the run was; null when nothing does. This does
   * not rest on the first line of the new part having arrived.
   */
  function afterGap([first, last], from) {
    if (!(from > 0) || from < first || from > last) return [first, last];
    return from < last ? [from + 1, last] : null;
  }

  /** The runs of seconds `lines` has no line of, but for the long gaps the backend names. */
  function missedRuns(lines, s) {
    const runs = [];
    let last = 0;
    for (const line of lines) {
      const run = line.second > last + 1 ? afterGap([last + 1, line.second - 1], s.baseline_from_s) : null;
      if (run) runs.push(run);
      last = line.second;
    }
    return runs;
  }

  /**
   * Read a saved session's lines back from the disk and put them under the lines that came
   * meanwhile (the file is some lines behind, and lines go on arriving while it is read).
   */
  async function readBack(s) {
    try {
      const detail = await backendCall("read_session", { id: s.id });
      const read = detail.metrics;
      const upTo = read.length ? read[read.length - 1].second : 0;
      const newer = s.lines.filter((line) => line.second > upTo);
      if (read.length + newer.length >= s.lines.length) {
        s.lines = [...read, ...newer];
        s.missed = missedRuns(s.lines, s);
      }
      return detail;
    } catch {
      // What the page has is kept.
      return null;
    }
  }

  /**
   * Take up a session that is running although this page did not start it (the page was
   * loaded during it): show it, and let it be ended.
   */
  let joinTries = 0;
  async function join(now) {
    const started = now.started;
    newSession(started, { kind: started.kind, planned_s: started.planned_s, task: null });
    const s = state.session;
    s.joined = true;
    s.baseline_from_s = now.session.baseline_from_s ?? 0;
    if (s.saved) {
      const detail = await readBack(s);
      const tasks = detail?.entry?.tasks ?? [];
      if (tasks.length) s.stretches = tasks.map((task) => ({ label: task.label ?? null, start_s: task.start_s }));
      if (detail?.markers) s.markers = detail.markers;
    }
    // Events that came while the disk was read are newer than the answer: it is taken only
    // if it is not behind them.
    if (now.metrics && !(s.lines.length && s.lines[s.lines.length - 1].second >= now.metrics.second)) takeLine(now.metrics);
    if (!(s.second > now.session.second)) takeSession(now.session);
    // The sound is started as at any start. Where the web view lets it run without a press
    // it plays; where it does not, or the start fails, the session screen says that it is not
    // playing and offers to bring it back.
    if (started.with_sound) {
      s.music = true;
      sound.start({ kind: s.kind, settings: soundSettings(s.kind), volume: state.ui.volume, muted: state.ui.muted }).catch(() => {
        s.sound_failed = true;
        notify("settings");
      });
    }
    notify("session");
    go("session");
  }

  /** Ask the backend where things stand and show that. */
  function refresh() {
    if (refreshing) return refreshing;
    refreshing = (async () => {
      try {
        const now = await backendCall("current_state");
        if (disposed) return;
        state.source = now.source ?? null;
        state.may_save = Boolean(now.may_save);
        if (now.link) state.link = now.link;
        if (now.contact) state.contact = now.contact;
        notify("source");
        notify("link");
        notify("contact");
        if (!state.session?.live && !starting && now.running && now.session && now.started?.id === now.session.id && now.session.phase !== "ended") {
          await join(now);
          return;
        }
        // A session that is running but of which the backend has not yet kept everything a
        // page needs to join it (it is just starting): ask again shortly, a few times.
        if (!state.session?.live && !starting && now.running && joinTries < 10) {
          joinTries += 1;
          setTimeout(() => !disposed && refresh(), 300);
        } else joinTries = 0;
        const s = state.session;
        if (s && now.session && now.session.id === s.id) {
          const last = s.lines.length ? s.lines[s.lines.length - 1].second : 0;
          if (s.live && now.session.second > last + 1) {
            // Lines were missed. A saved session's lines are on the disk: read them back.
            // Otherwise the newest line is taken and the gap is said.
            if (s.saved) await readBack(s);
            // The newest line is taken either way; what lies between is said as missed. The
            // sound then follows where the signal is now, not what was missed.
            if (now.metrics) takeLine(now.metrics);
          }
          // While the lines were read, newer events may have come: what was asked before
          // them is not put over them.
          if (now.session.second >= s.second || now.session.phase === "ended") takeSession(now.session);
        }
      } catch {
        // The next event or the next time the page shows will bring it.
      } finally {
        refreshing = null;
      }
    })();
    return refreshing;
  }

  const onVisible = () => {
    if (document.visibilityState === "visible") refresh();
  };
  document.addEventListener("visibilitychange", onVisible);
  stops.push(() => document.removeEventListener("visibilitychange", onVisible));

  stops.push(
    on("link", (payload) => {
      state.link = payload;
      // The reason a link gives is shown as it is.
      if ((payload.state === "lost" || payload.state === "reconnecting") && payload.reason) frame.alert(payload.reason);
      notify("link", payload);
    }),
    on("contact", (payload) => {
      state.contact = payload;
      notify("contact", payload);
    }),
    on("trace", (payload) => {
      state.trace = payload;
      notify("trace", payload);
    }),
    on("metrics", takeLine),
    on("session", takeSession),
  );

  // --- screens and dialogs ---------------------------------------------------------------

  function go(name, params = {}) {
    if (disposed) return;
    current?.dispose?.();
    current = null;
    frame.clear();
    frame.alert("");
    frame.status("");
    currentName = name;
    root.dataset.screen = name;
    window.scrollTo(0, 0);
    const make = screens[name];
    if (make) {
      try {
        current = make(app, frame, params) ?? null;
      } catch (error) {
        // A screen that cannot be built says so, instead of leaving an empty window.
        console.error(error);
        frame.alert(String(error?.message ?? error));
      }
    } else frame.heading(name);
    notify("screen", name);
  }

  function open(name, params = {}) {
    const make = dialogs[name];
    if (!make) return null;
    const already = openDialogs.find((d) => d.name === name);
    if (already) return already;
    const entry = { name, close: () => {} };
    const made = make(app, {
      ...params,
      onClose: () => {
        openDialogs = openDialogs.filter((d) => d !== entry);
        notify("dialog", null);
      },
    });
    entry.close = () => made.close();
    entry.made = made;
    openDialogs.push(entry);
    notify("dialog", name);
    return entry;
  }
  frame.onReadAll((text) => open("message", { text }));

  const app = {
    state,
    sound,
    /** Bring the session's sound back from a press: resumed, or started if it never began. */
    async soundBack() {
      const s = state.session;
      if (s?.live && s.music && sound.status() === "off") {
        await sound.start({ kind: s.kind, settings: soundSettings(s.kind), volume: state.ui.volume, muted: state.ui.muted });
        s.sound_failed = false;
      } else await sound.resume();
    },
    frame,
    words: WORDS,
    subscribe(fn) {
      listeners.add(fn);
      return () => listeners.delete(fn);
    },
    call,
    go,
    open,
    screen: () => currentName,
    /** What the showing screen's module returned. */
    currentScreen: () => current,
    dialog: () => (openDialogs.length ? openDialogs[openDialogs.length - 1].name : null),
    closeDialogs() {
      for (const dialog of [...openDialogs]) dialog.close();
    },
    setSettings,
    saveSettings,
    saveUi,
    keepUi,
    soundSettings,
    openRecording,
    setReplaySpeed,
    startSession,
    endSession: finish,
    switchTask,
    addMarker,
    refresh,
    /** Whether the system's reduced-motion setting is being followed (not forced by the caller). */
    followsSystemMotion: () => forcedStill === null,
    /**
     * Stop everything that moves on its own (`true`), or follow the system's setting again.
     * `false` lets things move on a system that asks for less motion: honoured on a self-test
     * page only, where what moves has to be tested on such a system too.
     */
    setStill(on) {
      forcedStill = on === true ? true : on === false && SELFTEST ? false : null;
      applyStill();
    },
    /** Resolves once the settings and the backend's standing have been read. */
    ready: null,
    dispose() {
      disposed = true;
      current?.dispose?.();
      for (const dialog of [...openDialogs]) dialog.close();
      for (const stop of stops) stop();
      if (storeSoon) {
        clearTimeout(storeSoon);
        saveSettings({});
      }
      sound.stop().catch(() => {});
      frame.dispose();
      listeners.clear();
    },
  };

  go("start");
  app.ready = (async () => {
    try {
      setSettings(await call("load_settings"));
    } catch {
      setSettings({ sessions_dir: null, mains_hz: 60, baseline_s: 60, save_sessions: true, measure: "app", ui: {} });
    }
    await refresh();
  })();
  return app;
}
