// Entry of the screens' self-test page: mount the app as the app's own page does, load the
// group of checks the run asks for, then run them.
import { mountApp } from "../app.js";
import { setApp } from "./drive.js";
import { invoke, noteLoadFailure, run } from "./run.js";

const GROUPS = {
  front: ["./checks-screens-harness.js"],
};

setApp(mountApp(document.getElementById("app")));
const group = await invoke("selftest_checks");
for (const module of GROUPS[group] ?? []) {
  try {
    await import(module);
  } catch (error) {
    noteLoadFailure(module, error);
  }
}
run();
