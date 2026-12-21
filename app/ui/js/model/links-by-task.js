// The links of a saved session, for the Network screen: every window as it was computed,
// a pair's mean in each task stretch, and the session's mean for the brain view.
import { areaShares } from "./areas.js";
import { meanLine } from "./session-mean.js";
import { stretchAt } from "./tally.js";

/** One entry per line that carries links: `{ window_end_s, value, drawn }`. */
export function linkWindows(lines) {
  const out = [];
  for (const line of lines) {
    if (line?.links) out.push({ window_end_s: line.links.window_end_s, value: line.links.value, drawn: line.links.drawn });
  }
  return out;
}

/**
 * The mean of `pair`'s value in `band` over the windows of each stretch: a window belongs
 * to the stretch its end falls in. `mean` is null for a stretch without windows.
 */
export function meanByStretch(windows, stretches, band, pair) {
  const sums = stretches.map(() => 0);
  const counts = stretches.map(() => 0);
  if (stretches.length) {
    for (const w of windows) {
      const i = stretchAt(stretches, w.window_end_s);
      sums[i] += w.value[band][pair];
      counts[i] += 1;
    }
  }
  return stretches.map((stretch, i) => ({ label: stretch.label ?? null, mean: counts[i] ? sums[i] / counts[i] : null, windows: counts[i] }));
}

/**
 * The session's mean in `band`: the share of each area and, for each pair, the mean value
 * and whether more than half of the windows drew it. Null parts where the lines hold none.
 */
export function sessionMean(lines, band) {
  const mean = meanLine(lines);
  if (!mean) return { shares: null, links: null };
  return {
    shares: areaShares(mean.areas, band),
    links: mean.links ? { values: mean.links.value[band], shown: mean.links.drawn[band], windows: mean.windows } : null,
  };
}
