// One line that stands for a stretch of a session in the brain view: the mean over its
// seconds of each band's share in each area (every second weighs the same, however strong
// its signal), the mean of each link's value over the windows of the stretch, and a link
// counted as drawn when more than half of those windows drew it.

const BANDS = ["theta", "alpha", "beta"];

/**
 * The mean line of `lines`, or null when none of them holds area values. `windows` is the
 * number of link windows that went into it, `seconds` the number of lines with areas.
 */
export function meanLine(lines) {
  let areas = null;
  let seconds = 0;
  const sums = Object.fromEntries(BANDS.map((band) => [band, [0, 0, 0, 0, 0, 0]]));
  const drawn = Object.fromEntries(BANDS.map((band) => [band, [0, 0, 0, 0, 0, 0]]));
  let windows = 0;
  for (const line of lines) {
    if (Array.isArray(line.areas)) {
      if (areas === null) areas = line.areas.map(() => [0, 0, 0]);
      // As `areaShares` divides: by the larger of the row's total and the sum of its bands.
      line.areas.forEach((area, i) => {
        const whole = Math.max(area[3], area[0] + area[1] + area[2]);
        if (whole > 0) for (let j = 0; j < 3; j += 1) areas[i][j] += area[j] / whole;
      });
      seconds += 1;
    }
    if (line.links) {
      windows += 1;
      for (const band of BANDS) {
        line.links.value[band].forEach((value, pair) => (sums[band][pair] += value));
        line.links.drawn[band].forEach((on, pair) => (drawn[band][pair] += on ? 1 : 0));
      }
    }
  }
  if (areas === null) return null;
  const links =
    windows > 0
      ? {
          window_end_s: 1,
          value: Object.fromEntries(BANDS.map((band) => [band, sums[band].map((sum) => sum / windows)])),
          drawn: Object.fromEntries(BANDS.map((band) => [band, drawn[band].map((n) => n * 2 > windows)])),
          drawn_windows: drawn,
        }
      : null;
  // Each row as `areaShares` reads one: the three mean shares and a total of 1.
  return { second: 1, areas: areas.map((area) => [...area.map((sum) => sum / seconds), 1]), links, seconds, windows };
}
