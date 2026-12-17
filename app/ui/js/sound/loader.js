// Adds every processor of the sound engine to an audio context, live or offline.
//
// The processors are ordinary modules that import the rule modules beside them; the web view
// was shown to allow imports inside a worklet (the self-test's `worklet_import`). This is the
// one place that knows how they are loaded.

const MODULES = ["./worklet/layers.js", "./worklet/limiter.js"];

export async function loadWorklets(ctx) {
  for (const module of MODULES) {
    await ctx.audioWorklet.addModule(new URL(module, import.meta.url).href);
  }
}
