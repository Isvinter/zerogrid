// What a finished calendar has of its own where its pages are changed: beside what
// `page-edit-logic.ts` does for a review as well. Pure and without the DOM.

// No run-time imports, so `node --test` can load it. The page hands over its
// `t` and its language once (`speakWith`), so the texts stay in `de.ts`.

import type { CalendarCandidate, CalendarCandidates, CalendarEdit, CalendarPageName, MadeCalendar, OpenCalendar, YearMonth } from "./api";
import type { MessageKey } from "./i18n";
import type { PageKind } from "./page-kind";

type Say = (key: MessageKey, values?: Record<string, string | number>) => string;
let say: Say = (key) => key;
let locale: () => string = () => "de";

export function speakWith(texts: Say, inLocale: () => string): void {
  say = texts;
  locale = inLocale;
}

/** As many photos a sheet can have. */
export const MOST_PHOTOS = 4;

/** The texts of the cover. */
export type TitleField = "title" | "below";

/** "August" */
const monthOf = ([year, month]: YearMonth): string =>
  new Intl.DateTimeFormat(locale(), { month: "long", timeZone: "UTC" }).format(Date.UTC(year, month - 1, 1));

// --- what can be done ---------------------------------------------------------------

/** What is offered for a page of which nothing is chosen. `count`: the number of photos, or `null` on the cover. */
export function sheetActions({ made }: Pick<OpenCalendar, "made">, at: number): { cut: boolean; count: number | null; colour: boolean; proposed: boolean } {
  const page = made?.pages[at];
  return {
    cut: page?.other_cut === true,
    count: page === undefined || at === 0 ? null : page.fields.length,
    colour: page?.other_colour === true,
    proposed: page?.as_proposed === false,
  };
}

/** A page as the core names it. */
export const pageName = (at: number): CalendarPageName => (at === 0 ? "cover" : { month: at - 1 });

/** `null`: the sheet has as many. */
export function countTo({ pages }: Pick<MadeCalendar, "pages">, at: number, count: number): CalendarEdit | null {
  const page = pages[at];
  return page === undefined || at === 0 || page.fields.length === count ? null : { count: { sheet: at - 1, count } };
}

/** The photos for page `at`, by the lists of `calendarKind`. On a sheet the spare ones come first. */
export function listsOf({ kept, month }: Pick<CalendarCandidates, "kept" | "month">, at: number): Record<"kept" | "month", CalendarCandidate[]> {
  const isSpare = (one: CalendarCandidate) => at === 0 || one.at === null;
  return { kept: [...kept.filter(isSpare), ...kept.filter((one) => !isSpare(one))], month };
}

const same = (a: unknown, b: unknown): boolean => JSON.stringify(a) === JSON.stringify(b);

/** The cover, then a sheet for each month: none ever comes or goes. */
export const calendarKind: PageKind<MadeCalendar, CalendarEdit, TitleField> = {
  outdated: ["calendar_changed"],
  texts: (made, at) =>
    at !== 0
      ? []
      : [
          { key: "title", text: made.title, area: made.title_at, name: say("calendars.place.title", { text: made.title }) },
          { key: "below", text: made.below, area: made.below_at, name: say("calendars.place.below", { text: made.below }) },
        ],
  write: (_made, _at, key, text) => (key === "title" ? { title: text } : { below: text }),
  put: (_made, at, field, photo, seen) => (at === 0 ? { cover_photo: { with: photo, seen } } : { photo: { sheet: at - 1, field, with: photo, seen } }),
  leaveOut: (_made, at, field, seen) => ({ leave_out: { sheet: at - 1, field, seen } }),
  canLeaveOut: (_made, at) => at !== 0,
  crop: (photo, crop) => ({ crop: { photo, crop } }),
  lists: [
    { group: "kept", head: (_made, at) => say(at === 0 ? "calendars.photo.kept.cover" : "calendars.photo.kept") },
    {
      group: "month",
      // It is that of any year the calendar takes photos from.
      head: ({ pages }, at) => say("calendars.photo.month", { month: pages[at]?.month ? monthOf(pages[at].month) : "" }),
    },
  ],
  noOther: (_made, at) => say(at === 0 ? "calendars.photo.none.cover" : "calendars.photo.none"),
  standsOn: ({ pages }, on, at) => {
    const { name, month } = pages[on]!;
    if (on === at) return { short: say("calendars.photo.this"), long: say("calendars.photo.on.this") };
    if (month === null) return { short: name, long: say("calendars.photo.on.cover") };
    return { short: monthOf(month), long: say("calendars.photo.on", { page: name }) };
  },
  pageAfter: (_before, _after, at) => at,
  changed: (before, after) => {
    const told = (what: MessageKey) => ({ what: say(what) });
    if (before.title !== after.title) return told("calendars.changed.title");
    if (before.below !== after.below) return told("calendars.changed.below");
    if (!same(before.holidays, after.holidays)) return told("calendars.changed.holidays");
    if (!same(before.own, after.own)) return told("calendars.changed.own");
    return same(before.hidden, after.hidden) ? null : told("calendars.changed.hidden");
  },
  words: {
    edit: "calendars.edit",
    other: "calendars.photo.other",
    choose: "calendars.photo.choose",
    crop: "calendars.photo.crop",
    cropHint: "calendars.photo.crop.hint",
    swap: "calendars.photo.swap",
    many: "calendars.changed.many",
  },
};

/** The title a copy is offered: "2027 Kopie", then "2027 Kopie 2". `most`: as many characters it can have; `of`: what one without a title is called. */
export function copyTitle(title: string, most: number, of = say("calendars.copy.of")): string {
  const word = say("calendars.copy.word");
  const [, first, n] = new RegExp(`^(.*) ${word}(?: (\\d+))?$`, "su").exec(title) ?? [];
  const end = first === undefined ? ` ${word}` : ` ${word} ${Number(n ?? 1) + 1}`;
  const begin = [...(first ?? (title || of))];
  return begin.slice(0, most - end.length).join("").trimEnd() + end;
}
