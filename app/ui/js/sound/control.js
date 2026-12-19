// The control value: one number from 0 to 1 that the sound follows, computed from the numbers
// the backend sends once a second. It is a position against this session's own baseline:
// 0.5 at the baseline, the full range across three baseline standard deviations either way.
// It is a number computed from the signal; it does not say what state anyone is in.

/** Which index each session kind follows. */
const Z_OF_KIND = { focus: "focus_z", meditation: "calm_z" };

/**
 * The control value for one `metrics` payload in a session of `kind`, or null when there is no
 * reading: during the baseline, when the second had no usable signal, when the index is
 * missing or not a finite number, or for a kind that has no sound.
 */
export function controlFromMetrics(metrics, kind) {
  const name = Z_OF_KIND[kind];
  if (!name || metrics === null || typeof metrics !== "object") return null;
  if (metrics.in_baseline === true || metrics.state === "no_reading") return null;
  const z = metrics[name];
  if (typeof z !== "number" || !Number.isFinite(z)) return null;
  return Math.max(0, Math.min(1, 0.5 + z / 6));
}
