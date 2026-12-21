// A probe for the self-test, not the sound engine: a worklet module that imports another module
// and puts the imported number out as a constant signal for its first block.
import { VALUE } from "./import-probe-part.js";

class ImportProbe extends AudioWorkletProcessor {
  constructor() {
    super();
    this.port.postMessage({ type: "ready" });
    this.blocks = 0;
  }

  process(_inputs, outputs) {
    if (this.blocks === 0) {
      for (const channel of outputs[0]) channel.fill(VALUE);
    }
    this.blocks += 1;
    return true;
  }
}

registerProcessor("import-probe", ImportProbe);
