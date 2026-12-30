// What can be changed in a finished calendar, how that is named, and what a change
// has changed. Pure and without the DOM.

// No run-time imports, so `node --test` can load it. The page hands over its
// `t` and its language once (`speakWith`), so the texts stay in `de.ts`.

import type { Area, CalendarCandidate, CalendarCandidates, CalendarEdit, CalendarField, CalendarPage, CalendarPageName, MadeCalendar, OpenCalendar } from "./api";
import type { MessageKey } from "./i18n";

type Say = (key: MessageKey, values?: Record<string, string | number>) => string;
let say: Say = (key) => key;
let locale: () => string = () => "de";

export function speakWith(texts: Say, inLocale: () => string): void {
  say = texts;
  locale = inLocale;
}

/** Fields whose upper edges are this near, in millimetres, stand side by side. */
const ROW = 10;
/** As many photos a sheet can have. */
export const MOST_PHOTOS = 4;
/** The most characters of a title, as in the core. */
const MOST_TITLE = 80;
const DAY_MS = 86_400_000;

type Pages = Pick<MadeCalendar, "pages">;

// --- the places of a page ---------------------------------------------------------

/** What can be chosen on a page. The key of a photo goes with the photo, that of an empty field stays with the field. */
export interface CalendarPlace extends Area {
  key: string;
  /** What it is, for the head of the side bar. */
  name: string;
  /** To be read out. */
  label: string;
  photo: string | null;
  /** What stands in an empty field. */
  text?: string;
}

const keyOf = (photo: string | null, field: number): string => (photo === null ? `empty:${field}` : `photo:${photo}`);

/** The fields as one reads them: in rows, each from the left. */
function inOrder(fields: readonly CalendarField[]): { field: CalendarField; at: number }[] {
  const rows: { field: CalendarField; at: number }[][] = [];
  for (const one of fields.map((field, at) => ({ field, at })).sort((a, b) => a.field.y - b.field.y)) {
    const row = rows.at(-1);
    if (row && one.field.y - row[0]!.field.y < ROW) row.push(one);
    else rows.push([one]);
  }
  return rows.flatMap((row) => row.sort((a, b) => a.field.x - b.field.x));
}

/** The places of a page in the order they are read. */
export function placesOn(made: MadeCalendar, at: number): CalendarPlace[] {
  const page = made.pages[at];
  if (page === undefined) return [];
  const all = page.fields.length;
  const places = inOrder(page.fields).map(({ field: { x, y, w, h, photo }, at: field }, i): CalendarPlace => {
    const place = { key: keyOf(photo, field), x, y, w, h, photo };
    const counted = { n: i + 1, all };
    if (photo === null) {
      const name = all === 1 ? say("calendars.place.empty") : say("calendars.place.empty.of", counted);
      const text = say("calendars.photo.choose");
      return { ...place, name, label: `${name}: ${text}`, text };
    }
    const one = at === 0 ? say("calendars.place.cover") : say("calendars.place.photo");
    const name = all === 1 ? one : say("calendars.place.photo.of", counted);
    return { ...place, name, label: name };
  });
  if (at !== 0) return places;
  const lines = [["title", made.title_at], ["below", made.below_at]] as const;
  for (const [key, area] of lines) {
    if (!area) continue;
    const name = say(`calendars.place.${key}`, { text: made[key] });
    places.push({ ...area, key, name, label: name, photo: null });
  }
  return places;
}

/** The field a key stands for now; -1: none. */
const fieldAt = (page: CalendarPage | undefined, key: string): number => page?.fields.findIndex(({ photo }, field) => keyOf(photo, field) === key) ?? -1;

/** Whether a place can be chosen on a page. */
export const isThere = (made: MadeCalendar, at: number, key: string): boolean => placesOn(made, at).some((place) => place.key === key);

/**
 * What is chosen on page `at` after a change: the same as before, or the photo that
 * took its place; `null`: nothing. `wanted`: the photo that was to come there, which
 * the calendar may have under another id.
 */
export function followed(before: MadeCalendar, after: MadeCalendar, at: number, key: string, wanted?: string): string | null {
  const photos = (made: MadeCalendar) => made.pages[at]?.fields.flatMap(({ photo }) => photo ?? []) ?? [];
  if (wanted !== undefined && photos(after).includes(wanted)) return keyOf(wanted, 0);
  if (isThere(after, at, key)) return key;
  const field = fieldAt(before.pages[at], key);
  if (field < 0) return null;
  const had = photos(before);
  const came = photos(after).filter((photo) => !had.includes(photo));
  if (came.length === 1) return keyOf(came[0]!, 0);
  const fields = after.pages[at]?.fields;
  // Empty again: a photo was put there, and that was taken back.
  return fields?.length === before.pages[at]!.fields.length && fields[field]!.photo === null ? keyOf(null, field) : null;
}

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

/** What is offered for a chosen field; `null`: none is chosen. */
export function photoActions({ pages }: Pages, at: number, key: string): { other: "other" | "choose"; crop: boolean; automatic: boolean; out: boolean } | null {
  const page = pages[at];
  const field = page?.fields[fieldAt(page, key)];
  if (page === undefined || field === undefined) return null;
  const empty = field.photo === null;
  return {
    other: empty ? "choose" : "other",
    crop: !empty,
    automatic: field.shown?.crop_edited === true,
    // The last field of a sheet stays, but empty.
    out: at !== 0 && !(empty && page.fields.length === 1),
  };
}

/** A page as the core names it. */
export const pageName = (at: number): CalendarPageName => (at === 0 ? "cover" : { month: at - 1 });

/** The field that is meant, or the error the core has if something else is there by now. */
function meant({ pages }: Pages, at: number, key: string): { field: number; seen: string | null } {
  const field = fieldAt(pages[at], key);
  if (field < 0) throw { code: "calendar_changed", message: "the place is not there any more" };
  return { field, seen: pages[at]!.fields[field]!.photo };
}

/** Puts a photo in a chosen place; `null`: it is there. */
export function exchange(made: Pages, at: number, key: string, photo: string): CalendarEdit | null {
  const { field, seen } = meant(made, at, key);
  if (seen === photo) return null;
  return at === 0 ? { cover_photo: { with: photo, seen } } : { photo: { sheet: at - 1, field, with: photo, seen } };
}

export const leaveOut = (made: Pages, at: number, key: string): CalendarEdit => ({ leave_out: { sheet: at - 1, ...meant(made, at, key) } });

/** `null`: the sheet has as many. */
export function countTo({ pages }: Pages, at: number, count: number): CalendarEdit | null {
  const page = pages[at];
  return page === undefined || at === 0 || page.fields.length === count ? null : { count: { sheet: at - 1, count } };
}

/** The title a copy is offered: "2027 Kopie", then "2027 Kopie 2". */
export function copyTitle(title: string): string {
  const word = say("calendars.copy.word");
  const [, first, n] = new RegExp(`^(.*) ${word}(?: (\\d+))?$`, "su").exec(title) ?? [];
  const end = first === undefined ? ` ${word}` : ` ${word} ${Number(n ?? 1) + 1}`;
  const begin = [...(first ?? (title || say("calendars.copy.of")))];
  return begin.slice(0, MOST_TITLE - end.length).join("").trimEnd() + end;
}

// --- what a change has changed ----------------------------------------------------------

/** What is told of a change that was taken back; `at`: the page in sight then. */
export function undoneText({ pages }: Pages, changed: ReturnType<typeof whatChanged>, at: number): string {
  // Nothing to see: a crop where Base had put it, for one.
  if (changed === null) return say("calendars.undone.same");
  const { what } = changed;
  return changed.at === at ? say("calendars.undone", { what }) : say("calendars.undone.on", { what, page: pages[changed.at]!.name });
}

const same = (a: unknown, b: unknown): boolean => JSON.stringify(a) === JSON.stringify(b);

/** What is different after a change, and the page to see it on: `at`, the one in sight, if it is one of them. `null`: nothing. */
export function whatChanged(before: MadeCalendar, after: MadeCalendar, at: number): { what: string; at: number } | null {
  const pages = after.pages.map((page, i) => ({ page, i, had: before.pages[i]! }));
  const others = pages.filter(({ page, had }) => page.key !== had.key || !same(page.fields, had.fields)).map(({ i }) => i);
  const seen = others.length === 0 || others.includes(at) ? at : others[0]!;
  const told = (what: MessageKey, values?: Record<string, string>) => ({ what: say(what, values), at: seen });
  if (before.title !== after.title) return told("calendars.changed.title");
  if (before.below !== after.below) return told("calendars.changed.below");
  if (!same(before.holidays, after.holidays)) return told("calendars.changed.holidays");
  if (!same(before.own, after.own)) return told("calendars.changed.own");
  if (!same(before.hidden, after.hidden)) return told("calendars.changed.hidden");
  if (others.length === 0) return null;

  const photos = (page: CalendarPage) => page.fields.map(({ photo }) => photo);
  const sorted = (page: CalendarPage) => photos(page).sort();
  const exchanged = pages.filter(({ page, had }) => !same(sorted(page), sorted(had)));
  if (exchanged.length > 2) return told("calendars.changed.many");
  if (exchanged.length === 2) {
    const { i, page } = exchanged.find((one) => one.i !== seen)!;
    return i === 0 ? told("calendars.changed.swap.cover") : told("calendars.changed.swap", { page: page.name });
  }
  const { page: now, had } = pages[seen]!;
  if (now.fields.length !== had.fields.length) return told("calendars.changed.count");
  if (exchanged.length === 1) {
    const came = photos(now).filter((photo) => !photos(had).includes(photo));
    return told(came.length > 1 ? "calendars.changed.photos" : "calendars.changed.photo");
  }
  const areas = ({ fields }: CalendarPage) => fields.map(({ x, y, w, h }) => [x, y, w, h]);
  if (!same(areas(now), areas(had))) return told("calendars.changed.cut");
  if (!same(photos(now), photos(had))) return told("calendars.changed.places");
  if (!same(now.fields, had.fields)) return told("calendars.changed.crop");
  return told("calendars.changed.colour");
}

// --- the photos to choose from ------------------------------------------------------------

export interface Tile {
  photo: string;
  /** Kept for this month or on the sheet, or any other of the month. */
  group: "kept" | "month";
  taken: number | null;
  picture: CalendarCandidate["picture"];
}

/**
 * The photos for page `at`. On a sheet the spare ones come first. Those that were
 * offered `before` stay where they were: what was just chosen must not jump away
 * under the hand that is about to try the next one.
 */
export function tilesOf({ kept, month }: Pick<CalendarCandidates, "kept" | "month">, at: number, before: readonly Tile[]): Tile[] {
  const isSpare = (one: CalendarCandidate) => at === 0 || one.at === null;
  const ordered = [...kept.filter(isSpare), ...kept.filter((one) => !isSpare(one))];
  const tile = (group: Tile["group"]) => ({ photo, taken, picture }: CalendarCandidate): Tile => ({ photo, group, taken, picture });
  const now = new Map([...ordered.map(tile("kept")), ...month.map(tile("month"))].map((one) => [one.photo, one]));
  const stay = before.flatMap(({ photo, group }) => {
    const one = now.get(photo);
    return one ? [{ ...one, group }] : [];
  });
  const known = new Set(stay.map(({ photo }) => photo));
  return [...stay, ...[...now.values()].filter(({ photo }) => !known.has(photo))];
}

/** Where a photo stands in the calendar, as its tile says it; `null`: nowhere. `long` is empty for the one that is chosen. */
export function markOf({ pages }: Pages, photo: string, at: number, key: string): { short: string; long: string } | null {
  const on = pages.findIndex(({ fields }) => fields.some((field) => field.photo === photo));
  const page = pages[on];
  if (page === undefined) return null;
  if (on === at && key === keyOf(photo, 0)) return { short: say("calendars.photo.here"), long: "" };
  if (on === at) return { short: say("calendars.photo.this"), long: say("calendars.photo.on.this") };
  if (page.month === null) return { short: page.name, long: say("calendars.photo.on.cover") };
  const short = inWords(Date.UTC(page.month[0], page.month[1] - 1, 1), { month: "long" });
  return { short, long: say("calendars.photo.on", { page: page.name }) };
}

/** What a screen reader says of a tile; `missing`: its picture cannot be shown. */
export function tileName(photo: string, mark: ReturnType<typeof markOf>, missing: boolean): string {
  const name = mark && mark.long !== "" ? say("calendars.photo.named", { photo, mark: mark.long }) : photo;
  return missing ? `${name}, ${say("calendars.photo.missing")}` : name;
}

const inWords = (ms: number, how: Intl.DateTimeFormatOptions): string => new Intl.DateTimeFormat(locale(), { ...how, timeZone: "UTC" }).format(ms);

/** The day a photo was taken, for its tile. */
export const takenText = (taken: number | null): string =>
  taken === null ? "" : inWords(taken, { day: "numeric", month: "numeric", year: "numeric" });

/** The month of a photo that was found, "2026-08", for its tile. */
export function monthShort(month: string | null): string {
  if (month === null) return "";
  const [year, number] = month.split("-").map(Number) as [number, number];
  return inWords(Date.UTC(year, number - 1, 1), { month: "short", year: "numeric" });
}

/** What a screen reader says of a photo. */
export function takenName(taken: number | null): string {
  if (taken === null) return say("calendars.photo.undated");
  const day = inWords(taken, { day: "numeric", month: "long", year: "numeric" });
  // Midnight: only the day is known.
  const clock = taken % DAY_MS === 0 ? "" : `, ${inWords(taken, { hour: "2-digit", minute: "2-digit" })}`;
  return say("calendars.photo.taken", { when: day + clock });
}
