// How numbers, lengths and dates are written. English, in the computer's time zone.
import { WORDS } from "./wording.js";

const F = WORDS.format;
const two = (n) => String(n).padStart(2, "0");

/** A length in seconds as a clock: `12:48`, `1:22:10`. */
export function clock(seconds) {
  const s = Math.max(0, Math.floor(Number(seconds) || 0));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  return h > 0 ? `${h}:${two(m)}:${two(s % 60)}` : `${m}:${two(s % 60)}`;
}

/** A length in seconds in words: `40 s`, `9 min 40 s`, `2 h 35 min`. */
export function span(seconds) {
  const s = Math.max(0, Math.round(Number(seconds) || 0));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  if (h > 0) return `${h} ${F.hours} ${m} ${F.minutes}`;
  if (m > 0) return `${m} ${F.minutes} ${s % 60} ${F.seconds}`;
  return `${s} ${F.seconds}`;
}

/** The day of a time in seconds since 1970: `Mon 14 Dec 2026`. */
export function day(unix) {
  const d = new Date(unix * 1000);
  return `${F.days[d.getDay()]} ${d.getDate()} ${F.months[d.getMonth()]} ${d.getFullYear()}`;
}

/** The time of day: `10:05`. */
export function time(unix) {
  const d = new Date(unix * 1000);
  return `${two(d.getHours())}:${two(d.getMinutes())}`;
}

/** The day as `2026-12-14`, in the computer's time zone. */
export function isoDay(unix) {
  const d = new Date(unix * 1000);
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;
}

/** `part` of `whole` as a percentage: `78 %`, or a dash when `whole` is 0. */
export function share(part, whole) {
  if (!(whole > 0)) return F.none;
  return `${Math.round((100 * part) / whole)} ${F.percent}`;
}

/** A share from 0 to 1 as a percentage. */
export const percent = (value) => `${Math.round(100 * value)} ${F.percent}`;

/** The last component of a path: the only part of the sessions folder a screen shows. */
export function lastFolder(path) {
  if (typeof path !== "string") return "";
  const parts = path.split(/[\\/]/).filter((part) => part.length > 0);
  return parts.length ? parts[parts.length - 1] : "";
}

/** A count with thin grouping: `75 000`. */
export function count(n) {
  return String(Math.round(Number(n) || 0)).replace(/\B(?=(\d{3})+(?!\d))/g, " ");
}
