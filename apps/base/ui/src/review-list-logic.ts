// What the list of a review shows and offers, and which change of the core each
// action is. Pure and without the DOM.

// No run-time imports, so `node --test` can load it. The page hands over its `t`
// once (`speakWith`), so the texts stay in `de.ts`.

import type { Activity, BookModels, GuessedDayKind, ReviewAt, ReviewChapter, ReviewDay, ReviewEdit, ReviewList, ReviewRow } from "./api";
import type { MessageKey } from "./i18n";

type Say = (key: MessageKey, values?: Record<string, string | number>) => string;
let say: Say = (key) => key;

export function speakWith(texts: Say): void {
  say = texts;
}

/** So much fits, as in `edit.rs`. */
export const MOST_OF_TITLE = 80;
export const MOST_OF_KEYWORDS = 300;

// --- what stands where -----------------------------------------------------------
//
// Every row has a key: "chapter <id>", "day <chapter> <date>", "recording <id>",
// "loose <date>", "left <chapter or -> <date> <tours, with + between them>", without
// tours "left <chapter or -> <date> <n>", and the groups without a chapter "between",
// "loose" and "left". So a row is found again wherever it stands.

export const chapterKey = (id: string): string => `chapter ${id}`;
export const dayKey = (chapter: string, date: string): string => `day ${chapter} ${date}`;

/** The chapter a key is of, or the day of it. */
export function chapterOf(key: string): string | null {
  const [kind, id] = key.split(" ");
  return kind === "chapter" || kind === "day" ? id! : null;
}

export interface DayView {
  key: string;
  day: ReviewDay;
  /** "5. August – 7. August", or "geht weiter". */
  lasts: string;
  /** `null`: it has no tick of its own. */
  ticked: boolean | null;
}

export interface GroupView {
  key: string;
  title: string;
  /** "3. – 8. August · 300 km · 60 Fotos" */
  facts: string;
  /** `null`: it has no tick. */
  ticked: boolean | null;
  /** `null`: it has none, as a month, which gets no text. */
  keywords: string | null;
  /** What to know of the group, once it is open. */
  note: string;
  days: DayView[];
}

const counted = (key: string, n: number): string => say(`${key}.${n === 1 ? "one" : "many"}` as MessageKey, { n });
const facts = (parts: string[]): string => parts.filter((part) => part !== "").join(" · ");
/** "12 Fotos"; empty without any. */
export const photosText = (n: number): string => (n === 0 ? "" : counted("reviews.list.photos", n));
/** "11 von 12 Fotos" if some are not to be in the book. */
export function rowPhotos({ photos, photos_without }: ReviewDay): string {
  const n = photos - photos_without.length;
  return n === photos ? photosText(photos) : say(`reviews.list.photos.some.${photos === 1 ? "one" : "many"}`, { n, all: photos });
}
/** What a screen reader says of the button that unfolds them. */
export const photosLabel = (day: ReviewDay): string => say("reviews.list.photos.of", { photos: rowPhotos(day), day: day.when, name: day.name });

function dayView(key: string, day: ReviewDay, ticked: boolean | null = null): DayView {
  const lasts = day.until !== null ? say("reviews.list.until", { day: day.until }) : day.goes_on ? say("reviews.list.goes_on") : "";
  return { key, day, lasts, ticked };
}

/** Two may be left out of one day: their tours tell them apart, and without any their order. */
function leftOut(list: ReviewList): DayView[] {
  const seen = new Map<string, number>();
  return list.left_out.map((day) => {
    const same = ["left", day.chapter ?? "-", day.date, ...(day.tours.length > 0 ? [day.tours.join("+")] : [])].join(" ");
    const n = seen.get(same) ?? 0;
    seen.set(same, n + 1);
    return dayView(day.tours.length > 0 && n === 0 ? same : `${same} ${n}`, day);
  });
}

/** All rows in their order. */
export function groupsOf(list: ReviewList): GroupView[] {
  const groups: GroupView[] = list.chapters.map((chapter) => ({
    key: chapterKey(chapter.id),
    title: chapter.title,
    facts: facts([chapter.when, chapter.values, photosText(chapter.photos)]),
    ticked: chapter.ticked,
    keywords: isMonth(chapter) ? null : chapter.keywords,
    note: "",
    days: chapter.days.map((day) => dayView(dayKey(chapter.id, day.date), day, day.ticked)),
  }));
  const other = (key: "between" | "loose" | "left", told: string, days: DayView[], ticked: boolean | null = null) =>
    groups.push({ key, title: say(`reviews.list.${key}`), facts: told, ticked, keywords: null, note: say(`reviews.list.${key}.note`), days });
  const { between, loose } = list;
  if (between !== null) {
    other("between", between.values, between.recordings.map((day) => dayView(`recording ${day.id}`, day)), between.ticked);
  }
  if (loose.length > 0) other("loose", counted("reviews.list.days", loose.length), loose.map((day) => dayView(`loose ${day.date}`, day)));
  if (list.left_out.length > 0) other("left", counted("reviews.list.entries", list.left_out.length), leftOut(list));
  return groups;
}

/** The groups that are closed at first: what has no pages of its own. */
export const isClosedAtFirst = (key: string): boolean => !key.startsWith("chapter ");

const chapterIn = (list: ReviewList, id: string | null): ReviewChapter | undefined => list.chapters.find((chapter) => chapter.id === id);

/** The day of a row, not of a group. */
export function dayOf(list: ReviewList, key: string): ReviewDay | null {
  const [kind, first, date] = key.split(" ");
  if (first === undefined) return null;
  const isOf = (day: ReviewDay, on: string | undefined) => day.date === on;
  switch (kind) {
    case "day":
      return chapterIn(list, first)?.days.find((day) => isOf(day, date)) ?? null;
    case "recording":
      return list.between?.recordings.find(({ id }) => id === first) ?? null;
    case "loose":
      return list.loose.find((day) => isOf(day, first)) ?? null;
    default:
      return leftOut(list).find((one) => one.key === key)?.day ?? null;
  }
}

/** What tells a day from another one of that date. */
const marksOf = ({ tours, recorded, what, photos }: ReviewDay): string => JSON.stringify([tours, recorded, what, photos]);

/**
 * Where a chapter or a day is by now: a day may have come into another chapter since the
 * user clicked on it in the list `clicked`. One that had that date then has a day of its
 * own, as a month beside a journey, which may have gone elsewhere, too: so only the same
 * day is followed. `null`: nowhere.
 */
export function whereNow(list: ReviewList, key: string, clicked: ReviewList): string | null {
  const [kind, id, date] = key.split(" ");
  if (kind === "chapter") return chapterIn(list, id!) ? key : null;
  if (dayOf(list, key) !== null) return key;
  const was = dayOf(clicked, key);
  if (kind !== "day" || was === null) return null;
  const others = list.chapters.filter((chapter) => {
    const found = dayOf(list, dayKey(chapter.id, date!));
    return found !== null && marksOf(found) === marksOf(was) && dayOf(clicked, dayKey(chapter.id, date!)) === null;
  });
  return others.length === 1 ? dayKey(others[0]!.id, date!) : null;
}

/** Where the core finds it; `null` for a group and for what is left out. */
function atOf(key: string): ReviewAt | null {
  const [kind, first, date] = key.split(" ");
  if (first === undefined) return null;
  if (kind === "day") return { day: { chapter: first, date: date! } };
  if (kind === "recording") return { between: first };
  return kind === "loose" ? { loose: first } : null;
}

/** Where the core finds the photos of a row, and their `photos_key`; `null`: it is no day, or not there. */
export function photosAt(list: ReviewList, key: string): { at: ReviewRow; of: string } | null {
  const day = dayOf(list, key);
  if (day === null) return null;
  const at = atOf(key) ?? { left_out: leftOut(list).findIndex((one) => one.key === key) };
  return { at, of: day.photos_key };
}

// --- what is offered ---------------------------------------------------------------

const isMonth = ({ kind }: ReviewChapter): boolean => typeof kind === "object";
/** A month takes no days of others. A tour of several days may reach into the next one. */
const takes = ({ kind }: ReviewChapter, day: ReviewDay): boolean =>
  typeof kind !== "object" ||
  (day.until === null && day.date.startsWith(`${kind.month.year}-${String(kind.month.month).padStart(2, "0")}-`));

/** Where a day can go; `own`: it can have a chapter of its own. */
export function targetsOf(list: ReviewList, key: string): { chapters: ReviewChapter[]; own: boolean } {
  const day = dayOf(list, key);
  if (day === null || atOf(key) === null) return { chapters: [], own: false };
  const from = chapterIn(list, chapterOf(key));
  const isOnly = from?.days.length === 1;
  // A month cannot lose its last day.
  if (from && isOnly && isMonth(from)) return { chapters: [], own: false };
  return { chapters: list.chapters.filter((chapter) => chapter !== from && takes(chapter, day)), own: !isOnly };
}

const lengthOf = (text: string): number => [...text].length;

/** The one below, if the chapter can take its days. */
export function nextToJoin(list: ReviewList, id: string): { next: ReviewChapter; fits: boolean } | null {
  const at = list.chapters.findIndex((chapter) => chapter.id === id);
  const [chapter, next] = [list.chapters[at], list.chapters[at + 1]];
  if (!chapter || !next || isMonth(chapter) || isMonth(next)) return null;
  const keywords = [chapter, next].map((one) => one.keywords.trim()).filter((words) => words !== "");
  return { next, fits: lengthOf(keywords.join(", ")) <= MOST_OF_KEYWORDS };
}

export type Offer = "rename" | "join" | "move" | "split" | "kind" | "sport" | "leave_out";

/** The menu of a row. `sportOf`: the sport of a tour that can have another one, else `null`. */
export function offersOf(list: ReviewList, key: string, sportOf: (tour: string) => Activity | null): Offer[] {
  const chapter = chapterIn(list, chapterOf(key));
  if (chapter && key === chapterKey(chapter.id)) {
    return ["rename", ...(nextToJoin(list, chapter.id) ? (["join"] as const) : []), "leave_out"];
  }
  const day = dayOf(list, key);
  if (day === null || atOf(key) === null) return [];
  const offers: Offer[] = [];
  const { chapters, own } = targetsOf(list, key);
  if (chapters.length > 0 || own) offers.push("move");
  if (chapter && !isMonth(chapter) && chapter.days[0] !== day) offers.push("split");
  if (chapter && !day.recorded) offers.push("kind");
  if (sportsOf(day, sportOf).length > 0) offers.push("sport");
  // A tour of several days is left out as a whole, on its first day.
  if (!day.goes_on) offers.push("leave_out");
  return offers;
}

/** The tours of a day whose sport can be changed. */
export const sportsOf = (day: ReviewDay | null, sportOf: (tour: string) => Activity | null): string[] =>
  (day?.tours ?? []).filter((tour) => ![null, "flight"].includes(sportOf(tour)));

/** What a day nobody recorded can be called. */
export const KINDS: readonly GuessedDayKind[] = ["ski", "mountains", "climbing", "bike", "outdoors", "away", "home"];

// --- the changes ---------------------------------------------------------------------

/**
 * The change that is due in the list as it is by then, asked for in the list `clicked`;
 * `null`: it is there already, or does not fit any more.
 */
export type ListStep = (now: ReviewList, clicked: ReviewList) => ReviewEdit | null;

export const tick = (key: string, on: boolean): ListStep => (now, clicked) => {
  if (key === "between") return now.between === null || now.between.ticked === on ? null : { tick_between: on };
  const there = whereNow(now, key, clicked);
  const chapter = there === null ? undefined : chapterIn(now, chapterOf(there));
  if (!chapter || there === null) return null;
  if (there === chapterKey(chapter.id)) return chapter.ticked === on ? null : { tick_chapter: { chapter: chapter.id, on } };
  const day = dayOf(now, there)!;
  return day.ticked === on ? null : { tick_day: { chapter: chapter.id, date: day.date, on } };
};

/** What was typed as a title, to be sent; `null`: it is the one that was there. */
export const typedTitle = (before: string, typed: string): string | null => (typed.trim() === before ? null : typed.trim());

export const callKind = (key: string, what: GuessedDayKind): ListStep => (now, clicked) => {
  const there = whereNow(now, key, clicked);
  const day = there === null ? null : dayOf(now, there);
  if (day === null || day.recorded || day.what === what) return null;
  return { kind: { chapter: chapterOf(there!)!, date: day.date, what } };
};

/** `to` `null`: into a chapter of its own. */
export const move = (key: string, to: string | null): ListStep => (now, clicked) => {
  const there = whereNow(now, key, clicked);
  if (there === null) return null;
  const { chapters, own } = targetsOf(now, there);
  const can = to === null ? own : chapters.some((chapter) => chapter.id === to);
  return can ? { move: { from: atOf(there)!, to } } : null;
};

/** `next` is the one that was below when the user chose it. */
export const join = (id: string, next: string): ListStep => (now) => {
  const found = nextToJoin(now, id);
  return found?.fits && found.next.id === next ? { join: { chapter: id } } : null;
};

export const split = (key: string): ListStep => (now, clicked) => {
  const there = whereNow(now, key, clicked);
  const chapter = there === null ? undefined : chapterIn(now, chapterOf(there));
  const day = there === null ? null : dayOf(now, there);
  if (!chapter || day === null || isMonth(chapter) || chapter.days[0] === day) return null;
  return { split: { chapter: chapter.id, from: day.date } };
};

export const leaveOut = (key: string): ListStep => (now, clicked) => {
  const there = whereNow(now, key, clicked);
  if (there === null) return null;
  if (there.startsWith("chapter ")) return { leave_out_chapter: { chapter: chapterOf(there)! } };
  const at = atOf(there);
  return at === null || dayOf(now, there)!.goes_on ? null : { leave_out: at };
};

/** What the rows have in common that only a number tells apart; of others `undefined`. */
const numberedAs = (key: string): string | undefined => /^(.* )\d+$/.exec(key)?.[1];

/**
 * Those before it may have been taken back meanwhile. If only a number tells it apart and
 * there are fewer now, it may be the number of another one.
 */
export const takeBack = (key: string): ListStep => (now, clicked) => {
  const at = leftOut(now).findIndex((day) => day.key === key);
  const numbered = numberedAs(key);
  const like = (list: ReviewList) => leftOut(list).filter((day) => numberedAs(day.key) === numbered).length;
  return at < 0 || (numbered !== undefined && like(now) !== like(clicked)) ? null : { take_back: { at } };
};

/** The row that has the photos one had in the list `clicked`: they go along with their day, wherever it is by now. */
function withPhotosOf(now: ReviewList, key: string, clicked: ReviewList): string | null {
  const of = dayOf(clicked, key)?.photos_key;
  if (of === undefined || dayOf(now, key)?.photos_key === of) return whereNow(now, key, clicked);
  const rows = groupsOf(now).flatMap(({ days }) => days);
  return rows.find(({ day }) => day.photos_key === of)?.key ?? whereNow(now, key, clicked);
}

/** Whether a photo of a row may be in the book. */
export const takePhoto = (key: string, photo: string, on: boolean): ListStep => (now, clicked) => {
  const there = withPhotosOf(now, key, clicked);
  const day = there === null ? null : dayOf(now, there);
  if (day === null || day.photos_without.includes(photo) !== on) return null;
  return { photo: { at: photosAt(now, there!)!.at, photo, on } };
};

// --- after a change ---------------------------------------------------------------------

/** A row that may get the focus; `inSight`: only if the user sees it. */
export interface Next {
  key: string;
  inSight: boolean;
}

/**
 * Who gets the focus once the row `key` that had it was changed, the best one first:
 * the row itself, wherever it stands; a day that went elsewhere, if that is in sight;
 * else the next one of its group, one before it, the group, and the other groups.
 */
export function focusAfter(before: ReviewList, after: ReviewList, key: string): Next[] {
  const [old, now] = [groupsOf(before), groupsOf(after)];
  const there = new Set(now.flatMap((group) => [group.key, ...group.days.map((day) => day.key)]));
  const found: Next[] = [];
  const add = (keys: string[], inSight = false) =>
    keys.filter((one) => there.has(one) && !found.some((other) => other.key === one)).forEach((one) => found.push({ key: one, inSight }));
  add([key]);
  const [kind, , date] = key.split(" ");
  if (kind === "day" && found.length === 0) {
    const known = new Set(old.flatMap((group) => group.days.map((day) => day.key)));
    add(after.chapters.map((chapter) => dayKey(chapter.id, date!)).filter((one) => !known.has(one)), true);
  }
  const at = old.findIndex((group) => group.key === key || group.days.some((day) => day.key === key));
  if (at >= 0) {
    const days = old[at]!.days.map((day) => day.key);
    const place = days.indexOf(key);
    if (place >= 0) add([...days.slice(place + 1), ...days.slice(0, place).reverse()]);
    const groups = old.map((group) => group.key);
    add([groups[at]!, ...groups.slice(at + 1), ...groups.slice(0, at).reverse()]);
  }
  return found;
}

/** The row that stays where it is on the screen: the one worked on, else the first in sight that is still there. */
export function heldRow(inSight: readonly string[], working: string | null, now: ReadonlySet<string>): string | null {
  if (working !== null && inSight.includes(working) && now.has(working)) return working;
  return inSight.find((key) => now.has(key)) ?? null;
}

// --- texts ---------------------------------------------------------------------------------

/** "2 Touren fallen auf: …"; empty without any. */
export const suspectsText = (n: number): string => (n === 0 ? "" : counted("reviews.list.suspects", n));

/** What stays plain without a model, or with one that can only judge; empty: nothing does. */
export function plainText({ used, choices, problem }: Pick<BookModels, "used" | "choices" | "problem">): string {
  if (used.judge === null) return say(problem === "ollama_silent" ? "reviews.list.plain.silent" : "reviews.list.plain.all");
  // The one that judges the photos also reads the texts: it has to be able to write.
  const reads = choices.writer.some(({ name }) => name === used.judge);
  return used.writer !== null && reads ? "" : say("reviews.list.plain.texts");
}

/** So many tours are named at most. */
const NAMED = 3;

/** "„Seeweg“, „Runde“ und 2 weitere" */
function listed(names: readonly string[]): string {
  const quoted = names.slice(0, NAMED).map((name) => `„${name}“`);
  const more = names.length - quoted.length;
  const last = more > 0 ? say("reviews.list.sport.more", { n: more }) : quoted.pop()!;
  return [quoted.join(", "), last].filter((part) => part !== "").join(say("reviews.list.sport.and"));
}

/** The question before the sport of tours is changed; `names` of all of them. */
export const sportQuestion = (n: number, sport: Activity, names: readonly string[]): string =>
  say(`reviews.list.sport.${sport === "other" ? "none" : "ask"}.${n === 1 ? "one" : "many"}`, { n, sport: say(`activity.${sport}`), names: listed(names) });

/**
 * Puts `rows` into `parent` in this order, and takes all others out. The one with the
 * focus is never moved, as it would lose it.
 */
export function placeRows(parent: HTMLElement, rows: readonly HTMLElement[], focused: Element | null): void {
  const stay = new Set<Element>(rows);
  for (const old of [...parent.children]) if (!stay.has(old)) old.remove();
  const still = rows.findIndex((row) => row.contains(focused));
  for (let i = rows.length - 1; i >= 0; i--) {
    const next = rows[i + 1] ?? null;
    if (i !== still && (rows[i]!.parentElement !== parent || rows[i]!.nextElementSibling !== next)) parent.insertBefore(rows[i]!, next);
  }
}
