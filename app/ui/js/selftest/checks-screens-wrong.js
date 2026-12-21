// When things go wrong, in the front run: a link that is lost and comes back (a recording
// in two parts, 30 s apart), a session folder that disappears while the session runs, and
// the app held still.
import { mountApp } from "../app.js";
import { clock } from "../format.js";
import { say, WORDS } from "../wording.js";
import { motionAudit } from "./audit.js";
import { all, app, click, el, has, ROUTES, sessionEnded, size, snap, text, until, untilSecond } from "./drive.js";
import { invoke, register, sleep } from "./run.js";
import { prepareSession } from "./steps.js";

const dedupe = (list) => list.filter((value, i) => i === 0 || value !== list[i - 1]);

register(
  "lost_link",
  async () => {
    const a = app();
    await size(1440, 900);
    await prepareSession({ source: "demo_parts20", kind: "focus", measure: "app", save: true, music: true });
    const info = {};
    const phases = [];
    const sound = [];
    const links = [];
    const alerts = [];
    const reasons = [];
    const stop = a.subscribe((topic, detail) => {
      if (topic === "session" && detail?.phase) phases.push(detail.phase);
      if (topic === "link" && detail?.state) links.push(detail.state);
      if (topic === "link" && detail?.reason && (detail.state === "lost" || detail.state === "reconnecting")) reasons.push(detail.reason);
      sound.push(a.sound.status());
    });
    const stopSound = a.sound.onStatus?.((status) => sound.push(status));
    click("start-session");
    await until(() => a.state.session?.live && a.screen() === "session", 15000, "the session to start");
    const id = a.state.session.id;
    try {
      await until(() => a.state.session.phase === "reconnecting", 60000, "the link to be lost");
      const at = a.state.session.second;
      const before = dedupe(phases).filter((p) => p !== "reconnecting").pop();
      await sleep(60);
      const clocks = [];
      while (a.state.session.phase === "reconnecting") {
        clocks.push(text("session-clock"));
        alerts.push(a.frame.alertText());
        if (a.state.link?.reason) reasons.push(a.state.link.reason);
        sound.push(a.sound.status());
        await sleep(100);
      }
      info.second_when_lost = at;
      info.phase_before = before;
      info.clock_samples_while_reconnecting = clocks.length;
      info.clocks_while_reconnecting = [...new Set(clocks)];
      info.clock_stopped_while_reconnecting = clocks.length >= 3 && new Set(clocks).size === 1 && clocks[0] === clock(at);
      // The reason the link gave while it was away.
      const reason = reasons.length ? reasons[reasons.length - 1] : null;
      info.link_reasons = [...new Set(reasons)];
      info.alerts_while_reconnecting = [...new Set(alerts)];
      info.alert_said_the_reason_and_trying_again =
        alerts.length > 0 && reason !== null && alerts.every((words) => words === (reason ? say(WORDS.session.reconnecting, { reason }) : WORDS.session.reconnecting_plain)) && / trying again\.$/.test(alerts[0]);
      await until(() => a.state.session.second > at + 2, 30000, "the session to go on");
      info.phase_after = a.state.session.phase;
      info.alert_after = a.frame.alertText();
      info.alert_cleared_after = info.alert_after === "";
      info.phase_after_reconnecting_equals_phase_before = info.phase_after === before;
      await snap("lost_link_after_1440");
      await sessionEnded(60000);
    } finally {
      stop();
      stopSound?.();
    }
    info.phases = dedupe(phases);
    info.links = dedupe(links);
    info.reconnecting_seen_once = info.phases.filter((p) => p === "reconnecting").length === 1;
    info.last_phase = info.phases[info.phases.length - 1];
    info.sound = dedupe(sound);
    const running = info.sound.indexOf("running");
    const held = info.sound.findIndex((s, i) => i > running && s !== "running" && s !== "off");
    info.sound_paused_then_resumed = running >= 0 && held > running && info.sound.indexOf("running", held) > held;
    // The Summary says the session was recorded in parts.
    await until(() => a.screen() === "summary" && a.currentScreen()?.view?.(), 20000, "the Summary");
    const view = a.currentScreen().view();
    info.summary_parts = view.parts ? view.parts.length : null;
    info.summary_recorded_words = text("summary-recorded");
    info.summary_says_in_parts = info.summary_recorded_words.startsWith(say(WORDS.summary.parts, { n: 2 })) && text("rec-parts") === "2";
    info.saved_id = id;
    info.seconds = view.seconds.app;
    await snap("lost_link_summary_1440");
    await size(1280, 800);
    a.go("start");
    return info;
  },
  150000,
);

register(
  "save_error",
  async () => {
    const a = app();
    await prepareSession({ source: "demo20", kind: "focus", measure: "app", save: true, music: false });
    const info = {};
    click("start-session");
    await until(() => a.state.session?.live && a.screen() === "session", 15000, "the session to start");
    const id = a.state.session.id;
    info.save_words_before = text("save-words");
    await untilSecond(30, 30000);
    await invoke("selftest_remove_session_folder", { id });
    // The next thing the engine writes into the folder fails: a task switch rewrites the session file.
    await a.switchTask("After the folder went");
    await until(() => a.state.session.save_error || !a.state.session.live, 60000, "the save error");
    await sleep(100);
    info.save_error = a.state.session.save_error;
    info.second_when_said = a.state.session.second;
    info.alert = a.frame.alertText();
    info.session_went_on = a.state.session.live;
    info.screen_says_the_save_error = Boolean(info.save_error) && info.alert === info.save_error && el("alert").getClientRects().length > 0;
    info.save_error_holds_a_path = /(^|[\s"'(])(\/[\w.-]+){2,}/.test(info.save_error ?? "");
    await snap("save_error_1280");
    await untilSecond(info.second_when_said + 5, 30000).catch(() => {});
    info.session_counted_on = a.state.session.second >= info.second_when_said + 5;
    click("end-session");
    await sessionEnded(20000);
    await until(() => a.screen() === "summary" && a.currentScreen()?.view?.(), 20000, "the Summary");
    info.summary_save_error = has("summary-save-error") ? text("summary-save-error") : "";
    info.summary_says_the_save_error = info.summary_save_error === a.state.session.ended_summary.save_error && info.summary_save_error !== "";
    info.ended_summary_saved = a.state.session.ended_summary.saved;
    a.go("start");
    return info;
  },
  150000,
);

register(
  "still",
  async () => {
    const a = app();
    await a.ready;
    const info = {};
    const listed = (await invoke("list_sessions")).sessions;
    const focus = listed.find((entry) => entry.kind === "focus" && entry.tasks.length >= 3);
    if (!focus) throw new Error("the run has not saved a Focus session with tasks");
    await a.saveUi({ band: "alpha", show_links: true });
    a.setStill(true);
    try {
      a.go("network", { id: focus.id, second: 130 });
      await until(() => a.currentScreen()?.built?.() && a.currentScreen().built().brain.view(), 20000, "the Network screen");
      const built = a.currentScreen().built();
      await sleep(300);
      info.still = { root: document.documentElement.dataset.still, state: a.state.still };
      const motion = motionAudit();
      info.css_transitions_with_duration = motion.transitions;
      info.css_animations_running = motion.animations;
      // The brain view drawn twice, a second apart, with links shown.
      const view = built.brain.view();
      info.webgl = Boolean(view.stage);
      info.links_shown = built.brain.values().links.shown.filter(Boolean).length;
      if (view.stage) {
        view.stage.renderNow();
        const first = view.stage.pixels();
        const frames = view.stage.counts().frames;
        await sleep(1000);
        info.frames_drawn_in_the_second_between = view.stage.counts().frames - frames;
        view.stage.renderNow();
        const second = view.stage.pixels();
        let differ = 0;
        for (let i = 0; i < first.data.length; i += 4) {
          if (first.data[i] !== second.data[i] || first.data[i + 1] !== second.data[i + 1] || first.data[i + 2] !== second.data[i + 2]) differ += 1;
        }
        info.pixels_compared = first.data.length / 4;
        info.two_brain_renders_a_second_apart_differ_in_pixels = differ;
      }
      // Play steps one second a press.
      const from = built.second();
      info.play_words = text("network-play");
      click("network-play");
      await sleep(250);
      const afterOne = built.second();
      click("network-play");
      click("network-play");
      await sleep(250);
      info.play_steps = [from, afterOne, built.second()];
      info.play_steps_once_per_press = afterOne === from + 1 && built.second() === from + 3 && info.play_words === WORDS.network.step && el("network-play").dataset.playing === "false";
      // The other screens, still.
      const also = {};
      for (const screen of ["start", "log"]) {
        a.go(screen);
        await sleep(300);
        also[screen] = motionAudit();
      }
      a.open("settings");
      await sleep(200);
      also.settings = motionAudit();
      a.dialog() && all("dialog-close")[0]?.click();
      info.also = also;
      info.css_transitions_with_duration += Object.values(also).reduce((sum, m) => sum + m.transitions, 0);
      info.css_animations_running += Object.values(also).reduce((sum, m) => sum + m.animations, 0);
    } finally {
      a.setStill(null);
    }
    // The system's setting is followed: the app's state is the media query's, and a mount
    // that is told to be still is still whatever the system says.
    await sleep(50);
    const media = matchMedia("(prefers-reduced-motion: reduce)");
    const root = document.createElement("div");
    const other = mountApp(root, { still: true, routes: ROUTES });
    await other.ready;
    info.forced_mount = { state: other.state.still, root: root.dataset.still, follows: other.followsSystemMotion() };
    other.dispose();
    a.setStill(null);
    info.system_asks_for_less = media.matches;
    info.state_after = a.state.still;
    info.follows_the_system_setting =
      a.followsSystemMotion() === true && a.state.still === media.matches && document.documentElement.dataset.still === String(media.matches) && other.state.still === true && root.dataset.still === "true" && info.forced_mount.follows === false;
    a.go("start");
    return info;
  },
  90000,
);
