// The Session screen on real recordings: a Focus session on the demo driven through the
// controls from Start to Summary, the same under the baseline-relative measure, a
// Meditation session, Record only on the desk recording, and a baseline that cannot close.
import { clock } from "../format.js";
import { labelOf, tally } from "../model/tally.js";
import { say, WORDS } from "../wording.js";
import { contrastAudit } from "./audit.js";
import { all, app, click, el, has, openLink, press, sessionEnded, size, snap, text, type, until, untilSecond } from "./drive.js";
import { invoke, register, sleep } from "./run.js";

const W = WORDS.session;
const STATE_WORDS = Object.values(WORDS.states);
const MARKUP_LABEL = 'Read, "notes" <b>';

async function pictures(info, name, region) {
  info.pictures ??= [];
  for (const [width, height] of [
    [1024, 700],
    [1440, 900],
  ]) {
    await size(width, height);
    window.scrollTo(0, 0);
    await sleep(200);
    const shot = await snap(`${name}_${width}`, region);
    info.pictures.push([`${name}_${width}`, shot.width, shot.height]);
  }
  await size(1280, 800);
}

/** The baseline line as the `session` event's baseline says it, built here apart from the screen. */
function baselineWords(event, linesSoFar) {
  const b = event.baseline;
  if (b.closed_at_s !== null) return `Baseline closed at ${clock(b.closed_at_s)}.`;
  if (event.phase === "baseline_waiting") return `The baseline is still collecting: ${b.readings_s} of ${b.needed} seconds with a reading.`;
  return `Baseline ${clock(linesSoFar)} of ${clock(b.setting_s)}`;
}

/** Set the choices, open a source as the link, and go to Start. */
async function prepare({ source, kind, measure, save, music = false, brain = true }) {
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

/** Watch the screen at every second and every session event; returns the samples and a stop. */
function watch(measure) {
  const a = app();
  const samples = [];
  const events = [];
  // The screen is asked after every listener has had the event, whichever subscribed first.
  const stop = a.subscribe((topic, detail) => queueMicrotask(() => look(topic, detail)));
  const look = (topic, detail) => {
    const s = a.state.session;
    if (!s || a.screen() !== "session" || !has("session-clock")) return;
    if (topic === "metrics") {
      const line = detail;
      samples.push({
        second: line.second,
        lines: s.lines.length,
        clock: text("session-clock"),
        state: has("session-state") ? text("session-state") : null,
        dim: has("session-state") ? el("session-state").classList.contains("not-clean") : null,
        note: has("state-note") ? text("state-note") : null,
        label: labelOf(line, measure),
        app_value: line.app !== null && line.app !== undefined,
        app_clean: line.app_clean,
        in_state: has("time-in-state") ? Number(el("time-in-state").dataset.seconds) : null,
        in_state_text: has("time-in-state") ? text("time-in-state") : null,
        usable: has("usable-signal") ? text("usable-signal") : null,
        usable_fraction: line.usable_fraction,
        contact_words: text("contact-summary"),
        contact: a.state.contact?.contact ?? null,
      });
    } else if (topic === "session" && detail?.baseline) {
      events.push({ phase: detail.phase, second: detail.second, baseline: detail.baseline, words: has("baseline-words") ? text("baseline-words") : null, wanted: baselineWords(detail, s.lines.length) });
    }
  };
  return { samples, events, stop };
}

register(
  "session_focus",
  async () => {
    const a = app();
    const info = {};
    // The window keeps one size while a session runs: a change of size takes seconds of it.
    await size(1440, 900);
    await prepare({ source: "demo10", kind: "focus", measure: "app", save: true, music: true });
    // As the owner would: Start, the fit check, "Start the session".
    click("check-fit");
    await until(() => a.screen() === "fit", 5000, "the Fit screen");
    const seen = watch("app");
    click("fit-start");
    await until(() => a.state.session?.live && a.screen() === "session", 15000, "the session to start");
    const session = a.state.session;
    info.saved = session.saved;
    info.alert_at_start = a.frame.alertText();
    if (!has("task-new")) throw new Error(`the Session screen was not built: ${info.alert_at_start}`);
    info.label_field_maxlength = Number(el("task-new").getAttribute("maxlength"));
    info.brain_panel_present = has("brain-panel");
    let endings = 0;
    const stopEndings = a.subscribe((topic) => {
      if (topic === "ending") endings += 1;
    });
    try {
      // A task by its field and Enter at second 100.
      await untilSecond(98, 60000);
      type("task-new", "Email");
      await press("enter");
      await until(() => a.state.session.task === "Email", 5000, "the task Email");
      info.task_clock_after_first_switch = text("task-clock");
      info.first_switch_at = a.state.session.stretches[a.state.session.stretches.length - 1].start_s;
      await untilSecond(128, 60000);
      info.sound_status_while_running = a.sound.status();
      info.contrast = contrastAudit();
      info.pictures = [["session_focus_1440", (await snap("session_focus_1440")).width]];
      // A label that holds markup, at second 180.
      await untilSecond(178, 60000);
      type("task-new", MARKUP_LABEL);
      click("task-add");
      await until(() => a.state.session.task === MARKUP_LABEL, 5000, "the second task");
      await sleep(60);
      info.task_clock_after_second_switch = text("task-clock");
      info.label_with_markup_shown_as_text =
        text("task-current") === MARKUP_LABEL && el("task-current").children.length === 0 && all("task-label").every((b) => b.children.length === 0);
      info.task_switches_sent = a.state.session.stretches.length - 1;
      info.task_clock_restarted_on_switch = [info.task_clock_after_first_switch, info.task_clock_after_second_switch].every((t) =>
        /^for 0:0[0-5]$/.test(t),
      );
      info.saved_labels = a.state.ui.task_labels;
      // A marker at second 200.
      await untilSecond(199, 60000);
      type("marker-text", "Break");
      click("add-marker");
      await until(() => a.state.session.markers.length === 1, 5000, "the marker");
      info.marker_sent = a.state.session.markers.length;
      info.marker_status = text("marker-status");
      // The fit check over the session, near second 220.
      await untilSecond(215, 60000);
      click("session-fit");
      await until(() => a.dialog() === "fit", 5000, "the Fit dialog");
      const before = a.state.session.second;
      await until(() => a.state.session.second >= before + 5, 20000, "five more seconds");
      const cardsShown = has("fit-card-C3");
      await press("escape");
      await until(() => a.dialog() === null, 5000, "the Fit dialog to close");
      info.fit_dialog_opened_and_session_kept_counting = cardsShown && a.state.session.second >= before + 5 && a.screen() === "session" && a.state.session.live;
      // The sound settings, near second 230.
      click("sound-settings");
      await until(() => a.dialog() === "sound", 5000, "the sound dialog");
      const soundDialog = el("dialog-sound");
      const kindChoice = soundDialog.querySelector(".sound-kind select");
      info.sound_dialog_is_the_stage_5_panel =
        soundDialog.querySelectorAll("form.sound-panel").length === 1 && Boolean(soundDialog.querySelector(".sound-desk")) && kindChoice?.disabled === true;
      info.sound_dialog_caution_sentence = /not a reading of your state of mind/.test(soundDialog.textContent);
      info.sound_dialog_contrast = contrastAudit(soundDialog);
      await snap("sound_dialog_1440");
      await press("escape");
      await until(() => a.dialog() === null, 5000, "the sound dialog to close");
      // The gap: no reading.
      await untilSecond(258, 60000);
      info.state_in_the_gap = text("session-state");
      info.trace_words_in_the_gap = text("trace-value");
      await snap("session_no_reading_1440");
      info.second_after_the_gap_picture = a.state.session.second;
      await untilSecond(292, 60000);
      const drawn = a.currentScreen().trace().describe();
      info.trace = { empty: drawn.empty.length, with_value: drawn.with_value, runs: drawn.runs, level: drawn.level, strip: drawn.strip };
      info.trace_empty_during_the_gap = Array.from({ length: 31 }, (_, i) => 255 + i).every((s) => drawn.empty.includes(s));
      // The end of the recording ends the session.
      await sessionEnded(60000);
      await until(() => a.screen() === "summary", 5000, "the summary");
      info.screen_after_end = a.screen();
      info.ended_by = a.state.session.ended_by;
      info.end_commands_at_the_recording_end = endings;
      // A metrics event that arrives after the end changes nothing.
      const linesAtEnd = a.state.session.lines.length;
      const last = a.state.session.lines[linesAtEnd - 1];
      await window.__TAURI__.event.emit("metrics", { ...last, second: last.second + 1 });
      await sleep(300);
      info.late_metrics_after_end_ignored = a.state.session.lines.length === linesAtEnd && a.state.session.second === last.second;
      await until(() => a.sound.status() === "off", 8000, "the sound to stop").catch(() => {});
      info.sound_status_after_end = a.sound.status();
    } finally {
      seen.stop();
    }
    const s = a.state.session;
    const samples = seen.samples;
    info.samples = samples.length;
    info.session_id = s.id;
    info.label_equals_app_state_at_every_second = samples.length > 250 && samples.every((x) => x.state === WORDS.states[x.label]);
    info.label_alone_no_other_words = samples.every((x) => STATE_WORDS.includes(x.state));
    info.labels_seen = [...new Set(samples.map((x) => x.state))];
    info.clock_equals_lines_at_every_sample = samples.every((x) => x.clock === clock(x.lines));
    info.baseline_events = seen.events.length;
    info.baseline_words_follow_the_session_event = seen.events.length > 3 && seen.events.every((e) => e.words === e.wanted);
    info.baseline_words_that_differ = seen.events.filter((e) => e.words !== e.wanted).slice(0, 3);
    const closed = seen.events.find((e) => e.baseline.closed_at_s !== null);
    info.baseline_closed_at_s = closed?.baseline.closed_at_s ?? null;
    info.baseline_closed_words = closed?.words ?? null;
    info.baseline_closed_words_name_the_closing_second = Boolean(closed) && closed.words === say(W.baseline_closed, { clock: clock(closed.baseline.closed_at_s) });
    const totals = tally(s.lines, "app");
    const lastSample = samples[samples.length - 1];
    info.time_in_state = { shown: lastSample.in_state, tally: totals.focused, backend: s.seconds.app.focused, text: lastSample.in_state_text };
    info.time_in_state_equals_tally = lastSample.in_state === totals.focused && totals.focused === s.seconds.app.focused && lastSample.in_state_text.startsWith(W.in_state.focus);
    const gap = samples.filter((x) => x.second >= 255 && x.second <= 285);
    info.no_reading_shown_during_the_gap = gap.length >= 25 && gap.every((x) => x.state === WORDS.states.no_reading);
    info.not_clean_on_the_demo = samples.filter((x) => x.app_value && x.app_clean !== true).length;
    info.stretches = s.stretches;

    // A second, short run on the headset lying on a desk: seconds that are not clean, and
    // "End session" pressed twice.
    await prepare({ source: "desk20", kind: "focus", measure: "app", save: false, music: false });
    const short = watch("app");
    click("start-session");
    await until(() => a.state.session?.live && a.screen() === "session", 15000, "the second session");
    endings = 0;
    await untilSecond(60, 60000);
    await snap("session_not_clean_1440");
    el("end-session").focus();
    await invoke("selftest_key", { key: "space", count: 2 });
    await sessionEnded(20000);
    short.stop();
    stopEndings();
    info.two_presses_of_end_sent_one_command = endings === 1 && a.state.session.ended_by === "user";
    info.second_run = { ended_by: a.state.session.ended_by, seconds: a.state.session.second, endings };
    const notClean = short.samples.filter((x) => x.app_value && x.app_clean !== true);
    const clean = [...samples, ...short.samples].filter((x) => !(x.app_value && x.app_clean !== true));
    info.not_clean_seconds_seen = notClean.length;
    info.not_clean_seconds_dimmed_and_said =
      notClean.length > 0 && notClean.every((x) => x.dim === true && x.note === WORDS.measure.not_clean) && clean.every((x) => x.dim === false && x.note === "");
    info.second_run_labels = [...new Set(short.samples.map((x) => `${x.state}${x.dim ? " (dimmed)" : ""}`))];
    await size(1280, 800);
    a.go("start");
    return info;
  },
  240000,
);

register(
  "session_own",
  async () => {
    const a = app();
    const info = {};
    await prepare({ source: "demo20", kind: "focus", measure: "own", save: false, music: false });
    const seen = watch("own");
    click("start-session");
    await until(() => a.state.session?.live && a.screen() === "session", 15000, "the session to start");
    await untilSecond(150, 60000);
    info.contrast = contrastAudit();
    await snap("session_own_1280");
    await untilSecond(215, 60000);
    const drawn = a.currentScreen().trace().describe();
    info.trace_level_line_at = drawn.level;
    info.trace_baseline_line_at = drawn.baseline_line_at;
    info.trace_baseline_shaded_until = drawn.baseline_shaded_until;
    info.trace_words = text("trace-value");
    click("end-session");
    await sessionEnded(20000);
    seen.stop();
    const samples = seen.samples;
    const closedAt = a.state.session.baseline.closed_at_s;
    info.closed_at_s = closedAt;
    info.samples = samples.length;
    info.label_equals_state_at_every_second = samples.length > 150 && samples.every((x) => x.state === WORDS.states[x.label]);
    const during = samples.filter((x) => x.second <= closedAt);
    info.baseline_label_until_the_closing_second =
      during.length >= 55 && during.every((x) => x.state === WORDS.states.baseline) && samples.filter((x) => x.second > closedAt).every((x) => x.state !== WORDS.states.baseline);
    info.labels_seen = [...new Set(samples.map((x) => x.state))];
    info.never_dimmed = samples.every((x) => x.dim === false);
    a.go("start");
    return info;
  },
  180000,
);

// The same Focus session in the smallest window the app allows, for the pictures.
register(
  "session_small",
  async () => {
    const a = app();
    const info = { pictures: [] };
    await size(1024, 700);
    await prepare({ source: "demo10", kind: "focus", measure: "app", save: false, music: true });
    click("start-session");
    await until(() => a.state.session?.live && a.screen() === "session", 15000, "the session to start");
    try {
      await untilSecond(128, 60000);
      info.contrast = contrastAudit();
      info.end_button_in_view = el("end-session").getBoundingClientRect().bottom <= innerHeight;
      info.page_scrolls = document.documentElement.scrollHeight > innerHeight;
      await snap("session_focus_1024");
      click("sound-settings");
      await until(() => a.dialog() === "sound", 5000, "the sound dialog");
      await snap("sound_dialog_1024");
      await press("escape");
      await until(() => a.dialog() === null, 5000, "the sound dialog to close");
      await untilSecond(258, 60000);
      await snap("session_no_reading_1024");
      info.second_after_the_gap_picture = a.state.session.second;
      click("end-session");
      await sessionEnded(20000);
    } finally {
      await size(1280, 800);
    }
    a.go("start");
    return info;
  },
  180000,
);

register(
  "session_meditation",
  async () => {
    const a = app();
    const info = {};
    await prepare({ source: "demo_late20", kind: "meditation", measure: "app", save: true, music: true });
    const seen = watch("app");
    click("start-session");
    await until(() => a.state.session?.live && a.screen() === "session", 15000, "the session to start");
    info.heading = text("heading");
    await untilSecond(120, 60000);
    await invoke("selftest_switch_task_at", { label: "Breathing", second: 150 });
    await sessionEnded(90000);
    seen.stop();
    const s = a.state.session;
    const last = seen.samples[seen.samples.length - 1];
    const totals = tally(s.lines, "app");
    info.session_id = s.id;
    info.saved = s.saved;
    info.time_in_state_text = last.in_state_text;
    info.time_in_state_word = last.in_state_text.startsWith(W.in_state.meditation) ? "calm" : last.in_state_text.startsWith(W.in_state.focus) ? "focused" : "";
    info.time_in_state = { shown: last.in_state, tally: totals.calm, backend: s.seconds.app.calm };
    info.time_in_state_equals_tally = last.in_state === totals.calm && totals.calm === s.seconds.app.calm;
    info.label_equals_app_state_at_every_second = seen.samples.every((x) => x.state === WORDS.states[x.label]);
    a.go("start");
    return info;
  },
  180000,
);

register(
  "session_desk",
  async () => {
    const a = app();
    const info = {};
    await prepare({ source: "desk20", kind: "record_only", measure: "app", save: true, music: true, brain: true });
    const seen = watch("app");
    click("start-session");
    await until(() => a.state.session?.live && a.screen() === "session", 15000, "the session to start");
    info.kind = a.state.session.kind;
    info.heading = text("heading");
    info.brain_panel_present = has("brain-panel");
    info.trace_present = has("trace-canvas");
    info.sound_started = a.sound.status() !== "off";
    info.sound_words = text("sound-words");
    info.state_words_shown = all("session-state").map((n) => n.textContent);
    await untilSecond(100, 60000);
    info.contrast = contrastAudit();
    await pictures(info, "session_record_only");
    await sessionEnded(90000);
    seen.stop();
    const samples = seen.samples;
    info.session_id = a.state.session.id;
    info.saved = a.state.session.saved;
    info.samples = samples.length;
    info.usable_signal_line_equals_metrics =
      samples.length > 300 && samples.every((x) => x.usable === `${W.usable}: ${say(W.usable_value, { n: Math.round(100 * x.usable_fraction) })}`);
    info.usable_lines_seen = [...new Set(samples.map((x) => x.usable))].slice(0, 6);
    const withOff = samples.filter((x) => Array.isArray(x.contact) && x.contact.includes("off"));
    info.samples_with_a_contact_off = withOff.length;
    info.contact_summary_says_a_contact_is_off = withOff.length > 0 && withOff.every((x) => / off/.test(x.contact_words));
    info.contact_words_seen = [...new Set(samples.map((x) => x.contact_words))];
    a.go("start");
    return info;
  },
  180000,
);

register(
  "session_waiting",
  async () => {
    const a = app();
    const info = {};
    await prepare({ source: "desk20", kind: "focus", measure: "own", save: false, music: false });
    const seen = watch("own");
    click("start-session");
    await until(() => a.state.session?.live && a.screen() === "session", 15000, "the session to start");
    await untilSecond(90, 60000);
    info.contrast = contrastAudit();
    await pictures(info, "session_waiting");
    click("end-session");
    await sessionEnded(20000);
    seen.stop();
    const setting = a.state.session.baseline.setting_s;
    const after = seen.events.filter((e) => e.second > setting && e.phase === "baseline_waiting");
    info.setting_s = setting;
    info.events_after_the_setting = after.length;
    info.phases = [...new Set(seen.events.map((e) => e.phase))];
    info.waiting_words_shown_after_the_setting =
      after.length > 5 && after.every((e) => e.words === say(W.baseline_waiting, { k: e.baseline.readings_s, needed: e.baseline.needed }));
    info.readings_count_equals_session_event = after.every((e) => e.words.includes(`${e.baseline.readings_s} of ${e.baseline.needed} `));
    info.example = after[after.length - 1] ?? null;
    info.state_after_the_setting = [...new Set(seen.samples.filter((x) => x.second > setting).map((x) => x.state))];
    a.go("start");
    return info;
  },
  180000,
);
