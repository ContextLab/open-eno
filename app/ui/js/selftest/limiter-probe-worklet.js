// A probe for the self-test, not the sound engine: what the limiter must survive. A 100 Hz
// square wave of amplitude 4, except from 0.5 to 0.6 s, where the left channel is not a number
// and the right is infinite.

const AMPLITUDE = 4;
const HZ = 100;

class LimiterProbe extends AudioWorkletProcessor {
  constructor() {
    super();
    this.port.postMessage({ type: "ready" });
  }

  process(_inputs, outputs) {
    const [left, right] = outputs[0];
    for (let i = 0; i < left.length; i++) {
      const frame = currentFrame + i;
      const t = frame / sampleRate;
      if (t >= 0.5 && t < 0.6) {
        left[i] = NaN;
        right[i] = Infinity;
      } else {
        const v = (t * HZ) % 1 < 0.5 ? AMPLITUDE : -AMPLITUDE;
        left[i] = v;
        right[i] = -v;
      }
    }
    return true;
  }
}

registerProcessor("limiter-probe", LimiterProbe);
