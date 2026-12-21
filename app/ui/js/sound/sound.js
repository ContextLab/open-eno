// The live sound of a session: the one thing the screens call. It owns the audio context,
// follows the per-second numbers, and says whether sound is actually coming out.
//
// Nothing here waits for an animation frame: a hidden or covered window gets none, while
// timers, events and audio carry on.
import { controlFromMetrics } from "./control.js";
import { createEngine } from "./engine.js";
import { DEFAULT_VOLUME, FADE_LOST_S, FADE_OUT_S, FLOOR_GAIN } from "./limits.js";
import { normalise } from "./settings.js";

/** With no numbers for this long while running, the control value is treated as no reading. */
const QUIET_MS = 5000;
/** How long `start` and `resume` wait for the audio context to run. */
const START_WAIT_MS = 3000;
/** How long past the end of the last fade the audio context is kept before it is closed. */
const CLOSE_MARGIN_MS = 120;

const wait = (ms) => new Promise((done) => setTimeout(done, ms));
// A fade is counted by the audio clock, and a busy machine can hold that clock for a while:
// after the time a fade should take, the level is looked at until it is zero, for this long
// at most (a clock that never goes on must not keep a session from ending).
const HELD_CLOCK_WAIT_MS = 3000;
const LOOK_EVERY_MS = 20;

/** Wait for `promise`, but no longer than `ms`. */
const within = (promise, ms) => Promise.race([promise.catch(() => {}), wait(ms)]);

export function createSound() {
  let ctx = null;
  let lastContext = null;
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
     * A `volume` that is not a number from 0 to 1 is repaired (see `repairVolume`). If the
     * start fails for any reason, the audio context it made is closed before it throws.
     */
    async start({ kind: sessionKind, settings, volume = DEFAULT_VOLUME, muted = false, seed = 1 } = {}) {
      if (sessionKind !== "focus" && sessionKind !== "meditation") {
        throw new Error(`a ${sessionKind} session has no sound`);
      }
      if (ctx || starting) throw new Error("the sound is already started");
      starting = true;
      let context = null;
      let built = null;
      try {
        context = new AudioContext({ latencyHint: "playback" });
        lastContext = context;
        built = await createEngine(context, {
          settings: normalise(settings, sessionKind),
          control: null,
          seed,
          volume,
          floor: FLOOR_GAIN,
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
      } catch (error) {
        // Nothing is left behind: no engine, no timer and no open audio context.
        if (quietTimer !== null) clearInterval(quietTimer);
        quietTimer = null;
        ctx = null;
        engine = null;
        kind = null;
        try {
          built?.dispose();
        } catch {
          // the graph was only partly made
        }
        if (context) {
          context.removeEventListener("statechange", notify);
          await context.close().catch(() => {});
        }
        throw error;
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
      const built = engine;
      const last = performance.now() + FADE_LOST_S * 1000 + HELD_CLOCK_WAIT_MS;
      const suspendWhenSilent = () => {
        suspendTimer = null;
        if (!paused || ctx !== context) return;
        if (context.state === "running" && built.fadeLevel() > 0 && performance.now() < last) {
          suspendTimer = setTimeout(suspendWhenSilent, LOOK_EVERY_MS);
          return;
        }
        context.suspend().catch(() => {});
      };
      suspendTimer = setTimeout(suspendWhenSilent, FADE_LOST_S * 1000);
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

    /**
     * The session is over: fade out, then close the audio context. From full level the fade
     * takes FADE_OUT_S; from a level already partly faded (a stop soon after a pause) it
     * takes that share of FADE_OUT_S. The context is closed only once the level is zero.
     */
    async stop() {
      if (!ctx) return;
      const context = ctx;
      const built = engine;
      if (suspendTimer !== null) {
        // A pause was fading out: this fade takes over, and the clock must not stop under it.
        clearTimeout(suspendTimer);
        suspendTimer = null;
      }
      if (context.state === "running") {
        const level = built.fadeLevel();
        if (level > 0) {
          const seconds = FADE_OUT_S * level;
          built.fadeTo(0, seconds);
          await wait(seconds * 1000);
          const last = performance.now() + HELD_CLOCK_WAIT_MS;
          while (ctx === context && context.state === "running" && built.fadeLevel() > 0 && performance.now() < last) {
            await wait(LOOK_EVERY_MS);
          }
          await wait(CLOSE_MARGIN_MS);
        }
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
    /** The node after the fade and the mute, before the volume control (meters, self-test). */
    tap: () => engine?.nodes.beforeVolume ?? null,
    /** The limiter node: the sound before the fade, the mute and the volume (for the self-test). */
    limiterNode: () => engine?.nodes.limiter ?? null,
    /** The state of the last audio context this object made, or null (for the self-test). */
    lastContextState: () => lastContext?.state ?? null,
  };
  return sound;
}
