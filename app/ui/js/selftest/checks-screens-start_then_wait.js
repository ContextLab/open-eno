// The first of two runs on one sessions folder: a saved Focus session is started at the
// recording's own speed, the run reports when it has reached second 20, and then waits to be
// killed by the test, as a crash or a forced quit would end it.
import { app, click, until, untilSecond } from "./drive.js";
import { register, sleep } from "./run.js";
import { prepareSession } from "./steps.js";

register(
  "session_second_20",
  async () => {
    const a = app();
    await prepareSession({ source: "demo1", kind: "focus", measure: "app", save: true, music: false });
    click("start-session");
    await until(() => a.state.session?.live && a.screen() === "session", 15000, "the session to start");
    await untilSecond(20, 60000);
    return { id: a.state.session.id, second: a.state.session.second };
  },
  90000,
);

register("wait_to_be_killed", () => sleep(600000), 700000);
