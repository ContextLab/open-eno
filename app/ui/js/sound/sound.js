// The live sound of a session: the one thing the screens call. It owns the audio context,
// follows the per-second numbers, and says whether sound is actually coming out.
//
// Nothing here waits for an animation frame: a hidden or covered window gets none, while
// timers, events and audio carry on.
import { controlFromMetrics } from "./control.js";
import { createEngine } from "./engine.js";
import { FADE_LOST_S, FADE_OUT_S } from "./limits.js";
import { normalise } from "./settings.js";

/** With no numbers for this long while running, the control value is treated as no reading. */
const QUIET_MS = 5000;
/** How long `start` and `resume` wait for the audio context to run. */
const START_WAIT_MS = 3000;

const wait = (ms) => new Promise((done) => setTimeout(done, ms));

/** Wait for `promise`, but no longer than `ms`. */
const within = (promise, ms) => Promise.race([promise.catch(() => {}), wait(ms)]);

export function createSound() {
  let ctx = null;
  let engine = null;
  let kind = null;
  let paused = false;
  let starting = false;
  let lastMetrics = 0;
  let quietTimer = null;
  let suspendTimer = null;
  let lastStatus = "off";
  const listeners = new Set();

  const status = () => {
    if (!ctx) return "off";
    if (paused) return "paused";
    return ctx.state === "running" ? "running" : "blocked";
  };

  const notify = () => {
    const now = status();
    if (now === lastStatus) return;
    lastStatus = now;
    for (const fn of listeners) fn(now);
  };

  const sound = {
    /**
     * Start the sound of a session. Call it from the click on Start: an audio context made
     * outside a user's action may not be allowed to run. Throws for a kind that has no sound.
     */
    async start({ kind: sessionKind, settings, volume = 0.4, muted = false, seed = 1 } = {}) {
      if (sessionKind !== "focus" && sessionKind !== "meditation") {
        throw new Error(`a ${sessionKind} session has no sound`);
      }
      if (ctx || starting) throw new Error("the sound is already started");
      starting = true;
      try {
        const context = new AudioContext({ latencyHint: "playback" });
        const built = await createEngine(context, {
          settings: normalise(settings, sessionKind),
          control: null,
          seed,
          volume,
        });
        if (muted) built.setMuted(true);
        ctx = context;
        engine = built;
        kind = sessionKind;
        paused = false;
        lastMetrics = performance.now();
        context.addEventListener("statechange", notify);
        quietTimer = setInterval(() => {
          if (engine && !paused && performance.now() - lastMetrics > QUIET_MS) engine.setControl(null);
        }, 1000);
        await within(context.resume(), START_WAIT_MS);
      } finally {
        starting = false;
      }
      notify();
    },

    /** One `metrics` payload from the backend. */
    onMetrics(metrics) {
      if (!engine) return;
      lastMetrics = performance.now();
      engine.setControl(controlFromMetrics(metrics, kind));
    },

    apply(settings) {
      engine?.apply(normalise(settings, kind));
    },

    setVolume(v) {
      engine?.setVolume(v);
    },

    setMuted(on) {
      engine?.setMuted(on);
    },

    /** The link is lost: fade out over FADE_LOST_S, then stop the audio clock. */
    pause() {
      if (!ctx || paused) return;
      paused = true;
      engine.fadeTo(0, FADE_LOST_S);
      const context = ctx;
      suspendTimer = setTimeout(() => {
        suspendTimer = null;
        if (paused && ctx === context) context.suspend().catch(() => {});
      }, FADE_LOST_S * 1000);
      notify();
    },

    /**
     * Bring the sound back, after a pause or after the context stopped running for a reason of
     * its own (headphones unplugged, the output device changed). The level rises from where it
     * is over FADE_LOST_S; it never jumps.
     */
    async resume() {
      if (!ctx) return;
      if (suspendTimer !== null) {
        clearTimeout(suspendTimer);
        suspendTimer = null;
      }
      paused = false;
      if (ctx.state !== "running") {
        // The clock stood still with the level wherever it was: start again from silence.
        engine.fadeTo(0, 0);
        await within(ctx.resume(), START_WAIT_MS);
      }
      if (!ctx) return;
      lastMetrics = performance.now();
      engine.fadeTo(1, FADE_LOST_S);
      notify();
    },

    /** The session is over: fade out over FADE_OUT_S, then close the audio context. */
    async stop() {
      if (!ctx) return;
      const context = ctx;
      const built = engine;
      if (context.state === "running" && !paused) {
        built.fadeTo(0, FADE_OUT_S);
        await wait(FADE_OUT_S * 1000);
      }
      if (ctx !== context) return;
      clearInterval(quietTimer);
      if (suspendTimer !== null) clearTimeout(suspendTimer);
      quietTimer = null;
      suspendTimer = null;
      ctx = null;
      engine = null;
      kind = null;
      paused = false;
      context.removeEventListener("statechange", notify);
      built.dispose();
      await context.close().catch(() => {});
      notify();
    },

    /**
     * "off": no session's sound. "running": sound is coming out. "paused": paused by `pause`.
     * "blocked": the audio context is not running though the sound was not paused.
     */
    status,

    /** Call `fn(status)` whenever the status changes; returns a function that stops it. */
    onStatus(fn) {
      listeners.add(fn);
      return () => listeners.delete(fn);
    },

    /** The limiter's last level message (measured before the volume control), or null. */
    level: () => engine?.level() ?? null,
    /** The layers' last state message, or null. */
    state: () => engine?.state() ?? null,
    /** The audio context while a session's sound is on, or null (for the self-test). */
    context: () => ctx,
  };
  return sound;
}
