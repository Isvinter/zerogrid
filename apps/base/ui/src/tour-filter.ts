/**
 * Which tours and flights the list shows, their order, and the total of the
 * flights. Pure rules, without page or core. Whatever is damaged in an entry,
 * it has a day and a begin. Whether it is a flight, only its record says.
 */
import type { Activity, FlightEntry, StartValue, TrackRecord } from "./api";

export type KindFilter = "all" | Activity;
/** The range has both days in it; "" is open. */
export type Period = { kind: "all" | "this_year" | "last_year" } | { kind: "range"; from: string; to: string };

/** A line of the list. */
export interface TourItem {
  record: TrackRecord;
  /** Of its sections, without rests. */
  activities: Activity[];
  /** `null` for a tour, and for a flight without any data. */
  flight: FlightEntry | null;
}

export interface Totals {
  flights: number;
  seconds: number;
  /** The duration of some of them is not known. */
  atLeast: boolean;
  /** The starting value, if it is part of the total. */
  before: StartValue | null;
}

/** The years 1 to 9999, a day less at both ends for the time zones. */
const FIRST_MS = Date.parse("0001-01-02T00:00:00Z");
const LAST_MS = Date.parse("9999-12-30T00:00:00Z");

export function isFlight(record: TrackRecord): boolean {
  return record.activity === "flight";
}

/** Whether a time can be shown as a date. */
export function isUsable(ms: number | null | undefined): ms is number {
  return typeof ms === "number" && ms >= FIRST_MS && ms <= LAST_MS;
}

/** The local day of a usable time, `YYYY-MM-DD`. */
export function localDay(ms: number): string {
  const date = new Date(ms);
  const pad = (n: number, length: number) => String(n).padStart(length, "0");
  return `${pad(date.getFullYear(), 4)}-${pad(date.getMonth() + 1, 2)}-${pad(date.getDate(), 2)}`;
}

/** Local midnight of `YYYY-MM-DD`; `null` if there is no such day. */
function midnight(date: string): number | null {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(date)) return null;
  const ms = new Date(`${date}T00:00:00`).getTime();
  // Days such as 02-31 may become days of the next month.
  return isUsable(ms) && localDay(ms) === date ? ms : null;
}

/** Whether there is such a day, as `YYYY-MM-DD`. */
export function isDay(date: string): boolean {
  return midnight(date) !== null;
}

/** For sorting; a date without a time is local midnight. */
export function beginOf(item: TourItem): number {
  const { record } = item;
  const flight = isFlight(record) ? item.flight : null;
  if (isUsable(flight?.start_ms)) return flight.start_ms;
  const day = flight?.date ? midnight(flight.date) : null;
  return day ?? [record.started_at_ms, record.created_at_ms].find(isUsable) ?? 0;
}

/** The local day, `YYYY-MM-DD`; a date without a time as it is. */
export function dayOf(item: TourItem): string {
  return localDay(beginOf(item));
}

/** `today` is `YYYY-MM-DD`, as from `localDay`. */
export function matches(item: TourItem, kind: KindFilter, period: Period, today: string): boolean {
  return matchesKind(item, kind) && matchesPeriod(dayOf(item), period, today);
}

function matchesKind(item: TourItem, kind: KindFilter): boolean {
  if (kind === "all") return true;
  if (kind === "flight" || isFlight(item.record)) return kind === item.record.activity;
  return item.activities.includes(kind);
}

function matchesPeriod(day: string, period: Period, today: string): boolean {
  const year = Number(day.slice(0, 4));
  const thisYear = Number(today.slice(0, 4));
  switch (period.kind) {
    case "all":
      return true;
    case "this_year":
      return year === thisYear;
    case "last_year":
      return year === thisYear - 1;
    case "range":
      return (period.from === "" || period.from <= day) && (period.to === "" || day <= period.to);
  }
}

/** The confirmed flights of the period; with no limit, those of the starting value as well. */
export function totals(items: TourItem[], period: Period, today: string, start: StartValue): Totals {
  const counted = items.flatMap((item) =>
    item.flight?.confirmed && matches(item, "flight", period, today) ? [item.flight] : [],
  );
  const before = period.kind === "all" && start.flights > 0 ? start : null;
  return {
    flights: counted.length + (before?.flights ?? 0),
    seconds: counted.reduce((sum, flight) => sum + (flight.duration_s ?? 0), (before?.minutes ?? 0) * 60),
    atLeast: counted.some((flight) => flight.duration_s === null) || (before !== null && before.minutes === null),
    before,
  };
}
