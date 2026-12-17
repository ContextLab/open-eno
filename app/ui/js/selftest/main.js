// Entry of the self-test page: load the checks, then run them.
import { run } from "./run.js";
import "./checks-core.js";
import "./checks-audio.js";
import "./checks-3d.js";

run();
