// The five areas of the brain view, in the order of the weights file, and the share of a
// band in each area's row of a per-second line.

/** The ids of the areas. They are internal and never shown: see `areaName` in wording.js. */
export const AREA_ORDER = ["left_upper", "right_upper", "left_lower", "right_lower", "middle"];

const BAND_COLUMN = { theta: 0, alpha: 1, beta: 2 };

/**
 * The share of `band` (`theta`, `alpha` or `beta`) in each area: the band's power divided by
 * the larger of the row's total and the sum of its three bands, 0 when that is not above 0.
 * `null` when the line has no area values.
 */
export function areaShares(areas, band) {
  if (!Array.isArray(areas)) return null;
  const column = BAND_COLUMN[band];
  return areas.map((row) => {
    const whole = Math.max(row[3], row[0] + row[1] + row[2]);
    return whole > 0 ? row[column] / whole : 0;
  });
}
