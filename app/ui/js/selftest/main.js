// Entry of the self-test page: load the checks, then run them.
// Each module is loaded on its own, so one that fails to load is named in the report.
import { noteLoadFailure, run } from "./run.js";

for (const module of ["./checks-core.js", "./checks-audio.js", "./checks-3d.js"]) {
  try {
    await import(module);
  } catch (error) {
    noteLoadFailure(module, error);
  }
}
run();
