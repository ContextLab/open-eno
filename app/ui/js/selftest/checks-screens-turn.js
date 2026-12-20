// Turning the head by hand: on every view with a 3D stage, a drag moves the point under the
// pointer the way the pointer goes, the arrow keys turn the same way, and the view cannot be
// tipped over the top.
import { liveStages } from "../scene3d/stage.js";
import { app, click, el, has, openLink, sessionEnded, until, untilSecond, webglWorks } from "./drive.js";
import { register, sleep } from "./run.js";
import { prepareSession } from "./steps.js";

/** A drag on `canvas` from its middle by (dx, dy), in steps, as a pointer makes it. */
function drag(canvas, dx, dy, steps = 8) {
  const box = canvas.getBoundingClientRect();
  const x0 = box.left + box.width / 2;
  const y0 = box.top + box.height / 2;
  const fire = (type, x, y) =>
    canvas.dispatchEvent(new PointerEvent(type, { pointerId: 1, pointerType: "mouse", isPrimary: true, button: 0, buttons: type === "pointerup" ? 0 : 1, clientX: x, clientY: y, bubbles: true, cancelable: true }));
  fire("pointerdown", x0, y0);
  for (let i = 1; i <= steps; i += 1) fire("pointermove", x0 + (dx * i) / steps, y0 + (dy * i) / steps);
  fire("pointerup", x0 + dx, y0 + dy);
}

const key = (canvas, name) => canvas.dispatchEvent(new KeyboardEvent("keydown", { key: name, code: name, bubbles: true, cancelable: true }));

/** What the newest stage does under drags and keys. */
function measure() {
  const stage = [...liveStages].at(-1);
  const canvas = stage.canvas;
  const out = {};
  const moved = (act) => {
    stage.reset();
    const point = stage.nearPoint();
    const before = stage.projectCss(point);
    act();
    const after = stage.projectCss(point);
    return { x: after.x - before.x, y: after.y - before.y };
  };
  out.drag_right_moved_x = moved(() => drag(canvas, 40, 0)).x;
  out.drag_left_moved_x = moved(() => drag(canvas, -40, 0)).x;
  out.drag_up_moved_y = moved(() => drag(canvas, 0, -40)).y;
  out.drag_down_moved_y = moved(() => drag(canvas, 0, 40)).y;
  // Another button turns nothing; a second finger put down during a drag moves nothing.
  const fireAs = (type, x, y, more) => {
    const box = canvas.getBoundingClientRect();
    canvas.dispatchEvent(new PointerEvent(type, { pointerId: 1, pointerType: "mouse", isPrimary: true, button: 0, buttons: 1, clientX: box.left + box.width / 2 + x, clientY: box.top + box.height / 2 + y, bubbles: true, cancelable: true, ...more }));
  };
  out.right_button_drag_moved_x = moved(() => {
    fireAs("pointerdown", 0, 0, { button: 2, buttons: 2 });
    fireAs("pointermove", 40, 0, { button: -1, buttons: 2 });
    fireAs("pointerup", 40, 0, { button: 2, buttons: 0 });
  }).x;
  const one = { pointerType: "touch", pointerId: 11, isPrimary: true };
  const two = { pointerType: "touch", pointerId: 12, isPrimary: false };
  out.one_finger_moved_x = moved(() => {
    fireAs("pointerdown", 0, 0, one);
    fireAs("pointermove", 40, 0, one);
    fireAs("pointerup", 40, 0, one);
  }).x;
  out.two_fingers_moved_x = moved(() => {
    fireAs("pointerdown", 0, 0, one);
    fireAs("pointerdown", 150, 60, two);
    fireAs("pointermove", 40, 0, one);
    fireAs("pointermove", 190, 60, two);
    fireAs("pointerup", 190, 60, two);
    fireAs("pointermove", 40, 0, one);
    fireAs("pointerup", 40, 0, one);
  }).x;
  out.arrow_right_moved_x = moved(() => key(canvas, "ArrowRight")).x;
  out.arrow_left_moved_x = moved(() => key(canvas, "ArrowLeft")).x;
  out.arrow_up_moved_y = moved(() => key(canvas, "ArrowUp")).y;
  out.arrow_down_moved_y = moved(() => key(canvas, "ArrowDown")).y;
  stage.reset();
  for (let i = 0; i < 10; i += 1) drag(canvas, 0, -400);
  const low = stage.view().elevation;
  for (let i = 0; i < 20; i += 1) drag(canvas, 0, 400);
  const high = stage.view().elevation;
  out.lowest_elevation = Math.min(low, high);
  out.highest_elevation = Math.max(low, high);
  out.elevation_stays_within_limits = Math.abs(low) <= 1.3501 && Math.abs(high) <= 1.3501 && low !== high;
  stage.reset();
  return out;
}

register(
  "turn",
  async () => {
    const a = app();
    await a.ready;
    const info = { webgl: webglWorks() };
    if (!info.webgl) return info;
    await openLink("demo20");
    a.go("fit");
    await until(() => has("fit-view") && liveStages.size > 0, 10000, "the fit view");
    await sleep(300);
    info.fit = measure();

    await prepareSession({ source: "demo20", kind: "focus", save: true });
    click("start-session");
    await until(() => a.state.session?.live && a.screen() === "session", 15000, "the session");
    await untilSecond(70, 60000);
    await until(() => liveStages.size > 0, 5000, "the live brain view");
    info.session = measure();
    await sessionEnded(60000);
    const id = a.state.session.id;
    await until(() => a.screen() === "summary" && a.currentScreen()?.brain?.(), 20000, "the Summary's brain view");
    await sleep(300);
    info.summary = measure();
    a.go("network", { id, second: 130 });
    await until(() => a.currentScreen()?.built?.()?.brain.view(), 20000, "the Network screen");
    await sleep(300);
    info.network = measure();
    a.go("start");
    return info;
  },
  120000,
);
