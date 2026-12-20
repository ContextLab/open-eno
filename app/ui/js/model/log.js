// The work log: the task stretches of the saved sessions, by week, day and label. Every
// number is added up from the counts the backend gives for each stretch
// (`entry.stretches[].state`); a stretch belongs to the day and the week it began in, in the
// computer's time zone. Weeks begin on Monday.

const STATES = ["focused", "calm", "neither", "no_reading", "baseline"];

/** The week that holds `unix`: its first moment and the first moment of each of its days. */
export function weekOf(unix) {
  const d = new Date(unix * 1000);
  const back = (d.getDay() + 6) % 7;
  const days = [];
  // Built from calendar days, so that a day of 23 or 25 hours is still one day.
  for (let i = 0; i <= 7; i += 1) days.push(new Date(d.getFullYear(), d.getMonth(), d.getDate() - back + i).getTime() / 1000);
  return { start_unix: days[0], end_unix: days[7], days: days.slice(0, 7) };
}

/** The week `n` weeks after `week` (before, when negative). */
export function weekAfter(week, n = 1) {
  const d = new Date(week.start_unix * 1000);
  return weekOf(new Date(d.getFullYear(), d.getMonth(), d.getDate() + 7 * n, 12).getTime() / 1000);
}

/** The stretches of `entries` that began in `week`, each with its entry and its day (0 is Monday). */
export function stretchesIn(entries, week) {
  const out = [];
  for (const entry of entries) {
    for (const stretch of entry.stretches ?? []) {
      const began = entry.started_unix + stretch.start_s;
      if (began < week.start_unix || began >= week.end_unix) continue;
      let day = 0;
      for (let i = 0; i < 7; i += 1) if (began >= week.days[i]) day = i;
      out.push({ entry, stretch, began, day });
    }
  }
  return out;
}

/** Seconds under each label of `measure` on each day of `week`. */
export function byDay(entries, week, measure) {
  const days = week.days.map(() => Object.fromEntries(STATES.map((name) => [name, 0])));
  for (const { stretch, day } of stretchesIn(entries, week)) for (const name of STATES) days[day][name] += stretch.state[measure][name] ?? 0;
  return days;
}

/** For each task label of `week`, in the order they first appear: its time and its seconds focused and calm. */
export function byLabel(entries, week, measure) {
  const found = new Map();
  const inOrder = stretchesIn(entries, week).sort((a, b) => a.began - b.began);
  for (const { stretch } of inOrder) {
    const label = stretch.label ?? null;
    if (!found.has(label)) found.set(label, { label, seconds: 0, focused: 0, calm: 0 });
    const row = found.get(label);
    row.seconds += stretch.end_s - stretch.start_s;
    row.focused += stretch.state[measure].focused;
    row.calm += stretch.state[measure].calm;
  }
  return [...found.values()];
}

/**
 * One row for each stretch of `week`, newest first; with `label` given (a text, or null for
 * the stretches without a task), only the stretches of that label. `undefined` means all.
 */
export function rows(entries, week, label = undefined, measure = "app") {
  return stretchesIn(entries, week)
    .filter(({ stretch }) => label === undefined || (stretch.label ?? null) === label)
    .sort((a, b) => b.began - a.began)
    .map(({ entry, stretch, began, day }) => ({
      id: entry.id,
      started_unix: began,
      day,
      kind: entry.kind,
      label: stretch.label ?? null,
      seconds: stretch.end_s - stretch.start_s,
      focused: stretch.state[measure].focused,
      calm: stretch.state[measure].calm,
      unfinished: !entry.finished,
      // What the session file says there is to know, and what went wrong while saving.
      note: [entry.note, entry.save_error].filter(Boolean).join(" ") || null,
      unrecorded_parts: entry.unrecorded_parts ?? 0,
    }));
}
