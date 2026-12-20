/** Presentation of numbers and dates. Values come from the core as SI units. */
import type { TrackStats } from "./api";
import type { Words } from "./body-logic";
import { currentLocale, t, type MessageKey } from "./i18n";
import { localDay } from "./tour-filter";

export { weight } from "./gear-logic";

const number = (value: number, digits: number): string =>
  value.toLocaleString(currentLocale(), { minimumFractionDigits: digits, maximumFractionDigits: digits });

export function distance(metres: number): string {
  return metres < 1000 ? `${number(metres, 0)} m` : `${number(metres / 1000, 2)} km`;
}

/** A distance always in kilometres, such as "0,85 km". */
export function kilometres(metres: number): string {
  return `${number(metres / 1000, 2)} km`;
}

/** A number and its unit apart, such as `{ value: "1.640", unit: "km" }`, for tiles that show the unit small. */
export interface Amount {
  value: string;
  /** Empty for a plain count. */
  unit: string;
}

/** "Übernommen von Anna" for something taken over from a message (`taken_from`), without a name if it is not known; `null` for one's own. */
export function originText(takenFrom: string | null): string | null {
  if (takenFrom === null) return null;
  const name = takenFrom.trim();
  return name === "" ? t("messages.taken") : t("origin.from", { name });
}

const joined = ({ value, unit }: Amount): string => (unit ? `${value} ${unit}` : value);

/** A sum of kilometres: whole from 100 km on, such as "1.640 km", else "12,3 km". */
export function totalKilometres(metres: number): string {
  return joined(totalKilometresAmount(metres));
}

/** `totalKilometres` as number and unit. */
export function totalKilometresAmount(metres: number): Amount {
  const km = metres / 1000;
  return { value: number(km, Math.abs(km) < 100 ? 1 : 0), unit: "km" };
}

/** The texts and the locale for the lines of `body-logic.ts`, whose numbers are written as `whole` writes them. */
export function bodyWords(): Words {
  return { say: t, locale: currentLocale() };
}

/** A whole number with thousands separators, such as "12.500". */
export function whole(value: number): string {
  return number(value, 0);
}

export function duration(seconds: number): string {
  const s = Math.round(seconds);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${Math.floor(s / 3600)}:${pad(Math.floor(s / 60) % 60)}:${pad(s % 60)}`;
}

/** A travel time such as "2:05 h". */
export function hours(seconds: number): string {
  return joined(hoursAmount(seconds));
}

/** `hours` as number and unit. */
export function hoursAmount(seconds: number): Amount {
  const minutes = Math.round(seconds / 60);
  return { value: `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, "0")}`, unit: "h" };
}

/** The minutes of a time such as "2:05"; `null` if it is not one. */
export function parseHours(text: string): number | null {
  const parts = /^(\d{1,6}):([0-5]\d)$/.exec(text.trim());
  return parts ? Number(parts[1]) * 60 + Number(parts[2]) : null;
}

/** The local time of day as a time field has it, such as "13:05" or "13:05:09". */
export function localTime(ms: number, seconds: boolean): string {
  const date = new Date(ms);
  const parts = [date.getHours(), date.getMinutes(), ...(seconds ? [date.getSeconds()] : [])];
  return parts.map((part) => String(part).padStart(2, "0")).join(":");
}

/**
 * When it is this local time, as from `localTime`, on the day `YYYY-MM-DD`: the
 * first time, if the clock goes back there; `null` if it never is.
 */
export function localInstant(date: string, time: string): number | null {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(date) || !/^\d{2}:\d{2}(:\d{2})?$/.test(time)) return null;
  const ms = new Date(`${date}T${time}`).getTime();
  // Days such as 02-31 may become others, and times that are left out later ones.
  return !Number.isNaN(ms) && localDay(ms) === date && localTime(ms, time.length > 5) === time ? ms : null;
}

export function speed(metresPerSecond: number): string {
  return `${number(metresPerSecond * 3.6, 1)} km/h`;
}

/** Climb with a plus, sink with a minus, such as "−2,1 m/s". */
export function climb(metresPerSecond: number): string {
  const size = number(Math.abs(metresPerSecond), 1);
  const sign = size === number(0, 1) ? "" : metresPerSecond > 0 ? "+" : "−";
  return `${sign}${size} m/s`;
}

export function elevation(metres: number | null): string {
  return joined(elevationAmount(metres));
}

/** `elevation` as number and unit; "–" without a unit if there is none. */
export function elevationAmount(metres: number | null): Amount {
  return metres === null ? { value: "–", unit: "" } : { value: number(metres, 0), unit: "m" };
}

/** Storage size in megabytes (or gigabytes from 1000 MB on). */
export function bytes(count: number): string {
  const mb = count / 1e6;
  return mb < 1000 ? `${number(mb, mb < 10 ? 1 : 0)} MB` : `${number(mb / 1000, 1)} GB`;
}

export function dateTime(ms: number): string {
  return new Date(ms).toLocaleString(currentLocale(), { dateStyle: "medium", timeStyle: "short" });
}

/** Label/value pairs of a statistics block, in display order. */
export function statsRows(s: TrackStats): [MessageKey, string][] {
  return [
    ["stats.distance", distance(s.distance_m)],
    ["stats.total_time", duration(s.total_time_s)],
    ["stats.moving_time", duration(s.moving_time_s)],
    ["stats.avg_speed", speed(s.avg_moving_speed_mps)],
    ["stats.max_speed", speed(s.max_speed_mps)],
    ["stats.ascent", elevation(s.ascent_m)],
    ["stats.descent", elevation(s.descent_m)],
    ["stats.elevation", `${elevation(s.min_ele_m)} / ${elevation(s.max_ele_m)}`],
  ];
}

export function renderStats(target: HTMLElement, stats: TrackStats | null): void {
  renderRows(target, stats ? statsRows(stats) : []);
}

/** Fills a statistics block with label/value pairs. */
export function renderRows(target: HTMLElement, rows: [MessageKey, string][]): void {
  target.replaceChildren(
    ...rows.map(([key, value]) => {
      const row = document.createElement("div");
      const label = document.createElement("dt");
      const data = document.createElement("dd");
      label.textContent = t(key);
      data.textContent = value;
      row.append(label, data);
      return row;
    }),
  );
}
