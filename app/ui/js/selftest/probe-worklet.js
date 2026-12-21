// A probe for the self-test, not the sound engine: a sine at `left_hz` in the left channel and
// at `left_hz + offset_hz` in the right, each at amplitude 0.25.

const AMPLITUDE = 0.25;

class ProbeTones extends AudioWorkletProcessor {
  static get parameterDescriptors() {
    return [
      { name: "left_hz", defaultValue: 220, minValue: 20, maxValue: 2000, automationRate: "k-rate" },
      { name: "offset_hz", defaultValue: 10, minValue: 0, maxValue: 100, automationRate: "k-rate" },
    ];
  }

  constructor() {
    super();
    this.port.postMessage({ type: "ready" });
    this.phase = [0, 0];
  }

  process(_inputs, outputs, parameters) {
    const out = outputs[0];
    const left = parameters.left_hz[0];
    const hz = [left, left + parameters.offset_hz[0]];
    for (let ch = 0; ch < Math.min(out.length, 2); ch++) {
      const step = (2 * Math.PI * hz[ch]) / sampleRate;
      let phase = this.phase[ch];
      for (let i = 0; i < out[ch].length; i++) {
        out[ch][i] = AMPLITUDE * Math.sin(phase);
        phase += step;
      }
      this.phase[ch] = phase % (2 * Math.PI);
    }
    return true;
  }
}

registerProcessor("probe-tones", ProbeTones);
