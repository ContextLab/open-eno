// The level limit and the fade lengths, in one place.
//
// CEILING is a limit on the digital signal: no sample leaving the engine is above it, at any
// setting, and the volume control only lowers the level from there. It says nothing about how
// loud that is in a given pair of headphones.

/** Largest absolute sample value the engine puts out before the volume control (-3.0 dBFS). */
export const CEILING = 0.7079;
/** How far ahead the limiter looks, in seconds. */
export const LOOKAHEAD_S = 0.005;
/** Time constant with which the limiter lets the level back up, in seconds. */
export const RELEASE_S = 0.25;

/** The volume a session starts at, and the one used when a stored volume is unusable. */
export const DEFAULT_VOLUME = 0.4;
/**
 * The gain of the floor: in a session, a copy of the limited sound that always reaches the
 * output, past the fade, the mute and the volume. One millionth, 120 dB down: with the ceiling at 0.7079 its
 * peak is 123 dB below full scale, under the noise of any converter and, on headphones that
 * give 130 dB SPL at full scale, 7 dB SPL at the very most. It is there because the web view
 * holds back the audio of a hidden page whose output is exactly zero when the Mac is busy;
 * with the floor, a muted session's sound stays in step with the clock.
 */
export const FLOOR_GAIN = 1e-6;

/**
 * A slider position from anything at all (a settings file, for example), as `normalise`
 * repairs settings: a number is held to 0 to 1; anything that is not a finite number (null,
 * a missing value, NaN, text) becomes DEFAULT_VOLUME.
 */
export const repairVolume = (v) =>
  typeof v === "number" && Number.isFinite(v) ? Math.max(0, Math.min(1, v)) : DEFAULT_VOLUME;

/** The gain of the volume control at slider position `v`: never above 1, never NaN. */
export const volumeGain = (v) => repairVolume(v) ** 1.5;

/** Fade in at the start of a session, in seconds. */
export const FADE_IN_S = 3;
/** Fade out at the end of a session, in seconds. */
export const FADE_OUT_S = 1.5;
/** Fade out when the link to the headset is lost, and back in when it returns, in seconds. */
export const FADE_LOST_S = 2;
