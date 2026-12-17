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

/** The gain of the volume control at slider position `v` (0 to 1). */
export const volumeGain = (v) => Math.max(0, Math.min(1, v)) ** 1.5;

/** Fade in at the start of a session, in seconds. */
export const FADE_IN_S = 3;
/** Fade out at the end of a session, in seconds. */
export const FADE_OUT_S = 1.5;
/** Fade out when the link to the headset is lost, and back in when it returns, in seconds. */
export const FADE_LOST_S = 2;
