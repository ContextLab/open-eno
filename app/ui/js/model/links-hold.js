// Which links the brain view shows at a second. A link's value is computed every five
// seconds; a pair that is drawn in one window and not in the next would flicker, so a pair
// stays shown for a while after the last window that drew it.

/** How long after a window that drew a pair the pair stays shown, in seconds. */
export const HOLD_S = 10;

/**
 * The links of the lines up to second `t`, for `band`: a pair is shown when a window ending
 * in `t − 10` to `t` drew it, and carries the value of the newest such window. A pair that is
 * not shown carries the value of the newest window up to `t`. `values` is null before the
 * first line with links.
 */
export function heldLinks(lines, t, band) {
  const shown = [false, false, false, false, false, false];
  let values = null;
  let newest = null;
  const held = [null, null, null, null, null, null];
  for (const line of lines) {
    const links = line?.links;
    if (!links) continue;
    const end = links.window_end_s;
    if (end > t) continue;
    if (newest === null || end >= newest) {
      newest = end;
      values = [...links.value[band]];
    }
    if (end < t - HOLD_S) continue;
    links.drawn[band].forEach((drawn, pair) => {
      if (!drawn) return;
      if (held[pair] === null || end >= held[pair].end) held[pair] = { end, value: links.value[band][pair] };
    });
  }
  if (values !== null) {
    held.forEach((h, pair) => {
      if (!h) return;
      shown[pair] = true;
      values[pair] = h.value;
    });
  }
  return { shown, values, newest_window_end_s: newest };
}
