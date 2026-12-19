// Entry of the screens' self-test page: mount the app as the app's own page does, load the
// group of checks the run asks for, then run them.
import { mountApp } from "../app.js";
import { keepDrawingBuffers } from "../scene3d/stage.js";
import { ROUTES, setApp } from "./drive.js";
import { invoke, noteLoadFailure, run } from "./run.js";

const GROUPS = {
  front: ["./checks-screens-harness.js", "./checks-screens-shell.js", "./checks-screens-3d.js", "./checks-screens-fit.js", "./checks-screens-brain.js", "./checks-screens-last.js"],
};

// The checks read the pixels the 3D views drew.
keepDrawingBuffers(true);
setApp(mountApp(document.getElementById("app"), { routes: ROUTES }));
const group = await invoke("selftest_checks");
for (const module of GROUPS[group] ?? []) {
  try {
    await import(module);
  } catch (error) {
    noteLoadFailure(module, error);
  }
}
run();
