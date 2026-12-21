// The web view really reloads while a session runs (`location.reload()`): every module is
// loaded anew, the page has lost the press that let it play sound, and its listeners are a
// new page's. This file is loaded twice in its run. Before the reload it starts a session
// and reloads; after it (the address then ends in "#reloaded") it reads what the new page
// shows. Only the second load reports.
import { clock } from "../format.js";
import { WORDS } from "../wording.js";
import { app, click, el, has, text, until, untilSecond, snap } from "./drive.js";
import { invoke, register, sleep } from "./run.js";
import { prepareSession } from "./steps.js";

const KEY = "open-eno-selftest-reload";

if (location.hash !== "#reloaded") {
  register(
    "before_the_reload",
    async () => {
      const a = app();
      await prepareSession({ source: "demo4", kind: "focus", measure: "app", save: true, music: true });
      click("start-session");
      await until(() => a.state.session?.live && a.screen() === "session", 15000, "the session to start");
      await untilSecond(30, 60000);
      await a.switchTask("Before the reload");
      await untilSecond(40, 60000);
      sessionStorage.setItem(KEY, JSON.stringify({ id: a.state.session.id, sound_before: a.sound.status(), second: a.state.session.second }));
      location.hash = "#reloaded";
      location.reload();
      // The page goes while this waits: this check never reports.
      await sleep(60000);
      return {};
    },
    150000,
  );
} else {
  register(
    "after_the_reload",
    async () => {
      const a = app();
      await a.ready;
      const before = JSON.parse(sessionStorage.getItem(KEY) ?? "null");
      const info = { before, address_says_reloaded: location.hash === "#reloaded" };
      await until(() => a.screen() === "session", 10000, "the session's screen").catch(() => {});
      await sleep(300);
      info.screen = a.screen();
      info.session_is_the_one_before = Boolean(before) && a.state.session?.id === before.id && a.state.session?.live === true;
      info.end_is_offered = has("end-session") && !el("end-session").disabled;
      if (info.end_is_offered) {
        const now = await invoke("current_state");
        info.backend_second = now.session.second;
        info.clock_shown = text("session-clock");
        info.clock_is_the_backends = [0, 1, 2].some((d) => info.clock_shown === clock(now.session.second + d));
        info.went_on_from_before = now.session.second >= before.second;
        info.task_shown = text("task-current");
        info.lines_read_back = a.state.session.lines.length;
        // Sound cannot begin again without a press: the screen says so and offers the button.
        // The sound starts a moment after the screen is shown (a slow machine: more than
        // the 0.3 s above), so it is waited for; what it is then is read either way.
        await until(() => a.sound.status() === "running", 10000, "the sound").catch(() => {});
        info.sound_status = a.sound.status();
        // Whether sound is really being made: the audio clock moves and the context runs.
        const ctx = a.sound.context();
        const c0 = ctx?.currentTime ?? null;
        // Over 2 s: in the first half second after it began the clock moved 0.26 s on a runner.
        await sleep(2000);
        info.audio_context_state = ctx?.state ?? null;
        info.audio_clock_moved_s = ctx ? ctx.currentTime - c0 : null;
        info.sound_words = text("sound-words");
        info.bring_back_shown = has("sound-bring-back") && el("sound-bring-back").getClientRects().length > 0;
        info.bring_back_says = info.bring_back_shown ? text("sound-bring-back") : null;
        info.bring_back_is_the_wording = info.bring_back_says === WORDS.session.sound_bring_back;
        await snap("after_reload_1440");
        click("end-session");
        await until(() => a.screen() === "summary" && a.currentScreen()?.view?.(), 20000, "the Summary");
        info.ended_and_summary_shown = a.currentScreen().view().id === before.id;
      }
      sessionStorage.removeItem(KEY);
      return info;
    },
    120000,
  );
}
