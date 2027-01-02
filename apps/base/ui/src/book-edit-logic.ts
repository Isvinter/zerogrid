// What can be changed in a finished book, how it is named and how it is taken
// back. Pure and without the DOM.

// No run-time imports, so `node --test` can load it. The page hands over its
// `t` once (`speakWith`), so the texts stay in `de.ts`.

import type { BookCandidate, BookCandidates, BookEdit, BookModels, BookPart, BookText, Crop, FoundPhotos, OpenBook, Spot, TextForm } from "./api";
import type { MessageKey } from "./i18n";

type Say = (key: MessageKey, values?: Record<string, string | number>) => string;
let say: Say = (key) => key;

export function speakWith(texts: Say): void {
  say = texts;
}

export interface Size {
  width: number;
  height: number;
}

/** What can be chosen; `key` names it as long as the book is open. */
export type Place = { key: string } & (
  | { what: "photo"; photo: string }
  | { what: "cover"; photo: string }
  | { what: "text"; which: BookText }
);

export interface Change {
  /** The key of the place it was made at; `null`: of the whole spread. */
  place: string | null;
  text: string;
  undo: BookEdit;
}

/** Width of a page in millimetres. */
const PAGE_WIDTH = 297;
/** Places whose upper edges are this near, in millimetres, stand side by side. */
const ROW = 10;
/** A photo of which less than this part is cut off counts as shown in full. */
const LEAST_CUT = 0.005;
/** How much of a text is read out with its place. */
const EXCERPT = 80;

// --- the places -----------------------------------------------------------------

export function textPlace(which: BookText): Place {
  return { key: textKey(which), what: "text", which };
}

function textKey(which: BookText): string {
  if (which === "Title") return "title";
  if ("Caption" in which) return `caption:${which.Caption}`;
  if ("DayText" in which) return `day:${which.DayText}`;
  return `${which.Quote.second ? "second" : "quote"}:${which.Quote.day}`;
}

export function photoPlace(photo: string): Place {
  return { key: `photo:${photo}`, what: "photo", photo };
}

export function placeOf(spot: Spot): Place {
  switch (spot.kind) {
    case "photo":
      return photoPlace(spot.photo);
    // The same place whatever photo is on it.
    case "cover":
      return { key: "cover", what: "cover", photo: spot.photo };
    case "caption":
      return textPlace({ Caption: spot.photo });
    case "day_text":
      return textPlace({ DayText: spot.day });
    case "quote":
    case "second":
      return textPlace({ Quote: { day: spot.day, second: spot.kind === "second" } });
    case "title":
      return textPlace("Title");
  }
}

/** The spots as one reads them: the left page first, in rows, each photo before its caption. */
export function inOrder(spots: Spot[]): Spot[] {
  const page = ({ x, w }: Spot) => (x + w / 2 < PAGE_WIDTH ? 0 : 1);
  const heads = spots.filter(({ kind }) => kind !== "caption").sort((a, b) => page(a) - page(b) || a.y - b.y);
  const rows: Spot[][] = [];
  for (const spot of heads) {
    const first = rows.at(-1)?.[0];
    if (first && page(first) === page(spot) && spot.y - first.y < ROW) rows.at(-1)!.push(spot);
    else rows.push([spot]);
  }
  const captionOf = (spot: Spot) =>
    spots.filter((other) => other.kind === "caption" && spot.kind === "photo" && other.photo === spot.photo);
  return rows.flatMap((row) => row.sort((a, b) => a.x - b.x)).flatMap((spot) => [spot, ...captionOf(spot)]);
}

const hasSpot = (part: BookPart, key: string) => part.spots.some((spot) => placeOf(spot).key === key);

/** Whether a place can be chosen on a part. A text may have lost its spot, by being cleared or by another layout. */
export function isThere(book: OpenBook, at: number, place: Place): boolean {
  const part = book.parts[at];
  if (!part || part.left_out) return false;
  return hasSpot(part, place.key) || (place.what === "text" && part.texts.some((which) => textKey(which) === place.key));
}

/** The part a place is on; `null`: on none that is seen. */
export function partOf(book: OpenBook, place: Place): number | null {
  const at = book.parts.findIndex((_, i) => isThere(book, i, place));
  return at < 0 ? null : at;
}

/** The part left out of the book that has a place; `null`: none has it. Such a part may have no spots any more. */
export function leftOutPartOf(book: OpenBook, place: Place): number | null {
  const { photos } = book;
  const has = (part: BookPart) => {
    if (hasSpot(part, place.key)) return true;
    if (place.what !== "text") return false;
    const { which } = place;
    if (which === "Title" || !("Caption" in which)) return part.texts.some((text) => textKey(text) === place.key);
    return photos[which.Caption]?.left_out === false && part.photos.some(({ photo }) => photo === which.Caption);
  };
  const at = book.parts.findIndex((part) => part.left_out && has(part));
  return at < 0 ? null : at;
}

/** The time a photo was taken, as a clock on the spot showed it. */
export function photoTime(taken: number | null): string {
  return taken === null ? "" : new Date(taken).toISOString().slice(11, 16);
}

export function photoName(taken: number | null): string {
  return taken === null ? say("books.place.photo") : say("books.place.photo.at", { time: photoTime(taken) });
}

/** The name of a photo of the book; those of the same minute are numbered from the second on. */
function bookPhotoName({ photos }: OpenBook, photo: string): string {
  const minute = (id: string) => {
    const taken = photos[id]?.taken ?? null;
    return taken === null ? null : Math.floor(taken / 60_000);
  };
  const name = photoName(photos[photo]?.taken ?? null);
  const alike = Object.keys(photos).filter((id) => minute(id) === minute(photo));
  // Not in the order of the pages: another layout must not change a name.
  alike.sort((a, b) => (photos[a]?.taken ?? 0) - (photos[b]?.taken ?? 0) || (a < b ? -1 : 1));
  const n = alike.indexOf(photo) + 1;
  return n > 1 ? say("books.place.photo.more", { photo: name, n }) : name;
}

export function placeName(book: OpenBook, place: Place): string {
  if (place.what === "cover") return say("books.place.cover");
  if (place.what === "photo") return bookPhotoName(book, place.photo);
  const { which } = place;
  if (which === "Title") return say("books.place.title");
  if ("Caption" in which) {
    return say("books.place.caption", { photo: bookPhotoName(book, which.Caption) });
  }
  if ("DayText" in which) return say("books.place.day_text", { day: book.days[which.DayText]?.heading ?? "" });
  const { day, second } = which.Quote;
  return say(second ? "books.place.second" : "books.place.quote", { day: book.days[day]?.heading ?? "" });
}

/** The name of a place with the beginning of its text, to be read out. */
export function spotLabel(book: OpenBook, place: Place): string {
  const name = placeName(book, place);
  if (place.what !== "text") return name;
  const words = Array.from(shown(textOf(book, place.which)));
  const text = words.length > EXCERPT ? `${words.slice(0, EXCERPT).join("")} …` : words.join("");
  return `${name}: ${text || say("books.place.empty")}`;
}

// --- the texts ------------------------------------------------------------------

/** `null`: there is no such text. */
export function textOf(book: OpenBook, which: BookText): TextForm | null {
  if (which === "Title") return book.title;
  if ("Caption" in which) return book.photos[which.Caption]?.caption ?? null;
  if ("DayText" in which) return book.days[which.DayText]?.text ?? null;
  const day = book.days[which.Quote.day];
  return (which.Quote.second ? day?.second : day?.quote) ?? null;
}

export const shown = (form: TextForm | null): string => (form === null ? "" : (form.edited ?? form.suggested));

/** The words typed for a text, as they are stored: a title and a caption are one line. */
export function typedText(which: BookText, typed: string): string {
  return (isLine(which) ? typed.replace(/\s+/g, " ") : typed).trim();
}

/** The most characters of a wish, as in the core. */
export const WISH_CHARS = 300;

/** What the user wants of a new text; `null` if nothing. */
export const typedWish = (typed: string): string | null => typed.replace(/\s+/g, " ").trim() || null;

/** Whether a wish typed for the text `of` is still for the one at `key`; `of` `null`: for none. */
export const wishStays = (of: { book: string; key: string } | null, book: string, key: string): boolean =>
  of !== null && of.book === book && of.key === key;

export const isLine = (which: BookText): boolean => which === "Title" || "Caption" in which;

function most(book: OpenBook, which: BookText): number {
  if (which === "Title") return book.most.title;
  if ("Caption" in which) return book.most.caption;
  return "DayText" in which ? book.most.day_text : book.most.quote;
}

/** Counted as the core does: code points, without blanks around. */
export function counter(book: OpenBook, which: BookText, typed: string): { text: string; over: boolean } {
  const n = Array.from(typedText(which, typed)).length;
  const of = most(book, which);
  return { text: say("books.text.count", { n, most: of }), over: n > of };
}

/** The edit that gives a text these words; `null`: those suggested. */
export function setText(which: BookText, text: string | null): BookEdit {
  if (which === "Title") return { Title: text };
  if ("Caption" in which) return { Caption: { photo: which.Caption, text } };
  if ("DayText" in which) return { DayText: { day: which.DayText, text } };
  return { Quote: { ...which.Quote, text } };
}

/** The text an edit gives words to; `null`: it is about something else. */
export function textEdited(edit: BookEdit): BookText | null {
  if ("Title" in edit) return "Title";
  if ("Take" in edit) return edit.Take.which;
  if ("Caption" in edit) return { Caption: edit.Caption.photo };
  if ("DayText" in edit) return { DayText: edit.DayText.day };
  if ("Quote" in edit) return { Quote: { day: edit.Quote.day, second: edit.Quote.second } };
  return null;
}

/** The words an edit gives to a text; `null`: those suggested. */
function wordsOf(edit: BookEdit): string | null | undefined {
  if ("Title" in edit) return edit.Title;
  if ("Take" in edit) return edit.Take.text;
  if ("Caption" in edit) return edit.Caption.text;
  if ("DayText" in edit) return edit.DayText.text;
  return "Quote" in edit ? edit.Quote.text : undefined;
}

/** Whether the book has the text of an edit already. */
export function hasText(book: OpenBook, edit: BookEdit): boolean {
  const which = textEdited(edit);
  const form = which && textOf(book, which);
  if (form === null) return false;
  const words = wordsOf(edit);
  return words === null ? form.edited === null : shown(form) === words;
}

/** Whether the text of an edit has a place on a page that is printed. That it can be chosen is not enough. */
export function isPrinted(book: OpenBook, edit: BookEdit): boolean {
  const which = textEdited(edit);
  return which !== null && book.parts.some((part) => !part.left_out && hasSpot(part, textKey(which)));
}

/**
 * Whether a text holds an emoji: none is printed. Not every sign the fonts of
 * a book lack; ©, ® and ™ they have.
 */
export function hasEmoji(text: string): boolean {
  return /(?![©®™])\p{Extended_Pictographic}\uFE0F|(?=[\u2600-\u27BF\u{1F000}-\u{1FAFF}])\p{Extended_Pictographic}|\p{Emoji_Presentation}|\u20E3/u.test(text);
}

/** The text has words but no place on the page: it is stored, not printed. */
export function lacksPlace(book: OpenBook, at: number, which: BookText): boolean {
  const part = book.parts[at];
  return part !== undefined && shown(textOf(book, which)) !== "" && !hasSpot(part, textKey(which));
}

/** What to say of the quotes without a place that are not among the changes; empty if there are none. */
export function quotesLost(book: OpenBook, at: number): string {
  const part = book.parts[at];
  if (!part || part.left_out) return "";
  const lost = part.texts.filter(
    (which) => which !== "Title" && "Quote" in which && textOf(book, which)?.edited === null && lacksPlace(book, at, which),
  );
  if (lost.length === 0) return "";
  return lost.length === 1 ? say("books.edit.quote_lost.one") : say("books.edit.quote_lost", { n: lost.length });
}

// --- what was changed -----------------------------------------------------------

/** What was changed on a part of the book, with the edit that takes each back. */
export function changes(book: OpenBook, at: number): Change[] {
  const part = book.parts[at];
  if (!part) return [];
  const spread = at - 1;
  const found: Change[] = [];
  const ofText = (which: BookText) => {
    const form = textOf(book, which);
    if (form === null || form.edited === null) return;
    const what = placeName(book, textPlace(which));
    const key = form.edited === "" ? "cleared" : form.by_model ? "rewritten" : "edited";
    const text = say(`books.change.${key}`, { what });
    const lost = lacksPlace(book, at, which);
    found.push({ place: textKey(which), text: lost ? say("books.change.no_place", { change: text }) : text, undo: setText(which, null) });
  };
  const ofCrop = (photo: string, place: Place) => {
    if (!book.photos[photo]?.crop_edited) return;
    const text = say("books.change.crop", { what: placeName(book, place) });
    found.push({ place: place.key, text, undo: { Crop: { photo, crop: null } } });
  };

  if (part.layout_edited) {
    found.push({ place: null, text: say("books.change.layout"), undo: { Layout: { spread, next: false } } });
  }
  part.texts.forEach(ofText);
  for (const { photo, suggested } of part.photos) {
    const place = photoPlace(photo);
    const what = placeName(book, place);
    const out = book.photos[photo]?.left_out === true;
    if (out) {
      found.push({ place: null, text: say("books.change.left_out", { what }), undo: { LeaveOut: { spread, photo, out: false } } });
    }
    if (photo !== suggested) {
      const undo = { Replace: { spread, photo, with: null } };
      found.push({ place: place.key, text: say("books.change.replaced", { what }), undo });
    }
    // Nobody sees how the rest of it was changed.
    if (out) continue;
    ofCrop(photo, place);
    ofText({ Caption: photo });
  }
  const { cover } = book;
  if (at === 0 && cover.photo !== null) {
    const place: Place = { key: "cover", what: "cover", photo: cover.photo };
    if (cover.photo !== cover.suggested) {
      found.push({ place: place.key, text: say("books.change.replaced", { what: placeName(book, place) }), undo: { Cover: null } });
    }
    ofCrop(cover.photo, place);
  }
  return found;
}

// --- the photos -----------------------------------------------------------------

/** The part of the width and of the height of a photo that a place shows. */
function seenPart(photo: Size, place: Size): Size {
  const scale = Math.max(place.width / photo.width, place.height / photo.height);
  const part = (side: number, whole: number) => {
    const seen = side / (whole * scale);
    return seen > 1 - LEAST_CUT ? 1 : seen;
  };
  return { width: part(place.width, photo.width), height: part(place.height, photo.height) };
}

/** Whether something of the photo is cut off there. */
export function canMove(photo: Size, place: Size): boolean {
  const { width, height } = seenPart(photo, place);
  return width < 1 || height < 1;
}

/** The crop after the photo was moved by `dx` and `dy`, in the unit of `place`; it stays within the photo. */
export function moveCrop(crop: Crop, dx: number, dy: number, photo: Size, place: Size): Crop {
  const scale = Math.max(place.width / photo.width, place.height / photo.height);
  const seen = seenPart(photo, place);
  const moved = (centre: number, by: number, part: number, whole: number) => {
    // In that direction nothing is cut off here; another place may cut there.
    if (part === 1) return centre;
    return clampTo(clampTo(centre, part) - by / (whole * scale), part);
  };
  return { x: moved(crop.x, dx, seen.width, photo.width), y: moved(crop.y, dy, seen.height, photo.height) };
}

/** The centre of a part of the photo, so that the part stays within it. */
const clampTo = (centre: number, part: number) => Math.max(part / 2, Math.min(centre, 1 - part / 2));

/** The crop as `object-position`, in percent. */
export function cropPosition(crop: Crop, photo: Size, place: Size): Crop {
  const seen = seenPart(photo, place);
  const percent = (centre: number, part: number) =>
    part === 1 ? 50 : ((clampTo(centre, part) - part / 2) / (1 - part)) * 100;
  return { x: percent(crop.x, seen.width), y: percent(crop.y, seen.height) };
}

/** A photo at a place of a book. */
export interface PlacedPhoto {
  book: string;
  key: string;
  photo: string;
}

export const isSamePhoto = (a: PlacedPhoto, b: PlacedPhoto): boolean => a.book === b.book && a.key === b.key && a.photo === b.photo;

/** Where moving a photo begins: as it was `told` last at that place, as the book may not have it yet. */
export function cropToStart(last: (PlacedPhoto & { told: Crop }) | null, now: PlacedPhoto, crop: Crop): Crop {
  return last !== null && isSamePhoto(last, now) ? last.told : crop;
}

/** The crop of the photo `undone` goes back to the suggested one, which is not known before the book has it. */
export function cropWaits(book: { photos: Readonly<Record<string, { crop_edited: boolean }>> }, photo: string, undone: string | null): boolean {
  return photo === undone && book.photos[photo]?.crop_edited === true;
}

/** The line below "Ausschnitt schieben". `seen`: the page in sight is that of the book as it is now. */
export function cropNote(moving: boolean, can: boolean, seen: boolean): string {
  if (moving) return say("books.photo.crop.hint");
  return can || !seen ? "" : say("books.photo.crop.lock");
}

/** The photos to choose from, but none that is unfit, or only `hits`, whatever they are. The unused ones come first; for the cover those seen in the book. */
export function tilesOf({ photos }: BookCandidates, cover: boolean, hits: ReadonlySet<string> | null = null): BookCandidate[] {
  const ordered = cover ? [...photos.filter(({ used }) => used), ...photos.filter(({ used }) => !used)] : photos;
  return ordered.filter(({ photo, unfit }) => (hits === null ? !unfit : hits.has(photo)));
}

/**
 * What the search says of `all` photos to choose from; `labelled` is what it
 * finds without words. The book also has photos whose tour is deleted: they
 * have no label and cannot get one. `named`: somebody has a name, which the
 * search finds too. `null`: too few to search.
 */
export function tileLabels(all: number, labelled: Pick<FoundPhotos, "found" | "unlabelled">, named = false) {
  if (all < 2) return null;
  const n = labelled.found.length;
  return { all, unlabelled: all - n, can: labelled.unlabelled > 0, searchable: n > 0 || named };
}

/** What stands above the photos to choose from, and below them. `hits`: only these are shown. */
export function offerNotes(offer: BookCandidates, cover: boolean, hits: ReadonlySet<string> | null): { note: string; rest: string } {
  const unread = offer.unread !== null && hits === null ? say("books.photo.unread") : "";
  const swaps = !cover && tilesOf(offer, cover, hits).some(({ used }) => used);
  const none = hits === null && unread === "" && tilesOf(offer, cover).length === 0;
  return {
    note: none ? say("books.photo.none") : swaps ? say("books.photo.used.hint") : "",
    rest: [unread, goneLine(offer.gone)].filter((line) => line !== "").join(" "),
  };
}

export function goneLine(gone: number): string {
  if (gone === 0) return "";
  return gone === 1 ? say("books.photo.gone.one") : say("books.photo.gone", { n: gone });
}

// --- what did not work ----------------------------------------------------------

interface Failure {
  code: string;
  most?: number;
}

/** What to say of an edit that did not work; `null`: the error has a text of its own. */
export function editError(e: Failure, edit: BookEdit): string | null {
  switch (e.code) {
    case "book_no_other":
      return say("Layout" in edit ? "books.edit.error.no_layout" : "books.edit.error.no_swap");
    case "book_too_long":
      return e.most === undefined ? null : say("books.edit.error.too_long", { most: e.most });
    default:
      return null;
  }
}

/**
 * What to say of an edit that did not work, with what the user does not have
 * in sight. `there`: the pages of its book are, with the place `chosen`.
 */
export function failureLine(why: string, edit: BookEdit, book: OpenBook | undefined, there: boolean, chosen: string | null): string {
  if (book === undefined) return why;
  const which = textEdited(edit);
  const place = which && textPlace(which);
  const text =
    place === null || (there && place.key === chosen) ? why : say("books.edit.not_stored", { what: placeName(book, place), why });
  if (there) return text;
  return say("books.edit.elsewhere", { title: shown(book.title) || say("books.no_title"), text });
}

/** Why no text was written; `null`: the error has a text of its own. */
export function writeError(code: string): string | null {
  if (code === "book_not_here") return say("error.book_not_here");
  const fault = writeFault(code);
  return fault && say(`books.write.${fault}`, { most: WISH_CHARS });
}

/** Why no text was written, as the end of the key of its words; `null`: none of these. */
export function writeFault(code: string): WriteFault | null {
  switch (code) {
    case "book_busy":
      return "making";
    case "book_rewriting":
      return "other";
    case "wish_too_long":
      return "wish.long";
    case "no_model":
      return "no_model";
    case "ollama_silent":
    case "model_gone":
      return "silent";
    case "ollama_old":
      return "old";
    case "ollama_error":
      return "failed";
    case "not_here":
      return "not_here";
    default:
      return null;
  }
}
type WriteFault = "making" | "other" | "wish.long" | "no_model" | "silent" | "old" | "failed" | "not_here";

/** Why no text can be written now; empty if one can. `models` `null`: not known yet. */
export function writeLock(making: boolean, models: BookModels | null, elsewhere: boolean): string {
  const held = heldUp(making, models, elsewhere);
  return held === null ? "" : say(`books.write.${held}`);
}

/** The same as the end of a key; `null` if a text can be written. */
export function heldUp(making: boolean, models: BookModels | null, elsewhere: boolean): "making" | "other" | "no_model" | null {
  if (making) return "making";
  if (elsewhere) return "other";
  // If Ollama does not answer, it may by the next click: then the core says why.
  const missing = models !== null && models.used.writer === null && ["no_model", "model_missing", null].includes(models.problem);
  return missing ? "no_model" : null;
}
