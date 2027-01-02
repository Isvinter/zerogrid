// What is chosen on a page of a calendar or a review, where it is after a change, and
// how that is named. What the two differ in says their `PageKind`, in
// `calendar-edit-logic.ts` for the calendar. Pure and without the DOM.

// No run-time imports, so `node --test` can load it. The page hands over its
// `t` and its language once (`speakWith`), so the texts stay in `de.ts`.

import type { Area } from "./api";
import type { MessageKey } from "./i18n";
import type { Candidate, Page, Paged, PageField, PageKind, PageWork } from "./page-kind";
import type { PageSpots } from "./page-spots";

type Say = (key: MessageKey, values?: Record<string, string | number>) => string;
let say: Say = (key) => key;
let locale: () => string = () => "de";

export function speakWith(texts: Say, inLocale: () => string): void {
  say = texts;
  locale = inLocale;
}

/** Fields whose upper edges are this near, in millimetres, stand side by side. */
const ROW = 10;
const DAY_MS = 86_400_000;

// --- the places of a page ---------------------------------------------------------

/** What can be chosen on a page. The key of a photo goes with the photo, that of an empty field stays with the field. */
export interface Place extends Area {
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

/** What a page without a field has that takes a photo all the same: nothing to be seen there. */
const UNSEEN: readonly PageField[] = [{ x: 0, y: 0, w: 0, h: 0, photo: null, shown: null }];
const isUnseen = ({ fields, takes_photo }: Page): boolean => fields.length === 0 && takes_photo === true;
const fieldsOf = (page: Page | undefined): readonly PageField[] => (page === undefined ? [] : isUnseen(page) ? UNSEEN : page.fields);

/** The fields as one reads them: in rows, each from the left. */
function inOrder(fields: readonly PageField[]): { field: PageField; at: number }[] {
  const rows: { field: PageField; at: number }[][] = [];
  for (const one of fields.map((field, at) => ({ field, at })).sort((a, b) => a.field.y - b.field.y)) {
    const row = rows.at(-1);
    if (row && one.field.y - row[0]!.field.y < ROW) row.push(one);
    else rows.push([one]);
  }
  return rows.flatMap((row) => row.sort((a, b) => a.field.x - b.field.x));
}

/** What tells the places of a page beside its photos. */
type Texts<M extends Paged> = Pick<PageKind<M, unknown, string>, "texts">;

/** The places of a page in the order they are read. */
export function placesOn<M extends Paged>(kind: Texts<M>, made: M, at: number): Place[] {
  const page = made.pages[at];
  if (page === undefined) return [];
  const fields = fieldsOf(page);
  const all = fields.length;
  const places = inOrder(fields).map(({ field: { x, y, w, h, photo }, at: field }, i): Place => {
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
  const texts = kind.texts(made, at).flatMap(({ key, area, name }) => (area === null ? [] : [{ ...area, key, name, label: name, photo: null }]));
  return [...places, ...texts];
}

/** The places of a page as buttons over its picture. */
export function spotsOn<M extends Paged>(kind: Texts<M>, { entry, made }: PageWork<M>, at: number): PageSpots {
  const page = made.pages[at];
  const fields = page?.fields ?? [];
  return {
    of: made,
    id: entry.id,
    page: made.size,
    spots: placesOn(kind, made, at).filter(({ key }) => page === undefined || !isUnseen(page) || !key.startsWith("empty:")),
    photos: Object.fromEntries(fields.flatMap(({ photo, shown }) => (photo !== null && shown !== null ? [[photo, shown]] : []))),
  };
}

/** The field a key stands for now; -1: none. */
const fieldAt = (page: Page | undefined, key: string): number => fieldsOf(page).findIndex(({ photo }, field) => keyOf(photo, field) === key);

/** Whether a place can be chosen on a page. */
export const isThere = <M extends Paged>(kind: Texts<M>, made: M, at: number, key: string): boolean =>
  placesOn(kind, made, at).some((place) => place.key === key);

// --- what is meant, after a change ---------------------------------------------------

/** What is chosen, or what a change on its way is meant for. It goes with the changes before its turn. */
export interface Meant {
  /** `null`: the page is gone. */
  at: number | null;
  /** `null`: the whole page. */
  key: string | null;
}

/**
 * Where a place is after a change: the same as before, or the photo that took its
 * place; `null`: nowhere. `wanted`: the photo that was to come there, which the core
 * may have under another id.
 */
export function followed<M extends Paged>(
  kind: Pick<PageKind<M, unknown, string>, "texts" | "pageAfter">,
  before: M,
  after: M,
  { at: was, key }: Meant,
  wanted?: string,
): { at: number; key: string } | null {
  const at = was === null ? null : kind.pageAfter(before, after, was);
  if (was === null || at === null || key === null) return null;
  const photos = (made: M, on: number) => fieldsOf(made.pages[on]).flatMap(({ photo }) => photo ?? []);
  const now = photos(after, at);
  if (wanted !== undefined && now.includes(wanted)) return { at, key: keyOf(wanted, 0) };
  if (isThere(kind, after, at, key)) return { at, key };
  const field = fieldAt(before.pages[was], key);
  if (field < 0) return null;
  const had = photos(before, was);
  const came = now.filter((photo) => !had.includes(photo));
  if (came.length === 1) return { at, key: keyOf(came[0]!, 0) };
  const fields = fieldsOf(after.pages[at]);
  // Empty again: a photo was put there, and that was taken back.
  return fields.length === fieldsOf(before.pages[was]).length && fields[field]!.photo === null ? { at, key: keyOf(null, field) } : null;
}

/**
 * Takes what is meant along with a change, each of them once: what is `chosen`, and
 * what the change was `on`, where `wanted` came, as the places they are now; what
 * else is `waiting` with its page. Whether the chosen place is still there.
 */
export function takeAlong<M extends Paged>(
  kind: Pick<PageKind<M, unknown, string>, "texts" | "pageAfter">,
  before: M,
  after: M,
  { chosen, on, wanted, waiting }: { chosen: Meant | null; on: Meant | null; wanted?: string; waiting: readonly Meant[] },
): boolean {
  let stays = true;
  for (const one of new Set([chosen, on, ...waiting])) {
    if (one === null) continue;
    const now = one === chosen || one === on ? followed(kind, before, after, one, one === on ? wanted : undefined) : null;
    if (one === chosen && now === null) stays = false;
    Object.assign(one, now ?? { at: one.at === null ? null : kind.pageAfter(before, after, one.at) });
  }
  return stays;
}

// --- what can be done ---------------------------------------------------------------

/** What is offered for a chosen field; `null`: none is chosen. */
export function photoActions<M extends Paged>(
  kind: Pick<PageKind<M, unknown, string>, "canLeaveOut">,
  made: M,
  at: number,
  key: string,
): { other: "other" | "choose"; crop: boolean; automatic: boolean; out: boolean } | null {
  const page = made.pages[at];
  const field = fieldsOf(page)[fieldAt(page, key)];
  if (field === undefined) return null;
  const empty = field.photo === null;
  return {
    other: empty ? "choose" : "other",
    crop: !empty,
    automatic: field.shown?.crop_edited === true,
    // The last field of a page stays, but empty.
    out: kind.canLeaveOut(made, at) && !(empty && fieldsOf(page).length === 1),
  };
}

/** The field that is meant, or the error the core has if something else is there by now. */
function meant([outdated]: PageKind<Paged, unknown, string>["outdated"], { pages }: Paged, at: number, key: string): { field: number; seen: string | null } {
  const field = fieldAt(pages[at], key);
  if (field < 0) throw { code: outdated, message: "the place is not there any more" };
  return { field, seen: fieldsOf(pages[at])[field]!.photo };
}

/** Puts a photo in a chosen place; `null`: it is there. */
export function exchange<M extends Paged, E>(kind: Pick<PageKind<M, E, string>, "outdated" | "put">, made: M, at: number, key: string, photo: string): E | null {
  const { field, seen } = meant(kind.outdated, made, at, key);
  return seen === photo ? null : kind.put(made, at, field, photo, seen);
}

export function leaveOut<M extends Paged, E>(kind: Pick<PageKind<M, E, string>, "outdated" | "leaveOut">, made: M, at: number, key: string): E {
  const { field, seen } = meant(kind.outdated, made, at, key);
  return kind.leaveOut(made, at, field, seen);
}

// --- what a change has changed ----------------------------------------------------------

/** What is told of a change that was taken back; `at`: the page in sight then. */
export function undoneText({ pages }: Pick<Paged, "pages">, changed: ReturnType<typeof whatChanged>, at: number): string {
  // Nothing to see: a crop where Base had put it, for one.
  if (changed === null) return say("calendars.undone.same");
  const { what } = changed;
  return changed.at === at ? say("calendars.undone", { what }) : say("calendars.undone.on", { what, page: pages[changed.at]!.name });
}

const same = (a: unknown, b: unknown): boolean => JSON.stringify(a) === JSON.stringify(b);

/** What is different after a change, and the page to see it on: `at`, the one in sight, if it is one of them. `null`: nothing. */
export function whatChanged<M extends Paged>(
  kind: Pick<PageKind<M, unknown, string>, "pageAfter" | "changed" | "words">,
  before: M,
  after: M,
  at: number,
): { what: string; at: number } | null {
  const pages = before.pages.flatMap((had, was) => {
    const i = kind.pageAfter(before, after, was);
    return i === null ? [] : [{ page: after.pages[i]!, i, had }];
  });
  const others = pages.filter(({ page, had }) => page.key !== had.key || !same(page.fields, had.fields)).map(({ i }) => i);
  const seen = others.length === 0 || others.includes(at) ? at : others[0]!;
  const told = (what: MessageKey, values?: Record<string, string>) => ({ what: say(what, values), at: seen });
  const own = kind.changed(before, after);
  if (own !== null) return { what: own.what, at: own.at ?? seen };
  if (others.length === 0) return null;

  const photos = (page: Page) => page.fields.map(({ photo }) => photo);
  const sorted = (page: Page) => photos(page).sort();
  const exchanged = pages.filter(({ page, had }) => !same(sorted(page), sorted(had)));
  if (exchanged.length > 2) return told(kind.words.many);
  if (exchanged.length === 2) {
    const { i, page } = exchanged.find((one) => one.i !== seen)!;
    return i === 0 ? told("calendars.changed.swap.cover") : told("calendars.changed.swap", { page: page.name });
  }
  const { page: now, had } = pages.find(({ i }) => i === seen)!;
  if (now.fields.length !== had.fields.length) return told("calendars.changed.count");
  if (exchanged.length === 1) {
    const came = photos(now).filter((photo) => !photos(had).includes(photo));
    return told(came.length > 1 ? "calendars.changed.photos" : "calendars.changed.photo");
  }
  const areas = ({ fields }: Page) => fields.map(({ x, y, w, h }) => [x, y, w, h]);
  if (!same(areas(now), areas(had))) return told("calendars.changed.cut");
  if (!same(photos(now), photos(had))) return told("calendars.changed.places");
  if (!same(now.fields, had.fields)) return told("calendars.changed.crop");
  return told("calendars.changed.colour");
}

// --- the photos to choose from ------------------------------------------------------------

export interface Tile extends Candidate {
  /** The list it stands in, as `PageKind.lists` has it. */
  group: string;
}

/**
 * The photos of all lists. Those that were offered `before` stay where they were: what
 * was just chosen must not jump away under the hand that is about to try the next one.
 */
export function tilesOf(lists: Readonly<Record<string, readonly Candidate[]>>, before: readonly Tile[]): Tile[] {
  const tiles = Object.entries(lists).flatMap(([group, photos]) => photos.map(({ photo, taken, picture }): Tile => ({ photo, group, taken, picture })));
  const now = new Map(tiles.map((one) => [one.photo, one]));
  const stay = before.flatMap(({ photo, group }) => {
    const one = now.get(photo);
    return one ? [{ ...one, group }] : [];
  });
  const known = new Set(stay.map(({ photo }) => photo));
  return [...stay, ...[...now.values()].filter(({ photo }) => !known.has(photo))];
}

/** Where a photo stands, as its tile says it; `null`: nowhere. `long` is empty for the one that is chosen. */
export function markOf<M extends Paged>(
  kind: Pick<PageKind<M, unknown, string>, "standsOn">,
  made: M,
  photo: string,
  at: number,
  key: string,
): { short: string; long: string } | null {
  const on = made.pages.findIndex(({ fields }) => fields.some((field) => field.photo === photo));
  if (on < 0) return null;
  if (on === at && key === keyOf(photo, 0)) return { short: say("calendars.photo.here"), long: "" };
  return kind.standsOn(made, on, at);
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
