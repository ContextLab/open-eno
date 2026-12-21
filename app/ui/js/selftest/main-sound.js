// Entry of the sound self-test page: load the checks, then run them.
// Each module is loaded on its own, so one that fails to load is named in the report.
import { invoke, noteLoadFailure, run } from "./run.js";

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
// A run may name the checks it wants ("a+b"): the run with the window hidden asks only for
// those whose results the tests read from it. A hidden page's renders are several times
// slower, and many times slower on a busy Mac, so the others cost minutes for nothing.
// "when-hidden" in that list: the checks begin once the window has been hidden, so that
// each of them runs in a hidden page from its first moment.
const asked = await invoke("selftest_checks").catch(() => "front");
const names = new Set(asked === "front" ? [] : asked.split("+"));
if (names.delete("when-hidden")) {
  const until = performance.now() + 20000;
  while (document.visibilityState !== "hidden" && performance.now() < until) await new Promise((done) => setTimeout(done, 100));
}
run(asked === "front" ? null : names);
