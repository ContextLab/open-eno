// Entry of the sound self-test page: load the checks, then run them.
// Each module is loaded on its own, so one that fails to load is named in the report.
import { noteLoadFailure, run } from "./run.js";

const MODULES = ["./checks-measure.js", "./checks-sound-rules.js", "./checks-sound-layers.js", "./checks-sound-more-layers.js",
  "./checks-sound-levels.js",
  "./checks-sound-changes.js",
  "./checks-sound-live.js",
  "./checks-sound-guards.js",
  "./checks-sound-panel.js",
];

for (const module of MODULES) {
  try {
    await import(module);
  } catch (error) {
    noteLoadFailure(module, error);
  }
}
run();
