// Seconds under each label, added up from the per-second lines. The page uses this only to
// show a session while it runs; the saved numbers are the backend's, and a check requires
// the two to agree.

const empty = () => ({
  focused: 0,
  calm: 0,
  neither: 0,
  no_reading: 0,
  baseline: 0,
  unassigned: 0,
  no_index: 0,
  longest_focused: 0,
  longest_calm: 0,
});

/** The label a line carries under `measure`: as the backend's `summary::category`. */
export function labelOf(line, measure) {
  if (measure === "own" && line.in_baseline === true) return "baseline";
  const label = measure === "own" ? line.state : line.app_state;
  return label === "focused" || label === "calm" || label === "neither" || label === "no_reading" ? label : "unassigned";
}

/** Whether a line has a value of `measure`. */
export const hasIndex = (line, measure) =>
  measure === "own" ? line.focus !== null && line.focus !== undefined : line.app !== null && line.app !== undefined;

/**
 * Seconds of `lines` under each label of `measure` (`app` or `own`), the seconds without a
 * value of it (`no_index`), and the longest runs of consecutive seconds focused and calm.
 */
export function tally(lines, measure) {
  const out = empty();
  let run = 0;
  let runLabel = null;
  let last = 0;
  for (const line of lines) {
    const label = labelOf(line, measure);
    out[label] += 1;
    if (!hasIndex(line, measure)) out.no_index += 1;
    // A second without a line between two lines breaks a run.
    const follows = line.second === last + 1;
    last = line.second;
    if (label === "focused" || label === "calm") {
      run = follows && runLabel === label ? run + 1 : 1;
      runLabel = label;
      const key = `longest_${label}`;
      if (run > out[key]) out[key] = run;
    } else {
      run = 0;
      runLabel = null;
    }
  }
  return out;
}

/** The index of the stretch that holds session time `t`: the last that starts at or before it. */
export function stretchAt(stretches, t) {
  let found = 0;
  for (let i = 0; i < stretches.length; i += 1) {
    if (stretches[i].start_s <= t) found = i;
    else break;
  }
  return found;
}

/**
 * The tally of each task stretch. The line of second `n` belongs to the stretch that holds
 * session time `n − 1`. `seconds` is the number of its lines.
 */
export function byStretch(lines, stretches, measure) {
  const parts = stretches.map(() => []);
  if (stretches.length) for (const line of lines) parts[stretchAt(stretches, line.second - 1)].push(line);
  return stretches.map((stretch, i) => ({ label: stretch.label ?? null, seconds: parts[i].length, ...tally(parts[i], measure) }));
}

/**
 * The value of each second for the chart of a session of `kind`: for `own` the kind's z, for
 * `app` the kind's ratio with `clean` from `app_clean`. A second without one has `null`.
 */
export function trace(lines, kind, measure) {
  const own = kind === "meditation" ? "calm_z" : "focus_z";
  const app = kind === "meditation" ? "calm" : "focus";
  return lines.map((line) => {
    if (measure === "own") {
      const z = line[own];
      return { second: line.second, value: typeof z === "number" ? z : null, clean: true };
    }
    const value = line.app ? line.app[app] : null;
    return { second: line.second, value: typeof value === "number" ? value : null, clean: line.app_clean === true };
  });
}
