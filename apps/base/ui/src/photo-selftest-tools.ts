/** What both parts of the photos self-test use, see `photo-selftest.ts`. */
import { invoke } from "@tauri-apps/api/core";
import { photoSearch, type LabelState, type PhotoLabel } from "./api";
import { click, seen } from "./books-selftest";
import { openTour, until } from "./diagnostics";
import { t } from "./i18n";
import { $, all, typeInto } from "./messages-selftest-tools";

interface MadeTour {
  id: string;
  name: string;
  /** The photos with their numbers, in order. */
  photos: [number, string][];
}

export interface PhotosSelftestSetup {
  tours: MadeTour[];
  /** The file of a photo in no tour yet. */
  extra: string;
  /** The address of the played Ollama. */
  ollama: string;
  /** What the first part left; `null` in that one. */
  kept: Kept | null;
}

/** What has to be there after a restart. */
export interface Kept {
  tours: MadeTour[];
  labels: Record<string, PhotoLabel | null>;
}

/** What the played Ollama was asked. */
interface Told {
  asked: number;
  answered: number;
  book_waits: boolean;
}

type Request =
  | { op: "labels"; left: number | null; pace_ms: number }
  | { op: "hold_books"; on: boolean }
  | { op: "told" }
  | { op: "stop" }
  | { op: "keep"; what: Kept };

export type Run = (name: string, check: () => Promise<unknown>) => Promise<void>;

export const act = <T = null>(request: Request) => invoke<T>("selftest_photos_do", { request });
export const told = () => act<Told>({ op: "told" });

/** Where a line about labels stands. */
export const TOUR = "#photo-finder";
export const SETTINGS = "#photo-labels-all";

export const field = () => document.querySelector<HTMLInputElement>('#photo-finder .photo-search input[type="text"]')!;
export const kind = (shows: string | null) =>
  document.querySelector<HTMLElement>(`#photo-finder .photo-kinds button${shows === null ? ":not([data-shows])" : `[data-shows="${shows}"]`}`)!;
export const everywhere = () => $<HTMLInputElement>("photo-search-all");
export const isSeen = (selector: string) => (document.querySelector(selector)?.getClientRects().length ?? 0) > 0;
const wordsOf = (selector: string) => (isSeen(selector) ? document.querySelector(selector)!.textContent! : "");
/** The words beside the button, how far the run is, and why it ended; empty if they are not seen. */
export const lineIn = (at: string) => wordsOf(`${at} .photo-labels-said > p:first-child`);
export const farIn = (at: string) => wordsOf(`${at} .book-progress span`);
export const problemIn = (at: string) => wordsOf(`${at} .photo-labels-said > p:last-child > span`);
/** What a screen reader was told last in the tour. */
export const live = () => document.querySelector("#photo-finder [role=status]")!.textContent!.trim();
const visible = (selector: string) => all(selector).filter((tile) => tile.getClientRects().length > 0);
export const tiles = () => visible("#tab-photos button[data-id]");
export const hits = () => visible("#photo-hits .photo-hit");
/** Whether this photo is shown large. */
export const large = (id: string) => seen("photo-viewer") && ($("photo-image").getAttribute("src") ?? "").includes(id);
export const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
/** True, or what was found. */
export const allTrue = (found: Record<string, boolean>, more: object = {}) =>
  Object.values(found).every(Boolean) || { ...found, ...more };

export function toolsFor(tours: MadeTour[]) {
  const [sea, hut, wood] = tours as [MadeTour, MadeTour, MadeTour];
  const photos = tours.flatMap((tour) => tour.photos);
  const numbers = new Map(photos.map(([number, id]) => [id, number]));
  const numberOf = (id: string | undefined) => numbers.get(id ?? "") ?? -1;
  const idOf = (number: number) => photos.find(([one]) => one === number)![1];
  const state = (tour: MadeTour | null): Promise<LabelState> => photoSearch.state(tour && [tour.id]);
  const isOver = async () => (await state(null)).running === null;
  const shownNow = () => tiles().map((tile) => numberOf(tile.dataset.id));
  const opened = async (tour: MadeTour) => {
    await openTour(tour.id);
    await until("the photos of the tour", () => $<HTMLInputElement>("track-name").value === tour.name && seen("tab-photos"));
  };
  /** Looks for photos of `sea` and waits until those `wanted` are seen, and their number; whether the core says the same. */
  const look = async (words: string, shows: string | null, wanted: number[]): Promise<boolean> => {
    if (field().value !== words) typeInto(field(), words);
    if (kind(shows).getAttribute("aria-pressed") !== "true") click(kind(shows));
    const count = wanted.length === 0 ? t("labels.found.none") : t("labels.found", { found: wanted.length, all: sea.photos.length });
    await until(`photos ${wanted.join()} to be found`, () => same(shownNow(), wanted) && lineIn(TOUR).startsWith(count));
    const { found } = await photoSearch.find({ text: words, shows }, { tours: [sea.id] });
    return same(found.map(({ media }) => numberOf(media)), wanted);
  };
  return { sea, hut, wood, every: photos.length, numberOf, idOf, state, isOver, shownNow, opened, look };
}
