// Entry of the listening page: render each shipped preset to a WAV file.
import { noteLoadFailure, run } from "./run.js";

try {
  await import("./checks-listen.js");
} catch (error) {
  noteLoadFailure("./checks-listen.js", error);
}
run();
