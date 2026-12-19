// A recorder for the self-test, not the sound engine: it posts every block of its input's first
// channel and puts out silence.
class Recorder extends AudioWorkletProcessor {
  process(inputs) {
    const channel = inputs[0]?.[0];
    if (channel) this.port.postMessage(channel.slice());
    return true;
  }
}

registerProcessor("selftest-recorder", Recorder);
