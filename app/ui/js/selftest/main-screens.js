// Entry of the screens' self-test page: mount the app as the app's own page does, load the
// group of checks the run asks for, then run them.
import { mountApp } from "../app.js";
import { keepDrawingBuffers } from "../scene3d/stage.js";
import { ROUTES, setApp } from "./drive.js";
import { invoke, noteLoadFailure, run } from "./run.js";

const ALL = ["harness", "start", "shell", "3d", "fit", "brain", "session", "summary", "network", "log", "turn", "wrong", "last"];
// Groups for runs of their own: a hidden window, the two runs around a forced quit, and the
// pictures for the README and the guide.
const APART = ["hidden", "start_then_wait", "unfinished", "shots", "noscroll", "resync", "surface", "reload", "zones", "room"];
const file = (name) => `./checks-screens-${name}.js`;
// `front` is every check, in the order they must run in (Start first: it needs a run in which
// nothing was opened or saved yet). Each other group is one screen's checks alone, for
// working on that screen.
// Several names joined by "+" run those screens' checks in the order given.
// The reload run loads this page twice; its checks alone run, so that the second load
// reports only what the reloaded page shows.
const groupOf = (names) => (names === "front" ? ALL.map(file) : names === "reload" ? [file("reload")] : [file("harness"), ...names.split("+").filter((name) => (ALL.includes(name) || APART.includes(name)) && name !== "harness").map(file)]);

// The checks read the pixels the 3D views drew.
keepDrawingBuffers(true);
setApp(mountApp(document.getElementById("app"), { routes: ROUTES }));
const group = await invoke("selftest_checks");
for (const module of groupOf(group)) {
  try {
    await import(module);
  } catch (error) {
    noteLoadFailure(module, error);
  }
}
run();
