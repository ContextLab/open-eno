// Entry of the sound self-test page: load the checks, then run them.
// Each module is loaded on its own, so one that fails to load is named in the report.
import { noteLoadFailure, run } from "./run.js";

for (const module of ["./checks-measure.js"]) {
  try {
    await import(module);
  } catch (error) {
    noteLoadFailure(module, error);
  }
}
run();
