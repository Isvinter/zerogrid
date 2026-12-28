// What the area "Fotos" says, and how its grid is laid out. Pure and without
// the DOM.

// No run-time imports, so `node --test` can load it. The page hands over its
// `t` and its locale once (`speakWith`), so the texts stay in `de.ts`.

import type { LibraryFound, LibraryHit, LibraryPhotoInfo, LibraryQuery, PhotoFolder } from "./api";
import type { MessageKey } from "./i18n";

type Say = (key: MessageKey, values?: Record<string, string | number>) => string;
let say: Say = (key) => key;
let locale: () => string = () => "de";

export function speakWith(texts: Say, inLocale: () => string): void {
  say = texts;
  locale = inLocale;
}

const whole = (n: number): string => n.toLocaleString(locale(), { maximumFractionDigits: 0 });

/** Pixels. */
export interface GridSizes {
  tile: number;
  /** Between two tiles, and below each row. */
  gap: number;
  /** A heading with the room around it. */
  head: number;
}

/** A row of photos, or with a `count` of 0 the heading above the photo `first`. */
export interface GridRow {
  /** Its place in the list of months. */
  month: number;
  /** Counted through all months. */
  first: number;
  count: number;
  top: number;
  height: number;
}

/** As many columns as fit, and the width of a tile that fills them. */
export function columnsIn(width: number, least: number, gap: number): { columns: number; tile: number } {
  const columns = Math.max(1, Math.floor((width + gap) / (least + gap)));
  return { columns, tile: Math.floor((width - gap * (columns - 1)) / columns) };
}

/** All rows from top to bottom; a month without photos has none. */
export function rowsOf(months: readonly { photos: { length: number } }[], columns: number, { tile, gap, head }: GridSizes): GridRow[] {
  const rows: GridRow[] = [];
  let [first, top] = [0, 0];
  months.forEach(({ photos }, month) => {
    if (photos.length === 0) return;
    rows.push({ month, first, count: 0, top, height: head });
    top += head;
    for (let done = 0; done < photos.length; done += columns) {
      rows.push({ month, first: first + done, count: Math.min(columns, photos.length - done), top, height: tile });
      top += tile + gap;
    }
    first += photos.length;
  });
  return rows;
}

/** How many rows at the beginning fulfil `is`, which holds for none after the first it does not hold for. */
function countWhile(rows: readonly GridRow[], is: (row: GridRow) => boolean): number {
  let [from, to] = [0, rows.length];
  while (from < to) {
    const middle = (from + to) >> 1;
    if (is(rows[middle]!)) from = middle + 1;
    else to = middle;
  }
  return from;
}

/** The rows in sight, `to` not included. */
export function visible(rows: readonly GridRow[], top: number, height: number): { from: number; to: number } {
  const from = countWhile(rows, (row) => row.top + row.height <= top);
  return { from, to: Math.max(from, countWhile(rows, (row) => row.top < top + height)) };
}

/** The row the photo `at` stands in. */
export const rowAt = (rows: readonly GridRow[], at: number): number => countWhile(rows, ({ first }) => first <= at) - 1;

/**
 * Where a key leads from the photo `at`; `null`: it is no key of the grid.
 * `column`: where the way up or down began, as rows can be shorter.
 */
export function step(
  rows: readonly GridRow[],
  at: number,
  key: string,
  height: number,
  column?: number,
): { at: number; column: number } | null {
  const last = rows.at(-1);
  if (last === undefined) return null;
  const now = rowAt(rows, at);
  const row = rows[now]!;
  const to = (photo: number) => ({ at: photo, column: photo - rows[rowAt(rows, photo)]!.first });
  /** The next row of photos from `index` on; without one it stays. */
  const inRow = (index: number, way: 1 | -1) => {
    const found = rows[index]?.count === 0 ? rows[index + way] : rows[index];
    const { first, count } = found ?? row;
    const wish = column ?? at - row.first;
    return found === undefined ? { at, column: wish } : { at: first + Math.min(wish, count - 1), column: wish };
  };
  switch (key) {
    case "ArrowLeft":
      return to(Math.max(0, at - 1));
    case "ArrowRight":
      return to(Math.min(last.first + last.count - 1, at + 1));
    case "Home":
      return to(0);
    case "End":
      return to(last.first + last.count - 1);
    case "ArrowUp":
      return inRow(now - 1, -1);
    case "ArrowDown":
      return inRow(now + 1, 1);
    // One row of the page before stays in sight. A heading leads back towards `now`, but not to it.
    case "PageUp": {
      const target = countWhile(rows, ({ top }) => top < row.top - (height - row.height));
      const photos = rows[target]?.count === 0 ? target + 1 : target;
      return photos >= now ? inRow(now - 1, -1) : inRow(photos, 1);
    }
    case "PageDown": {
      const target = countWhile(rows, ({ top }) => top <= row.top + (height - row.height)) - 1;
      const photos = rows[target]?.count === 0 ? target - 1 : target;
      return photos <= now ? inRow(now + 1, 1) : inRow(photos, -1);
    }
    default:
      return null;
  }
}

/** Where to scroll so that the row of photos `index` is in sight, with the heading right above it if both fit. */
export function revealed(rows: readonly GridRow[], index: number, top: number, height: number): number {
  const row = rows[index]!;
  const above = rows[index - 1];
  const bottom = row.top + row.height;
  const begin = above?.count === 0 && bottom - above.top <= height ? above.top : row.top;
  if (begin < top) return begin;
  return bottom > top + height ? Math.min(begin, bottom - height) : top;
}

/** What stays at the upper edge of the grid. */
export interface Anchor {
  /** A photo; its row counts. */
  at: number;
  /** How far below the edge that row begins: in pixels, or if it is above the edge, in parts of its height. */
  below: number;
}

export function anchorAt(rows: readonly GridRow[], top: number): Anchor {
  const found = rows[visible(rows, top, 1).from] ?? rows.at(-1);
  if (found === undefined) return { at: 0, below: Infinity };
  // Of a heading the row below it.
  const row = rows[rowAt(rows, found.first)]!;
  const below = row.top - top;
  return { at: row.first, below: below < 0 ? below / row.height : below };
}

/** Where to scroll so that the anchor is where it was. */
export function topOf(rows: readonly GridRow[], { at, below }: Anchor): number {
  const row = rows[rowAt(rows, at)];
  return row === undefined ? 0 : Math.max(0, row.top - (below < 0 ? below * row.height : below));
}

/** Tells a photo from all others. */
export const keyOf = ({ id, tour }: LibraryHit): string => `${tour ? "t" : "f"}${id}`;

/** Where the photo `at` is in another answer; if it is gone, the next one that is there, else the one before. */
export function placeOf(before: readonly LibraryHit[], at: number, now: readonly LibraryHit[]): number | null {
  const hit = before[at];
  if (hit === undefined) return null;
  const same = now.findIndex(({ id, tour }) => id === hit.id && tour === hit.tour);
  if (same >= 0) return same;
  const places = new Map(now.map((other, i) => [keyOf(other), i]));
  for (let i = at + 1; i < before.length; i++) {
    const place = places.get(keyOf(before[i]!));
    if (place !== undefined) return place;
  }
  for (let i = at - 1; i >= 0; i--) {
    const place = places.get(keyOf(before[i]!));
    if (place !== undefined) return place;
  }
  return null;
}

/** "Februar 2026" of "2026-02". */
export function monthName(month: string | null): string {
  if (month === null) return say("library.undated");
  const [year, number] = month.split("-").map(Number) as [number, number];
  return new Date(year, number - 1, 1).toLocaleDateString(locale(), { month: "long", year: "numeric" });
}

/** "12. Mai 2024, 14:05"; the time only if it is known. */
export function dateLine({ day, clock }: { day: string | null; clock: string | null }): string {
  if (day === null) return say("library.undated");
  const [year, month, date] = day.split("-").map(Number) as [number, number, number];
  const at = new Date(2000, 0, 1);
  // Not by the constructor: it takes the years before 100 for others.
  at.setFullYear(year, month - 1, date);
  const text = at.toLocaleDateString(locale(), { day: "numeric", month: "long", year: "numeric" });
  return clock === null ? text : `${text}, ${clock}`;
}

/** The photo `by` places after this one, or before it; `null` beyond the ends, or if this one is gone. */
export function neighbour(hits: readonly LibraryHit[], { id, tour }: LibraryHit, by: 1 | -1): LibraryHit | null {
  const at = hits.findIndex((hit) => hit.id === id && hit.tour === tour);
  return at < 0 ? null : (hits[at + by] ?? null);
}

/** The picture in full: on its way, there, or not to be had. */
export type FullPicture = "asked" | "there" | "failed";

/**
 * What the large view says of a photo that is not all there. `told`: what is
 * known of it; `null`: it is not known any more, `"unknown"`: that could not be read.
 */
export function noteOf(
  told: LibraryPhotoInfo | "unknown" | null,
  full: FullPicture,
  folders: readonly Pick<PhotoFolder, "path" | "away">[],
): { key: MessageKey; state: "error" | "partial" } | null {
  if (told === null) return { key: "labels.gone.photo", state: "error" };
  if (told === "unknown") return { key: "library.large.unknown", state: "error" };
  if (told.here) return full === "failed" ? { key: "library.large.failed", state: "error" } : null;
  if (told.tour !== null) return { key: "photos.file.missing", state: "partial" };
  const folder = folders.find(({ path }) => told.path?.startsWith(path.endsWith("/") ? path : `${path}/`));
  return { key: folder?.away === false ? "library.large.moved" : "library.large.away", state: "partial" };
}

/** The names of the months, January first. */
export const monthNames = (): string[] =>
  Array.from({ length: 12 }, (_, i) => new Date(2026, i, 1).toLocaleDateString(locale(), { month: "long" }));

/** What a screen reader says of the photo `at` of a month with `all`. */
export const photoName = (month: string | null, at: number, all: number): string =>
  say("library.photo", {
    n: whole(at + 1),
    all: whole(all),
    month: month === null ? say("library.photo.undated") : monthName(month),
  });

/** What is said before "Einordnen" is pressed; empty if there is nothing to do. */
export function durationLine(photos: number, secondsEach: number): string {
  if (photos === 0) return "";
  const minutes = Math.round((photos * secondsEach) / 60);
  const hours = Math.round(minutes / 60);
  const time =
    photos * secondsEach < 60
      ? say("library.takes.moment")
      : minutes === 1
        ? say("library.takes.minute")
        : minutes <= 90
          ? say("library.takes.minutes", { n: whole(minutes) })
          : say("library.takes.hours", { n: whole(hours) });
  return say("library.takes", { time });
}

export interface FoundCounts {
  /** Words or a kind are looked for. */
  looks: boolean;
  found: number;
  /** All photos of the chosen source and period. */
  total: number;
  unlabelled: number;
  /** How many of those cannot be labelled now, as their folder is not connected. */
  away: number;
}

/** "143 von 28.410 · 9.200 noch nicht eingeordnet". */
export function foundLine({ looks, found, total, unlabelled, away }: FoundCounts): string {
  const open = unlabelled === 0 ? "" : say("labels.open", { n: whole(unlabelled) });
  const all = open !== "" && away > 0 ? say("library.away", { open, n: whole(Math.min(away, unlabelled)) }) : open;
  const parts = (...texts: string[]) => texts.filter((text) => text !== "");
  if (found === 0) return parts(say("labels.found.none"), all).join(" ");
  const what = looks
    ? say("labels.found", { found: whole(found), all: whole(total) })
    : say(found === 1 ? "folders.photos.one" : "folders.photos.many", { n: whole(found) });
  return parts(what, all).join(" · ");
}

/** Only photos of one source or period are shown. */
export const isNarrowed = ({ source, years, month }: LibraryQuery): boolean => source !== "all" || years !== null || month !== null;

/** The button that labels `open` photos: always all there are, also if fewer are shown. */
export const startOf = (open: number, query: LibraryQuery): string | null =>
  open === 0 ? null : say(isNarrowed(query) ? "labels.start.all" : "labels.start.rest");

/** The years of the two choices; an empty one leaves its end open. */
export const yearsOf = (from: string, to: string): [number, number] | null =>
  from === "" && to === "" ? null : [from === "" ? 1 : Number(from), to === "" ? 9999 : Number(to)];

/** The years to choose from, the newest first; the chosen one stays, whatever there is by now. */
export function yearOptions(years: [number, number] | null, chosen: string): number[] {
  const all = years === null ? [] : Array.from({ length: years[1] - years[0] + 1 }, (_, i) => years[1] - i);
  if (chosen !== "" && !all.includes(Number(chosen))) all.push(Number(chosen));
  return all.sort((a, b) => b - a);
}

/** The sources to choose from, with their values. */
export const sourceOptions = (folders: { id: string; path: string }[] | null): [string, string][] => [
  ["all", say("library.source.all")],
  ["tours", say("library.source.tours")],
  ...(folders ?? []).map(({ id, path }): [string, string] => [id, path]),
];

/** What was found last. Only the answer to the newest question counts. */
export class LibraryFinds {
  found: LibraryFound | null = null;
  /** What `found` or `failed` was asked with. */
  query: LibraryQuery | null = null;
  /** A code: why the last question had no answer. */
  failed: string | null = null;
  private asked = 0;
  private readonly find: (query: LibraryQuery) => Promise<LibraryFound>;

  constructor(find: (query: LibraryQuery) => Promise<LibraryFound>) {
    this.find = find;
  }

  /** `null`: the answer does not count any more. `fresh`: something else was asked than before. */
  async ask(query: LibraryQuery): Promise<{ fresh: boolean } | null> {
    const asked = ++this.asked;
    let found: LibraryFound | null = null;
    let failed: string | null = null;
    try {
      found = await this.find(query);
    } catch (e) {
      failed = codeOf(e);
    }
    if (asked !== this.asked) return null;
    const fresh = JSON.stringify(query) !== JSON.stringify(this.query);
    this.query = query;
    this.failed = failed;
    // The same photos stay in sight if only asking again failed.
    if (found !== null || fresh) this.found = found;
    return { fresh };
  }

  /** Another account is open, or none. */
  reset(): void {
    this.asked++;
    this.found = this.query = this.failed = null;
  }
}

/** Does one thing at a time; of those that wait only the newest. */
export class Latest {
  private busy = false;
  private next: (() => Promise<void>) | null = null;

  want(run: () => Promise<void>): void {
    this.next = run;
    void this.go();
  }

  /** What waits is not wanted any more. */
  drop(): void {
    this.next = null;
  }

  private async go(): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    while (this.next !== null) {
      const run = this.next;
      this.next = null;
      await run().catch(() => undefined);
    }
    this.busy = false;
  }
}

/** Does something that is asked for often only now and then: at once, then a while after it was over. */
export class Soon {
  private timer: ReturnType<typeof setTimeout> | undefined;
  private running = false;
  private again = false;
  private over = -Infinity;
  private readonly gapMs: number;
  private readonly run: () => Promise<void>;

  constructor(gapMs: number, run: () => Promise<void>) {
    this.gapMs = gapMs;
    this.run = run;
  }

  soon(): void {
    if (this.running) {
      this.again = true;
      return;
    }
    if (this.timer !== undefined) return;
    const wait = this.over + this.gapMs - performance.now();
    if (wait <= 0) void this.now();
    else this.timer = setTimeout(() => void this.now(), wait);
  }

  /** What was asked for is not wanted any more. */
  drop(): void {
    clearTimeout(this.timer);
    this.timer = undefined;
    this.again = false;
  }

  private async now(): Promise<void> {
    this.drop();
    this.running = true;
    try {
      await this.run();
    } finally {
      this.running = false;
      this.over = performance.now();
      if (this.again) this.soon();
    }
  }
}

function codeOf(e: unknown): string {
  const code = typeof e === "object" && e !== null ? (e as { code?: unknown }).code : null;
  return typeof code === "string" ? code : "unknown";
}
