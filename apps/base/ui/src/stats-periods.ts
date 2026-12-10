// The time boundaries of the statistics: which period, which period before it
// and which bars a choice of the page asks for. Pure and without the DOM, so
// `node --test` can import it: no runtime imports and no enums.
//
// Every boundary is a local midnight made with `new Date(y, m, d)`, never by
// adding days in milliseconds: a day with a change of summer time has 23 or
// 25 hours.

import type { Span, StatsMetric, StatsQuery } from "./api";

export type PeriodChoice = { kind: "weeks" } | { kind: "year"; year: number } | { kind: "all" };
export type Metric = StatsMetric;

/** Calendar days of "weeks", today included. */
const WEEKS_DAYS = 28;

/** Local calendar day of `date` as `YYYY-MM-DD` (as `localDay` in `tour-filter.ts`). */
function dayOf(date: Date): string {
  const pad = (n: number, length: number) => String(n).padStart(length, "0");
  return `${pad(date.getFullYear(), 4)}-${pad(date.getMonth() + 1, 2)}-${pad(date.getDate(), 2)}`;
}

function span(from: Date, to: Date): Span {
  return { from_ms: from.getTime(), to_ms: to.getTime(), from_day: dayOf(from), to_day: dayOf(to) };
}

/** Local midnight of the day `offset` days after the day of `now`. */
function dayStart(now: Date, offset: number): Date {
  return new Date(now.getFullYear(), now.getMonth(), now.getDate() + offset);
}

/** Like `span`, with both ends no later than `end`: a span that would begin
 * after it is empty (`from == to == end`). */
function spanUntil(from: Date, to: Date, end: Date): Span {
  const until = (date: Date) => (date.getTime() > end.getTime() ? end : date);
  return span(until(from), until(to));
}

/** Where the statistics of `year` end: tomorrow's local midnight for the
 * current year, so that a section dated in the future does not count, else
 * the end of the year. */
function yearEnd(year: number, now: Date): Date {
  return year === now.getFullYear() ? dayStart(now, 1) : new Date(year + 1, 0, 1);
}

function yearSpan(year: number, end?: Date): Span {
  const from = new Date(year, 0, 1);
  const to = new Date(year + 1, 0, 1);
  return end ? spanUntil(from, to, end) : span(from, to);
}

/** The years of "all": from `firstYear` to the current one; only the current
 * one if `firstYear` is later or not a number. */
function years(now: Date, firstYear: number): number[] {
  const current = now.getFullYear();
  const first = Number.isFinite(firstYear) && firstYear <= current ? Math.trunc(firstYear) : current;
  const out: number[] = [];
  for (let year = first; year <= current; year++) out.push(year);
  return out;
}

/** The first day of each bar of "weeks", oldest first. */
function weekDays(now: Date): Date[] {
  const out: Date[] = [];
  for (let i = 1 - WEEKS_DAYS; i <= 0; i++) out.push(dayStart(now, i));
  return out;
}

/** Period, previous period and bars for a choice; `now` and `firstYear` come from outside. */
export function queryFor(choice: PeriodChoice, metric: Metric, now: Date, firstYear: number): StatsQuery {
  switch (choice.kind) {
    case "weeks": {
      const begin = dayStart(now, 1 - WEEKS_DAYS);
      return {
        period: span(begin, dayStart(now, 1)),
        previous: span(dayStart(now, 1 - 2 * WEEKS_DAYS), begin),
        bars: weekDays(now).map((day) => span(day, new Date(day.getFullYear(), day.getMonth(), day.getDate() + 1))),
        metric,
      };
    }
    case "year": {
      // Months not begun yet keep their bar, empty.
      const year = choice.year;
      const end = yearEnd(year, now);
      const bars: Span[] = [];
      for (let month = 0; month < 12; month++) {
        bars.push(spanUntil(new Date(year, month, 1), new Date(year, month + 1, 1), end));
      }
      return { period: yearSpan(year, end), previous: yearSpan(year - 1), bars, metric };
    }
    case "all":
      return {
        period: null,
        previous: null,
        bars: years(now, firstYear).map((year) => yearSpan(year, yearEnd(year, now))),
        metric,
      };
  }
}

/** One label per bar of `queryFor`: the day of the month for "weeks", the
 * month for "year" (from `monthNames`, January first), the year for "all". */
export function barLabels(
  choice: PeriodChoice,
  now: Date,
  firstYear: number,
  monthNames: readonly string[],
): string[] {
  switch (choice.kind) {
    case "weeks":
      return weekDays(now).map((day) => String(day.getDate()));
    case "year":
      return Array.from({ length: 12 }, (_, month) => monthNames[month] ?? String(month + 1));
    case "all":
      return years(now, firstYear).map(String);
  }
}
