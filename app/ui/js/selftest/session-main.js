// Entry of the session self-test page: load the scenario's check, then run it.
import { noteLoadFailure, run } from "./run.js";

try {
  await import("./checks-session.js");
} catch (error) {
  noteLoadFailure("./checks-session.js", error);
}
run();
