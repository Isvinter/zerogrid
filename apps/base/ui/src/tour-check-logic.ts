// What "Touren prüfen" shows: the groups and their rows, which of them have a
// tick, all its texts, and when another check is due. Pure and without the DOM.

// No run-time imports, so `node --test` can load it. The page hands over its
// `t` and its locale once (`speakWith`), so the texts stay in `de.ts`.

import type { Activity, Hint, Suspect, SyncStates, TourCheck } from "./api";
import type { MessageKey } from "./i18n";
import type { TourItem } from "./tour-filter";

type Say = (key: MessageKey, values?: Record<string, string | number>) => string;
let say: Say = (key) => key;
let locale: () => string = () => "de";

export function speakWith(texts: Say, inLocale: () => string): void {
  say = texts;
  locale = inLocale;
}

const number = (value: number, digits = 0): string =>
  value.toLocaleString(locale(), { minimumFractionDigits: digits, maximumFractionDigits: digits });

// --- groups and ticks -----------------------------------------------------------

/** The groups in the order they are shown in. */
export const HINTS: Hint[] = ["longboard", "bike", "car", "partly_car"];

/** The sport the button of a group gives; a drive is deleted, or left as it is. */
export const SPORT_OF: Partial<Record<Hint, Activity>> = { longboard: "longboard", bike: "bike" };

export interface GroupRow {
  suspect: Suspect;
  /** `null` where nothing is to be ticked. */
  ticked: boolean | null;
}

export interface Group {
  hint: Hint;
  /** Newest first, as the check has them. */
  rows: GroupRow[];
  /** The tours its button changes. */
  ticked: string[];
}

/** The groups that are shown: those with rows, and always the first, for its date. `untouched`: the tours without a tick. */
export function groups({ suspects }: Pick<TourCheck, "suspects">, untouched: ReadonlySet<string>): Group[] {
  return HINTS.map((hint): Group => {
    const ticks = SPORT_OF[hint] !== undefined;
    const rows = suspects
      .filter((suspect) => suspect.hint === hint)
      .map((suspect) => ({ suspect, ticked: ticks ? !untouched.has(suspect.id) : null }));
    return { hint, rows, ticked: rows.filter((row) => row.ticked).map((row) => row.suspect.id) };
  }).filter(({ hint, rows }) => hint === "longboard" || rows.length > 0);
}

/** A tick answers the question of its group: in another one the tour begins anew. */
export const tickKey = ({ hint, id }: Pick<Suspect, "hint" | "id">): string => `${hint} ${id}`;

/**
 * The tours without a tick after a check. `before` has what the user ticked
 * (`true`) or took away, by `tickKey`; the others have one from the start,
 * except for longboard tours stored as rides: somebody chose that sport.
 */
export function keepTicks(before: ReadonlyMap<string, boolean>, after: Suspect[]): Set<string> {
  const ticked = (suspect: Suspect) => before.get(tickKey(suspect)) ?? !(suspect.hint === "longboard" && suspect.activity === "bike");
  return new Set(after.filter((suspect) => !ticked(suspect)).map(({ id }) => id));
}

// --- texts ----------------------------------------------------------------------

const counted = (key: string, count: number): string =>
  say(`${key}.${count === 1 ? "one" : "many"}` as MessageKey, { count: number(count) });

/** Without decimals from 10 km on; without the unit. */
export function kilometres(metres: number): string {
  const km = metres / 1000;
  return number(km, km < 9.95 ? 1 : 0);
}

/** The sport it is stored with, and what does not fit it. */
export function rowFacts({ hint, activity, distance_m, median_kmh, car_m }: Suspect): string {
  const pace =
    hint === "car" || hint === "partly_car"
      ? say("tours.check.fast", { part: kilometres(car_m), all: kilometres(distance_m) })
      : say(hint === "longboard" ? "tours.check.flat" : "tours.check.pace", { speed: number(median_kmh) });
  return `${say(`activity.${activity}`)} · ${pace}`;
}

/** "Vielleicht Rad (8)"; without a number if there are none. */
export function groupTitle(hint: Hint, count: number): string {
  const title = say(`tours.check.group.${hint}`);
  return count === 0 ? title : `${title} (${number(count)})`;
}

/** "22 zu Longboard ändern"; with none ticked it says what it would do. */
export function changeText(hint: "longboard" | "bike", count: number): string {
  return say(`tours.check.change.${hint}${count === 0 ? "" : ".count"}`, { count: number(count) });
}

/** "Geprüft: 429 Touren" */
export const checkedLine = (count: number): string => counted("tours.check.checked", count);

/** The tours whose points are not here; nothing if there are none. */
export const waitingLine = (count: number): string => (count === 0 ? "" : counted("tours.check.waiting", count));

// --- "Longboard seit" -------------------------------------------------------------

/** What stands in the date field: a day, none, or something that is not sent. */
export type GivenDay = { day: string | null } | { wrong: MessageKey };

/** `half`: only a part of it is typed, and it has no value. Days are `YYYY-MM-DD`. */
export function dayGiven(value: string, half: boolean, today: string): GivenDay {
  if (value === "" && !half) return { day: null };
  const time = /^\d{4}-\d{2}-\d{2}$/.test(value) ? Date.parse(`${value}T00:00:00Z`) : NaN;
  // Days such as 02-30 may become others.
  const real = !Number.isNaN(time) && new Date(time).toISOString().startsWith(value);
  if (!real || value < "2000-01-01") return { wrong: "tours.check.since.invalid" };
  return value > today ? { wrong: "tours.check.since.future" } : { day: value };
}

/**
 * Why there is no longboard tour. `since`: the date as stored, `undefined` if
 * that is not known; `reckoned`: the one of the check that is shown.
 */
export function dateNote(now: { rows: number; since: string | null | undefined; reckoned: string | null; busy: boolean }): string {
  const { rows, since, reckoned, busy } = now;
  if (rows > 0 || since === undefined) return "";
  if (since === null) return say("tours.check.since.none");
  if (since === reckoned) return say("tours.check.since.nothing");
  return busy ? say("tours.check.running") : "";
}

// --- another check ------------------------------------------------------------------

/** What a check depends on: which tours there are, their sports and their points. Names and photos do not count. */
export function toursKey(items: TourItem[], states: SyncStates): string {
  const tours = items.filter(({ record }) => record.activity !== "flight");
  const parts = tours.map(({ record: { id, activity, started_at_ms, ended_at_ms, stats }, activities }) => {
    // With points that are not here yet it waits; a missing photo hides that they came, see `toursTaken`.
    const waits = states[id] === "incomplete";
    return JSON.stringify([id, activity, activities, started_at_ms, ended_at_ms, stats?.distance_m ?? null, waits]);
  });
  return parts.sort().join();
}

/**
 * The rows taken away before a check knows of it, as with "Stimmt so". They
 * stay away until one is shown that began afterwards.
 */
export class Gone {
  /** The number of the last check begun when it was stored; `Infinity` while it is being stored. */
  private readonly since = new Map<string, number>();
  private last = 0;

  /** A check begins; returns its number. */
  begin(): number {
    return ++this.last;
  }

  /** Check `check` is shown. */
  known(check: number): void {
    for (const [id, last] of this.since) if (last < check) this.since.delete(id);
  }

  /** Taken away while it is being stored. */
  hide(id: string): void {
    this.since.set(id, Infinity);
  }

  stored(id: string): void {
    this.since.set(id, this.last);
  }

  /** It was not stored. */
  back(id: string): void {
    this.since.delete(id);
  }

  has(id: string): boolean {
    return this.since.has(id);
  }

  clear(): void {
    this.since.clear();
  }
}

/** Longer than a double click (400 ms in GTK). */
const AWAY_MS = 700;

/** After a click took its row away, the second click of a double click must not meet what moved there. */
export class ClickedAway {
  private until = -Infinity;

  /** At `now` a click took something away. */
  gone(now: number): void {
    this.until = now + AWAY_MS;
  }

  /** Whether a click at `now` counts for nothing. `detail` is that of its event: which click in a row it is, 0 for a key. */
  meets(detail: number, now: number): boolean {
    return detail >= 2 && now <= this.until;
  }
}
