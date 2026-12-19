// Adds every processor of the sound engine to an audio context, live or offline.
//
// The processors are ordinary modules that import the rule modules beside them; the web view
// was shown to allow imports inside a worklet (the self-test's `worklet_import`). This is the
// one place that knows how they are loaded.

const MODULES = ["./worklet/layers.js", "./worklet/limiter.js"];

/**
 * Resolves when the processor behind `node` has been made. A node exists at once, but its
 * processor is made a little later, on the audio thread; until then the node puts out silence.
 * A render started in that gap was seen to begin one block (128 samples) late, once in 180
 * renders on a busy Mac, so that two renders with one seed differed. Every processor here posts
 * `ready` from its constructor, and nothing is rendered or faded in before it has arrived.
 */
export function processorReady(node, ms = 20000) {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      node.port.removeEventListener("message", heard);
      reject(new Error("an audio processor was not made in time"));
    }, ms);
    function heard(event) {
      if (event.data?.type !== "ready") return;
      clearTimeout(timer);
      node.port.removeEventListener("message", heard);
      resolve();
    }
    node.port.addEventListener("message", heard);
    node.port.start();
  });
}

export async function loadWorklets(ctx) {
  for (const module of MODULES) {
    await ctx.audioWorklet.addModule(new URL(module, import.meta.url).href);
  }
}
