// What the area "Kreativ" says and decides. Pure and without the DOM.

// No run-time imports, so `node --test` can load it. The page hands over its
// `t` once (`speakWith`), so the texts stay in `de.ts`.

import type { Bbox, BookCheck, BookEntry, BookModels, BookPart, Line, ReviewStage, RunningBook, RunningCalendar, RunningReview } from "./api";
import type { MessageKey } from "./i18n";

type Say = (key: MessageKey, values?: Record<string, string | number>) => string;
let say: Say = (key) => key;

export function speakWith(texts: Say): void {
  say = texts;
}

/** Where Ollama listens by itself (`DEFAULT_ADDRESS` in `ollama-model`). */
export const DEFAULT_ADDRESS = "http://127.0.0.1:11434";

/** Longer names are cut: with the ending they stay below the limit of every file system. */
const MAX_NAME = 80;

/** `total` is 0 while it is not known yet. */
export function progressText(stage: string, done: number, total: number): string {
  switch (stage) {
    case "speech":
      // A single note can take minutes: the one under way is named, not the ones done.
      return total === 1
        ? say("books.progress.speech.one")
        : say("books.progress.speech", { done: Math.min(done + 1, total), total });
    case "photos":
      return total === 0 ? say("books.progress.tours") : say("books.progress.photos", { done, total });
    case "judge":
    case "captions":
    case "texts":
    case "pages":
      return say(`books.progress.${stage}`);
    default:
      return say("books.progress.other");
  }
}

/** The file name offered for a PDF, without signs some file system refuses. */
export function defaultPath(title: string): string {
  const name = Array.from(title.replace(/[\p{C}/\\:*?"<>|]+/gu, " ").replace(/\s+/g, " "))
    .slice(0, MAX_NAME)
    .join("")
    // A dot in front hides a file, one at the end is lost on Windows.
    .replace(/^[\s.]+|[\s.]+$/g, "");
  return `${name || say("books.file")}.pdf`;
}

/** What a book of the ticked tours can be; `offerPlain`: no model can help. */
export function startState(check: BookCheck): { can: boolean; hints: string[]; offerPlain: boolean } {
  const { photos, notes, untranscribed, speech_ready, models } = check;
  const heard = speech_ready ? untranscribed : 0;
  const can = photos + notes + heard > 0;
  const offerPlain = models.used.judge === null && models.used.writer === null;
  const hints: string[] = [];
  if (!can) hints.push(say("books.new.nothing"));
  if (untranscribed > heard) {
    hints.push(untranscribed === 1 ? say("books.new.unheard.one") : say("books.new.unheard", { n: untranscribed }));
  }
  if (can && models.problem !== null) hints.push(problemText(models));
  return { can, hints, offerPlain };
}

/** What becomes of an empty title: the plain one in the field, unless a model writes one. */
export function titleHint(check: BookCheck, tours: string[]): string {
  // The name somebody gave the only tour is kept.
  const given = tours.length === 1 && tours[0]?.trim() === check.title;
  return say(given || check.models.used.writer === null ? "books.new.title.plain" : "books.new.title.written");
}

/** Why the models are not as they should be, and what that means. */
function problemText(models: BookModels): string {
  const { judge, writer } = models.used;
  switch (models.problem) {
    case "model_missing":
      return say("books.models.missing");
    case "no_model":
      if (judge !== null) return say("books.models.no_writer");
      return say(writer !== null ? "books.models.no_judge" : "books.models.none");
    case "ollama_silent":
    case "ollama_old":
    case "not_here":
      return say(`books.models.${models.problem}`);
    default:
      return say("books.models.ollama_error");
  }
}

/** The models in a line; `ok`: at least one can help. */
export function modelsLine(models: BookModels): { ok: boolean; text: string } {
  const { judge, writer } = models.used;
  const names = [
    judge === null ? null : say("books.models.judge", { name: judge }),
    writer === null ? null : say("books.models.writer", { name: writer }),
  ].filter((name) => name !== null);
  const used = names.length === 0 ? [] : [`${names.join(", ")}.`];
  const problem = models.problem === null ? [] : [problemText(models)];
  return { ok: names.length > 0, text: [...problem, ...used].join(" ") };
}

export type Role = "judge" | "writer";

/** The choice of a model for `role`; the value "" leaves it to Base. */
export function modelOptions(models: BookModels, role: Role): { value: string; label: string }[] {
  const suggested = models.suggested[role];
  const chosen = models.chosen[role];
  const names = models.choices[role].map((choice) => choice.name);
  return [
    { value: "", label: suggested === null ? say("books.models.auto") : say("books.models.auto_name", { name: suggested }) },
    ...names.map((name) => ({ value: name, label: name })),
    // Without its line the choice would look like another one.
    ...(chosen !== null && !names.includes(chosen) ? [{ value: chosen, label: say("books.models.gone", { name: chosen }) }] : []),
  ];
}

/** The typed address, or `null` for the usual one. */
export function addressToStore(typed: string): string | null {
  const address = typed.trim();
  return address.replace(/\/+$/, "") === DEFAULT_ADDRESS || address === "" ? null : address;
}

/** What the user changed on "Einstellungen → Kreativ"; a model "" leaves it to Base. */
export interface ModelsEdit {
  address?: string;
  judge?: string;
  writer?: string;
}

/** The values to store after `edit`: all three go together, so the others are those last read. */
export function modelsToStore(known: BookModels, edit: ModelsEdit): Record<"address" | Role, string | null> {
  const model = (role: Role) => {
    const chosen = edit[role];
    return chosen === undefined ? known.chosen[role] : chosen || null;
  };
  return { address: addressToStore(edit.address ?? known.address), judge: model("judge"), writer: model("writer") };
}

/** How far the one is that is being made. */
export type RunningWork = RunningBook | RunningCalendar | RunningReview;
/** Which one that is. */
export const workOf = (running: RunningWork): string =>
  "book" in running ? running.book : "calendar" in running ? running.calendar : running.review;

/** How far a book is: `seen` if it was told while `read` was still being read, and is of the same book. */
export function newerRunning<R extends RunningWork>(read: R | null, seen: R | null, toldSince: boolean): R | null {
  return toldSince && read !== null && seen !== null && workOf(read) === workOf(seen) ? seen : read;
}

/** `draft`: a review of which there is only the list. */
export type BookKind = "running" | "finished" | "draft" | "halted" | "newer" | "unreadable";

/** What can be done with a book, a calendar or a review; one that is `newer` or unreadable cannot be opened. */
export function kindOf(entry: Pick<BookEntry, "id" | "unread"> & { stage: ReviewStage }, running: RunningWork | null): BookKind {
  if (running !== null && workOf(running) === entry.id) return "running";
  if (entry.unread === "newer") return "newer";
  if (entry.stage === null || entry.unread !== null) return "unreadable";
  return entry.stage === "finished" || entry.stage === "draft" ? entry.stage : "halted";
}

/** The title of a book, or what stands for it. */
export const bookTitle = ({ title, stage }: Pick<BookEntry, "title" | "stage">): string =>
  title || say(stage === "finished" ? "books.no_title" : "books.untitled");

/** Why one waits; `remarks` are those of the core, the reason first. */
export function haltText(stage: ReviewStage, remarks: string[], works: "books" | "calendars" | "reviews" = "books"): string {
  if (stage === "stopped") return say("books.halted.stopped");
  return remarks[0] ?? say(stage === "model_gone" ? "books.halted.model_gone" : `${works}.halted.failed`);
}

// --- the pages ------------------------------------------------------------------

/** Width and height of a page in millimetres. */
export const PAGE = { width: 297, height: 210 };
/** How wide a picture of a part is at least, for its thin lines, and at most (`book_pages.rs`), and the steps between. */
const LEAST_PIXELS = 800;
const MOST_PIXELS = 3000;
const PIXEL_STEP = 400;

/** The part `step` parts further, also one left out; it stops at the ends. */
export function turned(parts: readonly unknown[], at: number, step: number): number {
  return Math.max(0, Math.min(at + step, parts.length - 1));
}

/** Whether the part is a single page: the front and the back. */
export const isCover = (parts: BookPart[], at: number): boolean => at === 0 || at === parts.length - 1;

/** The name of a part. The pages are counted as in the PDF, whose first is the front. */
export function partLabel(parts: BookPart[], at: number): string {
  if (at === 0) return say("books.page.front");
  if (at === parts.length - 1) return say("books.page.back");
  if (parts[at]?.left_out) return say("books.page.left_out");
  const spreads = (list: BookPart[]) => list.filter((part) => !part.left_out).length;
  const from = 2 * spreads(parts.slice(1, at)) + 2;
  return say("books.page.spread", { from, to: from + 1, of: 2 * spreads(parts.slice(1, -1)) + 2 });
}

/** The largest size of a part in a room. */
export function fitPart(single: boolean, width: number, height: number): { width: number; height: number } {
  const shape = (PAGE.width * (single ? 1 : 2)) / PAGE.height;
  const wide = Math.min(width, height * shape);
  return { width: wide, height: wide / shape };
}

/** How wide a picture to ask for, to be sharp at `width` pixels of the page. */
export function pixelsWide(width: number, density: number): number {
  const steps = Math.ceil((width * density) / PIXEL_STEP);
  return Math.max(LEAST_PIXELS, Math.min(steps * PIXEL_STEP, MOST_PIXELS));
}

/** Whether one of the regions holds all of the way. */
export function holds(regions: Bbox[], line: Line): boolean {
  const points = line.flat();
  return (
    points.length > 0 &&
    regions.some(([west, south, east, north]) =>
      points.every(([lon, lat]) => lon >= west && lon <= east && lat >= south && lat <= north),
    )
  );
}

/** Of the regions that hold all of the way, the one that fills most of the frame of its map; `null` if none does. */
export function bestRegion(regions: Bbox[], line: Line, frame: Bbox): Bbox | null {
  const filled = ([west, south, east, north]: Bbox) =>
    Math.max(0, Math.min(east, frame[2]) - Math.max(west, frame[0])) *
    Math.max(0, Math.min(north, frame[3]) - Math.max(south, frame[1]));
  return regions
    .filter((region) => holds([region], line))
    .reduce<Bbox | null>((best, region) => (best === null || filled(region) > filled(best) ? region : best), null);
}

/** The layers of a style with `added` above all but its names and signs. */
export function belowNames<L extends { type: string }>(layers: L[], added: L[]): L[] {
  const first = layers.findIndex(({ type }) => type === "symbol");
  const at = first < 0 ? layers.length : first;
  return [...layers.slice(0, at), ...added, ...layers.slice(at)];
}

/**
 * How far the frame of a map moves, along one axis, to show as little as it can of what lies outside
 * the region: there the map is empty. The way keeps a `margin`, a part of the length of the frame.
 */
export function shiftInto(way: [number, number], frame: [number, number], region: [number, number], margin: number): number {
  const free = margin * (frame[1] - frame[0]);
  const wanted = Math.max(0, region[0] - frame[0]) - Math.max(0, frame[1] - region[1]);
  const least = Math.min(0, way[1] + free - frame[1]);
  const most = Math.max(0, way[0] - free - frame[0]);
  return Math.max(least, Math.min(wanted, most));
}

/** The photos too coarse for a good print, a line for each day. */
export function coarseLines(coarse: [string, number][]): string[] {
  return [...new Set(coarse.map(([day]) => day))].map((day) => {
    const of = coarse.filter((photo) => photo[0] === day).map(([, dpi]) => dpi);
    const dpi = Math.min(...of);
    return of.length === 1 ? say("books.pdf.coarse.one", { day, dpi }) : say("books.pdf.coarse.many", { day, n: of.length, dpi });
  });
}

/** The error says that the book, the calendar or the review is deleted, or its account closed. */
export function isGone(e: unknown): boolean {
  const { code } = codeOf(e);
  return code === "not_found" || code === "not_signed_in";
}

/** What went wrong with a PDF whose own text says enough. */
const PDF_ERRORS = ["exists", "in_data_folder", ...["book", "calendar", "review"].flatMap((one) => [`${one}_pages`, `${one}_damaged`, `${one}_newer`])];

/**
 * What to tell of an error while a PDF is saved; `null`: nothing. All codes it
 * gives have a text of their own, the message is for the log and names no folder.
 */
export function pdfError(e: unknown): { code: string; message: string } | null {
  if (isGone(e)) return null;
  const { code, message } = codeOf(e);
  if (code !== null && PDF_ERRORS.includes(code)) return { code, message };
  const reason = code === null ? String(e) : `${code}: ${message}`;
  return { code: "book_pdf", message: reason.replace(/ at path .*/s, "") };
}

function codeOf(e: unknown): { code: string | null; message: string } {
  const { code, message } = (typeof e === "object" && e !== null ? e : {}) as { code?: unknown; message?: unknown };
  return { code: typeof code === "string" ? code : null, message: String(message ?? "") };
}
