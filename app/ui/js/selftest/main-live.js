// Entry of the live sound self-test page: the live check alone, which takes about twenty
// seconds, for running it many times over (for instance while the machine is kept busy).
import { noteLoadFailure, run } from "./run.js";

try {
  await import("./checks-sound-live.js");
} catch (error) {
  noteLoadFailure("./checks-sound-live.js", error);
}
run();
