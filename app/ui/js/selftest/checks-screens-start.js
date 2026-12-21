// The Start screen, used as the owner would: no source, a recording opened, the choices
// kept, the two dialogs, and a whole session run from the recording to its summary.
import { lastFolder } from "../format.js";
import { WORDS } from "../wording.js";
import { contrastAudit } from "./audit.js";
import { all, app, click, el, has, press, sessionEnded, setReplay, size, snap, text, until } from "./drive.js";
import { invoke, register, sleep } from "./run.js";

const W = WORDS.start;

async function pictures(info, name) {
  for (const [width, height] of [
    [1024, 700],
    [1440, 900],
  ]) {
    await size(width, height);
    window.scrollTo(0, 0);
    await sleep(200);
    const shot = await snap(`${name}_${width}`);
    info.pictures.push([`${name}_${width}`, shot.width, shot.height]);
  }
  await size(1280, 800);
}

const radios = (role) => [...el(role).querySelectorAll("input")];

register(
  "start",
  async () => {
    const a = app();
    await a.ready;
    const info = { pictures: [] };
    await a.saveSettings({ measure: "app", save_sessions: true });
    await a.saveUi({ kind: "focus", planned_s: 1500, music: true, brain_view: true, replay_speed: 1, volume: 0 });
    a.go("start");
    await until(() => has("nothing-saved") || has("recent-session"), 10000, "the list of recent sessions");
    info.kinds = radios("kind").map((i) => i.dataset.value);
    info.lengths_seconds = radios("length").map((i) => (i.dataset.value === "none" ? null : Number(i.dataset.value)));
    info.speeds = radios("speed").map((i) => Number(i.dataset.value));
    info.before_any_source = {
      source_in_state: a.state.source,
      check_the_fit_enabled: !el("check-fit").disabled,
      start_enabled: !el("start-session").disabled,
      says_no_source: has("no-source") && text("no-source") === W.no_source,
      offers_open_a_recording: text("open-recording") === W.open && !el("open-recording").disabled,
      says_what_is_needed: text("need-source") === W.need_source,
    };
    info.with_no_sessions = { says_nothing_saved: has("nothing-saved") && text("nothing-saved") === W.nothing_saved };
    info.privacy_line = text("privacy") === WORDS.privacy;
    info.contrast_no_source = contrastAudit();
    await pictures(info, "start_no_source");

    // Open the demo, as "Open a recording" does once a folder is chosen.
    setReplay("demo");
    click("open-recording");
    await until(() => a.state.source, 10000, "the recording to open");
    await sleep(50);
    const scenario = await invoke("selftest_scenario");
    const pageText = document.body.textContent;
    info.after_open_replay = {
      check_the_fit_enabled: !el("check-fit").disabled,
      start_enabled: !el("start-session").disabled,
      name: text("source-name"),
      facts: text("source-facts"),
      shows_name_not_path:
        text("source-name") === "demo" && !pageText.includes(scenario.recordings.demo) && !pageText.includes("/") && !pageText.includes("\\"),
      save_switch_disabled_and_says_why:
        el("switch-save").disabled && !el("switch-save").checked && document.getElementById(el("switch-save").getAttribute("aria-describedby")).textContent === W.replay_not_saved,
      open_button_says: text("open-recording"),
      speed_at_open: a.state.source.speed,
    };
    // The speed: choosing 16 plays the same recording again at that speed.
    click("speed-16");
    await until(() => a.state.source?.speed === 16, 10000, "the recording at 16 times");
    info.speed_choice_reopened_at = a.state.source.speed;
    info.speed_kept_in_settings = (await invoke("load_settings")).ui.replay_speed;
    info.contrast_with_source = contrastAudit();
    await pictures(info, "start_demo");

    // The arrow keys move the kind, as they do for radio buttons.
    await press("right", "kind-focus");
    await sleep(100);
    info.kind_after_right = a.state.ui.kind;
    await press("right");
    await sleep(100);
    info.kind_after_right_twice = a.state.ui.kind;
    info.arrow_keys_change_the_kind = info.kind_after_right === "meditation" && info.kind_after_right_twice === "record_only";
    // Record only turns music and the brain view off and locks them.
    await sleep(100);
    const describedBy = (role) => document.getElementById(el(role).getAttribute("aria-describedby")).textContent;
    info.record_only_locks_music_and_brain_view =
      el("switch-music").disabled && !el("switch-music").checked && el("switch-brain").disabled && !el("switch-brain").checked && describedBy("switch-music") === W.record_only_locked;
    info.contrast_record_only = contrastAudit();
    await pictures(info, "start_record_only");

    // Choices are kept: set some, read the stored settings, and build the screen again.
    click("kind-meditation");
    click("length-2700");
    await sleep(50);
    click("switch-brain");
    // The save is asked for when a choice is made and lands a moment later: wait for the
    // stored settings to hold all three choices instead of for a fixed time.
    const stored = await until(
      async () => {
        const ui = (await invoke("load_settings")).ui;
        return ui.kind === "meditation" && ui.planned_s === 2700 && ui.brain_view === false ? ui : null;
      },
      10000,
      "the choices in the stored settings",
    );
    a.go("fit");
    a.go("start");
    await sleep(100);
    info.stored_ui = { kind: stored.kind, planned_s: stored.planned_s, brain_view: stored.brain_view, music: stored.music, replay_speed: stored.replay_speed };
    info.choices_survive_a_reload_of_settings =
      stored.kind === "meditation" &&
      stored.planned_s === 2700 &&
      stored.brain_view === false &&
      stored.replay_speed === 16 &&
      el("kind-meditation").checked &&
      el("length-2700").checked &&
      !el("switch-brain").checked &&
      el("speed-16").checked;

    // Settings.
    click("open-settings");
    await until(() => a.dialog() === "settings", 5000, "the settings dialog");
    const settingsBefore = await invoke("load_settings");
    info.settings = { measure_default: radios("measure").find((i) => i.checked)?.dataset.value };
    click("measure-own");
    await sleep(300);
    info.settings.measure_saved_and_read_back = (await invoke("load_settings")).measure;
    info.settings.status_says_saved = text("settings-status") === WORDS.settings.saved;
    const folderShown = text("sessions-folder");
    info.settings.folder_shown = folderShown;
    info.settings.folder_shown_as_last_name_only =
      folderShown === (settingsBefore.sessions_dir ? lastFolder(settingsBefore.sessions_dir) : WORDS.settings.folder_default) && folderShown.length > 0 && !/[\\/]/.test(el("dialog-settings").textContent);
    click("explain-app");
    await sleep(30);
    info.settings.what_is_this_opens = !el("explain-app-words").hidden && el("explain-app").getAttribute("aria-expanded") === "true";
    info.settings.contrast = contrastAudit(el("dialog-settings"));
    await pictures(info, "settings");
    // A baseline length out of range is refused and said.
    const field = el("baseline-length");
    field.value = "5";
    field.dispatchEvent(new Event("change", { bubbles: true }));
    await sleep(100);
    info.settings.baseline_out_of_range_refused =
      field.getAttribute("aria-invalid") === "true" && (await invoke("load_settings")).baseline_s === settingsBefore.baseline_s;
    field.value = String(settingsBefore.baseline_s);
    field.dispatchEvent(new Event("change", { bubbles: true }));
    click("measure-app");
    await sleep(300);
    info.settings.measure_set_back = (await invoke("load_settings")).measure;
    await press("escape");
    await until(() => a.dialog() === null, 5000, "the settings dialog to close");

    // About.
    click("open-about");
    await until(() => a.dialog() === "about", 5000, "the About dialog");
    await until(() => text("about-line").length > 0, 5000, "the version");
    const credits = [...el("credits").querySelectorAll("li")].map((li) => li.textContent);
    info.about = {
      line: text("about-line"),
      credits_lines: credits.length,
      head_scan_line_present: credits.some((c) => c.includes("Infinite, 3D Head Scan") && c.includes("Lee Perry-Smith") && c.includes("CC BY 3.0")),
      privacy: text("about-privacy") === WORDS.privacy,
      contrast: contrastAudit(el("dialog-about")),
    };
    await pictures(info, "about");
    click("dialog-close");
    await until(() => a.dialog() === null, 5000, "the About dialog to close");

    // A whole session from the recording: Start, to the end of the replay, to the Summary.
    click("kind-focus");
    click("length-none");
    await sleep(300);
    click("start-session");
    await until(() => a.state.session?.live, 10000, "the session to start");
    info.whole_session_from_the_recording = { screen_after_start: a.screen(), started_saved: a.state.session.saved };
    await sessionEnded(90000);
    await until(() => a.screen() === "summary", 5000, "the summary");
    Object.assign(info.whole_session_from_the_recording, {
      screen_after_end: a.screen(),
      saved: a.state.session.saved,
      ended_by: a.state.session.ended_by,
      seconds: a.state.session.second,
      sessions_in_the_log: (await invoke("list_sessions")).sessions.length,
    });
    info.roles_twice = ["open-recording", "check-fit", "start-session"].filter((r) => all(r).length > 1);
    await a.saveUi({ replay_speed: 1, brain_view: true });
    a.go("start");
    return info;
  },
  300000,
);
