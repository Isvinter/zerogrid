// What a review of a year says and decides on the page. Pure and without the DOM.

// No run-time imports, so `node --test` can load it. The page hands over its
// `t` and its language once (`speakWith`), so the texts stay in `de.ts`.

import type { MadeReview, OpenReview, ReviewAsked, ReviewEntry, ReviewExtent, ReviewForm, ReviewKind, ReviewList, ReviewPage } from "./api";
import type { BookKind } from "./books-logic";
import type { MessageKey } from "./i18n";

type Say = (key: MessageKey, values?: Record<string, string | number>) => string;
let say: Say = (key) => key;
let locale: () => string = () => "de";

export function speakWith(texts: Say, inLocale: () => string): void {
  say = texts;
  locale = inLocale;
}

const whole = (n: number): string => new Intl.NumberFormat(locale(), { maximumFractionDigits: 0 }).format(n);
const facts = (parts: string[]): string => parts.filter((part) => part !== "").join(" · ");

/** `key` for one or for many. */
const counted = (key: string, n: number, values: Record<string, string | number> = {}): string =>
  say(`${key}.${n === 1 ? "one" : "many"}` as MessageKey, { ...values, n: whole(n) });

/** What the core tells, with the full stop it leaves out. */
export const sentence = (told: string): string => (told === "" || /[.!?…]$/.test(told) ? told : `${told}.`);

/** A review with those of its remarks. */
export const sentences = (open: OpenReview): OpenReview => ({ ...open, remarks: open.remarks.map(sentence) });

// --- the form -------------------------------------------------------------------

/** The year a new review is of: in January and February the one that just ended. */
export const yearOfNew = (today: Date): number => today.getFullYear() - (today.getMonth() < 2 ? 1 : 0);

/** The years to choose from, the latest first: those with something, and the one that is chosen. */
export const yearChoices = (known: readonly number[], chosen: number): number[] => [...new Set([...known, chosen])].sort((a, b) => b - a);

/** The first and the last day, as "2027-08-03". */
export interface Period {
  from: string;
  to: string;
}

/** A calendar year, or from one day to another. */
export type Span = "year" | "days";

export interface PeriodFields extends Period {
  span: Span;
  year: number;
}

const yearOf = (day: string): number => Number(day.slice(0, 4));
/** Whether a field for a day has one a review can be of (`checked` in `reviews.rs`). */
const isDay = (day: string): boolean => /^\d{4}-\d{2}-\d{2}$/.test(day) && yearOf(day) >= 1900 && yearOf(day) <= 2100;

/** The same day of the next year, for 29 February the 1st of March: twelve months end before it. */
const inAYear = (day: string): string => `${yearOf(day) + 1}${day.slice(4) === "-02-29" ? "-03-01" : day.slice(4)}`;

/** The period that was chosen, or what is wrong with it. */
export function periodOf({ span, year, from, to }: PeriodFields): Period | { problem: "from" | "to" | "order" | "long" } {
  if (span === "year") return { from: `${year}-01-01`, to: `${year}-12-31` };
  if (!isDay(from)) return { problem: "from" };
  if (!isDay(to)) return { problem: "to" };
  if (from > to) return { problem: "order" };
  return to >= inAYear(from) ? { problem: "long" } : { from, to };
}

/** The title Base gives: "2027", or "2026/27" if the days lie in two years. */
export const titleFor = ({ from, to }: Period): string =>
  yearOf(from) === yearOf(to) ? String(yearOf(from)) : `${yearOf(from)}/${to.slice(2, 4)}`;

/** What is chosen of the sources and persons. */
export interface Ticked {
  tours: boolean;
  flights: boolean;
  folders: Set<string>;
  persons: Set<string>;
}

/** What is chosen at first: all sources and nobody. `null`: folders and persons are not known. */
export const tickedOf = (form: ReviewForm | null): Ticked => ({
  tours: true,
  flights: true,
  folders: new Set(form?.folders.map(({ id }) => id)),
  persons: new Set(),
});

/** Whether anything can come from anywhere. */
export const hasSources = ({ tours, flights, folders }: Ticked, form: ReviewForm | null): boolean =>
  tours || flights || form === null || folders.size > 0;

/** The other fields of the form. */
export interface OrderFields {
  period: Period;
  kind: ReviewKind;
  extent: ReviewExtent;
  title: string;
  below: string;
}

/** What the form orders. */
export function orderOf({ period, kind, extent, title, below }: OrderFields, ticked: Ticked, form: ReviewForm | null): ReviewAsked {
  const { tours, flights, folders, persons } = ticked;
  return {
    order: { ...period, kind, extent, persons: [...persons], title: title.trim() || titleFor(period), below: below.trim() },
    tours,
    flights,
    // All of them are told as `null`, so that one that is added later counts too.
    folders: form === null || folders.size === form.folders.length ? null : [...folders],
  };
}

/** Which of the ticked folders are not connected; empty: all are. `nameOf`: the name of a path. */
export function awayLine(form: ReviewForm | null, { folders }: Ticked, nameOf: (path: string) => string): string {
  const away = (form?.folders ?? []).filter(({ id, away }) => away && folders.has(id)).map(({ path }) => `„${nameOf(path)}“`);
  const names = new Intl.ListFormat(locale(), { type: "conjunction" }).format(away);
  return away.length === 0 ? "" : say("reviews.new.away", { names });
}

// --- the list of "Kreativ" and the run --------------------------------------------

const dayText = (day: string): string =>
  new Intl.DateTimeFormat(locale(), { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" }).format(Date.parse(day));

/** "2027" for a whole year, else its first and last day; empty if nobody knows. */
export function periodText(from: string | null, to: string | null): string {
  if (from === null || to === null) return "";
  if (from.endsWith("-01-01") && to === `${from.slice(0, 4)}-12-31`) return from.slice(0, 4);
  return from === to ? dayText(from) : say("reviews.period", { from: dayText(from), to: dayText(to) });
}

/** The title of a review, or what stands for it. */
export const reviewTitle = ({ title }: Pick<ReviewEntry, "title">): string => title || say("reviews.no_title");

export const reviewFacts = ({ from, to, kind, pages }: ReviewEntry, state: BookKind): string =>
  facts([
    state === "draft" ? say("reviews.draft") : "",
    kind === null ? "" : say(`reviews.kind.${kind}`),
    periodText(from, to),
    pages === 0 ? "" : counted("reviews.pages", pages),
  ]);

/** `total` is 0 while it is not known yet. */
export function progressText(stage: string, done: number, total: number): string {
  switch (stage) {
    case "photos":
      return total === 0 ? say("reviews.gathering") : say("books.progress.photos", { done, total });
    case "judge":
      // As with a calendar this takes minutes, so it counts.
      return total === 0 ? say("books.progress.judge") : say("calendars.progress.judge", { done, total });
    case "texts":
    case "pages":
      return say(`books.progress.${stage}`);
    default:
      return say("reviews.progress.other");
  }
}

// --- the list of one, and its pages -------------------------------------------------

/** "6 Kapitel · etwa 38 Seiten". */
export const listFacts = ({ chapters, pages }: Pick<ReviewList, "chapters" | "pages">): string =>
  facts([chapters.length === 0 ? "" : say("reviews.list.chapters", { n: whole(chapters.length) }), counted("reviews.list.pages", pages)]);

/** "12 Fotos"; empty without any. */
export const photosText = (n: number): string => (n === 0 ? "" : counted("reviews.list.photos", n));

/** What to know of a page before it is printed. */
export function pageHints({ fields, texts, empty, coarse }: Pick<ReviewPage, "fields" | "texts" | "empty" | "coarse">): string[] {
  const free = fields.filter(({ photo }) => photo === null).length;
  return [
    ...(empty ? [say("reviews.hint.empty")] : free > 0 ? [counted("calendars.hint.empty", free)] : []),
    ...texts.filter(({ cut_off }) => cut_off).map(({ what }) => say(`reviews.hint.long.${what}`)),
    ...(coarse.length === 0 ? [] : [counted("calendars.hint.coarse", coarse.length, { dpi: Math.min(...coarse) })]),
  ];
}

/** What to know of the whole review before it is printed; each empty if there is nothing. */
export function printNotes({ blank_pages, pages }: MadeReview): { blank: string; coarse: string } {
  const coarse = pages.reduce((sum, page) => sum + page.coarse.length, 0);
  return {
    blank: blank_pages === 0 ? "" : counted("reviews.pdf.blank", blank_pages),
    coarse: coarse === 0 ? "" : counted("reviews.pdf.coarse", coarse),
  };
}
