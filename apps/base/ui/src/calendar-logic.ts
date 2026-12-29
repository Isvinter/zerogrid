// What a photo calendar says and decides on the page. Pure and without the DOM.

// No run-time imports, so `node --test` can load it. The page hands over its
// `t` and its language once (`speakWith`), so the texts stay in `de.ts`.

import type { CalendarAsked, CalendarCheck, CalendarEntry, CalendarPage, CalendarPeriod, CalendarSources, Holidays, MadeCalendar, YearMonth } from "./api";
import type { MessageKey } from "./i18n";

type Say = (key: MessageKey, values?: Record<string, string | number>) => string;
let say: Say = (key) => key;
let locale: () => string = () => "de";

export function speakWith(texts: Say, inLocale: () => string): void {
  say = texts;
  locale = inLocale;
}

const whole = (n: number): string => new Intl.NumberFormat(locale(), { maximumFractionDigits: 0 }).format(n);
const listed = (parts: string[]): string => new Intl.ListFormat(locale(), { type: "conjunction" }).format(parts);

/** `key` for one or for many. */
function counted(key: string, n: number, values: Record<string, string | number> = {}): string {
  return say(`${key}.${n === 1 ? "one" : "many"}` as MessageKey, { ...values, n: whole(n) });
}

/** "März"; `month` from 1. */
export const monthName = (month: number): string =>
  new Intl.DateTimeFormat(locale(), { month: "long", timeZone: "UTC" }).format(Date.UTC(2028, month - 1, 1));

/** "Juni 2026". */
export const monthText = ([year, month]: YearMonth): string => `${monthName(month)} ${year}`;

/** The twelve months from `first` on. */
export function spanText([year, month]: YearMonth): string {
  const [from, to] = [monthName(month), monthName(((month + 10) % 12) + 1)];
  return month === 1 ? say("calendars.span.year", { from, to, year }) : say("calendars.span", { from: `${from} ${year}`, to: `${to} ${year + 1}` });
}

// --- the form -------------------------------------------------------------------

/** Where a new calendar begins: next January. */
export const firstOfNew = (today: Date): YearMonth => [today.getFullYear() + 1, 1];

/** The years a calendar can begin in, and the one that was asked for. */
export function yearChoices(today: Date, asked: number): number[] {
  const years = Array.from({ length: 6 }, (_, i) => today.getFullYear() + i);
  return years.includes(asked) ? years : [...years, asked].sort((a, b) => a - b);
}

/** The title Base gives: "2028", or "2027/28" if the twelve months lie in two years. */
export const titleFor = ([year, month]: YearMonth): string =>
  month === 1 ? String(year) : `${year}/${String((year + 1) % 100).padStart(2, "0")}`;

/** As many characters the title and the line below it can have (`calendar_too_long`). */
export const MOST_TEXT = 80;

/** Which line is too long; `null`: none. */
export function textProblem(title: string, below: string): "title" | "below" | null {
  const long = (text: string) => [...text.trim()].length > MOST_TEXT;
  return long(title) ? "title" : long(below) ? "below" : null;
}

/** The last 12 months, the last 3 years, all, or from one year to another. */
export type PeriodChoice = "year" | "three" | "all" | "years";

/** The four digits of a year Base knows, or `null`. */
export function yearOf(typed: string): number | null {
  const year = /^\s*(\d{4})\s*$/.exec(typed)?.[1];
  return year !== undefined && Number(year) >= 1900 && Number(year) <= 2100 ? Number(year) : null;
}

/** The period that was chosen, or which of the two years is none. */
export function periodOf(choice: PeriodChoice, from: string, to: string): { period: CalendarPeriod } | { problem: "from" | "to" } {
  if (choice === "all") return { period: "all" };
  if (choice !== "years") return { period: { months: choice === "year" ? 12 : 36 } };
  const [first, last] = [yearOf(from), yearOf(to)];
  if (first === null) return { problem: "from" };
  if (last === null) return { problem: "to" };
  return { period: { years: [Math.min(first, last), Math.max(first, last)] } };
}

/** What `periodOf` made a period of. */
export function choiceOf(period: CalendarPeriod): { choice: PeriodChoice; years: [number, number] | null } {
  if (period === "all") return { choice: "all", years: null };
  if ("years" in period) return { choice: "years", years: period.years };
  return { choice: period.months > 12 ? "three" : "year", years: null };
}

/** What the fields begin with: presets, or what `asked` has. `below` `null`: the line Base gives. */
export function presetsOf(asked: CalendarAsked | null, today: Date) {
  const first = asked?.order.first ?? firstOfNew(today);
  const { choice, years } = choiceOf(asked?.period ?? { months: 12 });
  const title = asked?.order.title ?? titleFor(first);
  return {
    first,
    choice,
    years: years ?? [today.getFullYear() - 2, today.getFullYear()],
    title,
    /** The title is the user's, and does not follow the start. */
    typed: title !== titleFor(first),
    below: asked?.order.below ?? null,
  };
}

/** The folders, their names by id, and the persons there are to choose from; `null`: they could not be read. */
export interface Offer {
  folders: ReadonlyMap<string, string> | null;
  persons: readonly { id: string; name: string }[] | null;
}

/** What is chosen of an offer. */
export interface Ticked {
  tours: boolean;
  folders: Set<string>;
  persons: Set<string>;
}

/** What is chosen at first: all sources and nobody, or what `asked` has, as far as it is still there. */
export function tickedOf(asked: CalendarAsked | null, { folders, persons }: Offer): Ticked {
  const wanted = asked?.sources.folders ?? null;
  const known = persons?.map(({ id }) => id) ?? [];
  return {
    tours: asked?.sources.tours ?? true,
    folders: new Set([...(folders?.keys() ?? [])].filter((id) => wanted === null || wanted.includes(id))),
    persons: new Set(known.filter((id) => asked?.order.persons.includes(id))),
  };
}

/** The other fields of the form. */
export interface OrderFields {
  first: YearMonth;
  title: string;
  below: string;
  holidays: Holidays;
  period: CalendarPeriod;
}

/** What the form orders. Of what could not be read, all stays as `asked` has it. */
export function orderOf(fields: OrderFields, ticked: Ticked, offer: Offer, asked: CalendarAsked | null): CalendarAsked {
  const { first, below, holidays, period } = fields;
  const persons = offer.persons === null ? (asked?.order.persons ?? []) : [...ticked.persons];
  let folders = asked?.sources.folders ?? null;
  // All of them are told as `null`, so that one that is added later counts too when it is made again.
  if (offer.folders !== null) folders = ticked.folders.size === offer.folders.size ? null : [...ticked.folders];
  return {
    order: { first, title: fields.title.trim() || titleFor(first), below: below.trim(), persons: [...persons], holidays },
    period,
    sources: { tours: ticked.tours, folders },
  };
}

/** Whether photos can come from anywhere. */
export function hasSources({ tours, folders }: CalendarSources, offer: Offer): boolean {
  return tours || (folders === null ? offer.folders?.size !== 0 : folders.length > 0);
}

/** What of `asked` cannot be ordered again, and what could not be read. */
export function missingLines(asked: CalendarAsked | null, { folders, persons }: Offer): string[] {
  const line = (what: "folders" | "persons", wanted: readonly string[] | null, known: string[] | null): string[] => {
    if (known === null) return [say(wanted === null ? `calendars.new.${what}.unread` : `calendars.new.${what}.unread.again`)];
    const gone = (wanted ?? []).filter((id) => !known.includes(id)).length;
    return gone === 0 ? [] : [counted(`calendars.new.${what}.gone`, gone)];
  };
  const preferred = asked?.order.persons.length ? asked.order.persons : null;
  return [
    ...line("folders", asked?.sources.folders ?? null, folders && [...folders.keys()]),
    ...line("persons", preferred, persons && persons.map(({ id }) => id)),
  ];
}

/** The months with few photos, by name. */
export function thinText(thin: [number, number][]): string {
  const first = thin[0];
  if (first === undefined) return "";
  if (thin.length === 12) return say("calendars.new.thin.all", { n: Math.max(...thin.map(([, n]) => n)) });
  if (thin.length > 1) {
    const months = thin.map(([month, n]) => `${monthName(month)} (${n === 0 ? say("calendars.new.thin.none") : n})`);
    return say("calendars.new.thin.many", { months: listed(months) });
  }
  const [month, n] = first;
  return n === 0 ? say("calendars.new.thin.zero", { month: monthName(month) }) : say("calendars.new.thin.one", { month: monthName(month), n });
}

/** Fewer photos without their labels than one in ten do not change what is chosen. */
const MANY_UNLABELLED = 0.1;

/** What a calendar of this choice can be: the line at the bottom of the form, and what is told below it. */
export function checkLines(check: CalendarCheck, folders: ReadonlyMap<string, string>): { can: boolean; line: string; hints: string[] } {
  const { photos, with_people, thin, unlabelled, away, models } = check;
  const can = photos > 0;
  const people =
    with_people === 0 ? "" : say(photos === 1 ? "calendars.new.people.one" : with_people === photos ? "calendars.new.people.all" : "calendars.new.people.some", { n: whole(with_people) });
  const found = `${counted("calendars.new.photos", photos)}${people}.`;
  const hints: string[] = [];
  const missing = away.map((id) => folders.get(id)).filter((name) => name !== undefined);
  if (missing.length > 0) hints.push(say("calendars.new.away", { names: listed(missing.map((name) => `„${name}“`)) }));
  if (can && unlabelled > photos * MANY_UNLABELLED) hints.push(counted("calendars.new.unlabelled", unlabelled));
  if (can && models.used.judge === null) {
    hints.push(say(models.problem === "ollama_silent" ? "calendars.new.silent" : "books.models.no_judge"));
  }
  return { can, line: can ? [found, thinText(thin)].filter(Boolean).join(" ") : say("calendars.new.nothing"), hints };
}

// --- the list and the run ---------------------------------------------------------

/** Books and calendars in one list; those whose time is not known are the last. */
export const newestFirst = <T extends { created_ms: number | null }>(works: T[]): T[] =>
  [...works].sort((a, b) => (b.created_ms ?? -1) - (a.created_ms ?? -1));

/** `total` is 0 while it is not known yet. */
export function progressText(stage: string, done: number, total: number): string {
  switch (stage) {
    case "photos":
      return total === 0 ? say("calendars.progress.photos") : say("books.progress.photos", { done, total });
    case "judge":
      // With a year of photos this takes minutes, so it counts, other than with a book.
      return total === 0 ? say("books.progress.judge") : say("calendars.progress.judge", { done, total });
    case "pages":
      return say("calendars.progress.pages");
    default:
      return say("calendars.progress.other");
  }
}

/** The title of a calendar, or what stands for it. */
export const calendarTitle = ({ title, stage }: Pick<CalendarEntry, "title" | "stage">): string =>
  title || say(stage === "finished" ? "calendars.no_title" : "calendars.untitled");

export const calendarFacts = ({ first }: Pick<CalendarEntry, "first">): string => (first === null ? "" : spanText(first));

// --- one sheet --------------------------------------------------------------------

/** What to know of a sheet before it is printed. */
export function sheetHints(made: Pick<MadeCalendar, "title_cut_off" | "below_cut_off">, page: CalendarPage): string[] {
  const hints: string[] = [];
  if (page.month === null) {
    if (made.title_cut_off) hints.push(say("calendars.hint.title"));
    if (made.below_cut_off) hints.push(say("calendars.hint.below"));
  }
  const photos = page.fields.filter(({ photo }) => photo !== null);
  const from = photos.flatMap((field) => (field.from === null ? [] : [monthText(field.from)]));
  for (const month of new Set(from)) {
    const n = from.filter((other) => other === month).length;
    hints.push(n === photos.length ? say("calendars.hint.from", { month }) : counted("calendars.hint.from", n, { month }));
  }
  const empty = page.fields.length - photos.length;
  if (empty > 0) hints.push(counted("calendars.hint.empty", empty));
  if (page.coarse.length > 0) hints.push(counted("calendars.hint.coarse", page.coarse.length, { dpi: Math.min(...page.coarse) }));
  for (const why of ["no_room", "no_letters"] as const) {
    const left = page.no_room.filter((entry) => entry.why === why).map(({ day, text }) => `${day}. ${text}`);
    if (left.length > 0) hints.push(say(`calendars.hint.${why}`, { what: left.join(", ") }));
  }
  return hints;
}

// --- changes ----------------------------------------------------------------------

export interface ChangeQueueHost<T, A> {
  send(value: T): Promise<A>;
  /** Everything is stored, and this is what came of it. */
  done(answer: A): void;
  failed(e: unknown): void;
}

/**
 * Stores one change after the other. Each value holds all that can be changed, so
 * of those that wait only the last is sent, and only the last answer is shown.
 */
export class ChangeQueue<T, A> {
  private waiting: { value: T } | null = null;
  /** Another object for each sending: one that was dropped finds that it is not this any more. */
  private sending: object | null = null;
  private readonly host: ChangeQueueHost<T, A>;

  constructor(host: ChangeQueueHost<T, A>) {
    this.host = host;
  }

  get busy(): boolean {
    return this.sending !== null;
  }

  push(value: T): void {
    this.waiting = { value };
    if (this.sending === null) void this.run();
  }

  /** Another calendar, or another account: what waits is not sent, and no answer counts. */
  drop(): void {
    this.waiting = null;
    this.sending = null;
  }

  private async run(): Promise<void> {
    const run = {};
    this.sending = run;
    while (this.waiting !== null) {
      const { value } = this.waiting;
      this.waiting = null;
      let tell: () => void;
      try {
        const answer = await this.host.send(value);
        tell = () => this.host.done(answer);
      } catch (e) {
        tell = () => this.host.failed(e);
      }
      if (this.sending !== run) return;
      if (this.waiting === null) {
        this.sending = null;
        tell();
        return;
      }
    }
  }
}
