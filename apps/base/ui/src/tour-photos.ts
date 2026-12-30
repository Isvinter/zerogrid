// The photos a tour shows: its own, and those of the photo folders that were
// taken on it. Pure and without the DOM.

// No run-time imports, so `node --test` can load it. The page hands over its
// `t` and how it writes a time once (`speakWith`), so the texts stay in `de.ts`.

import type { FileState, FolderPhoto, LibraryFound, LibraryQuery, TrackDetail } from "./api";
import type { MessageKey } from "./i18n";
import type { PhotoPin } from "./map";
import type { Query } from "./photo-search-logic";

type Say = (key: MessageKey, values?: Record<string, string | number>) => string;
let say: Say = (key) => key;
let clock: (ms: number) => string = String;

export function speakWith(texts: Say, time: (ms: number) => string): void {
  say = texts;
  clock = time;
}

/** A photo as a tour shows it: its own, or one of a photo folder taken on it. */
export interface TourPhoto {
  /** Of the photo of the tour, or with `folder` of the photo library: never of use to the other. */
  id: string;
  /** Somebody's original: it is only shown. */
  folder: boolean;
  time_ms: number | null;
  lat: number | null;
  lon: number | null;
  /** Index of its section. */
  section: number | null;
  /** `here` for one of a folder: that its file is gone shows only when it is loaded. */
  file_state: FileState;
  /** What its file was called, if that is known. */
  name: string | null;
}

/** By time; of one moment its own ones first. Those without a time come last, in the order they were added. */
export function tourPhotos(detail: TrackDetail, folder: readonly FolderPhoto[]): TourPhoto[] {
  const own = detail.media
    .filter(({ record }) => record.kind === "photo")
    .map(({ record, section, file_state }): TourPhoto => {
      const { id, time_ms, lat, lon, original_name } = record;
      return { id, folder: false, time_ms, lat, lon, section, file_state, name: original_name };
    });
  const found = folder.map(({ id, time_ms, lat, lon, section }): TourPhoto => {
    return { id, folder: true, time_ms, lat, lon, section, file_state: "here", name: null };
  });
  // Sorting keeps the order of those that are equal.
  return [...own, ...found].sort((a, b) => {
    if (a.time_ms === null || b.time_ms === null) return Number(a.time_ms === null) - Number(b.time_ms === null);
    return a.time_ms - b.time_ms;
  });
}

/** "Foto N · HH:MM" for each of these photos of a tour, N counting them all. */
export function labelsOf(photos: readonly TourPhoto[]): Map<string, string> {
  return new Map(
    photos.map(({ id, time_ms }, i) => {
      const n = i + 1;
      return [id, time_ms === null ? say("photos.label_untimed", { n }) : say("photos.label", { n, time: clock(time_ms) })];
    }),
  );
}

/**
 * The pins of these photos of a tour: the photos of a rest share one pin in the
 * middle of the rest's points, every other photo with a place has a pin of its
 * own. A photo without a place has no pin.
 */
export function pinsOf(detail: TrackDetail, photos: readonly TourPhoto[]): PhotoPin[] {
  const pins: PhotoPin[] = [];
  const rests = new Map<number, PhotoPin>();
  for (const { id, lat, lon, section: index } of photos) {
    if (lat === null || lon === null) continue;
    const section = detail.sections.find((s) => s.index === index);
    const points = section ? (detail.line[section.index] ?? []) : [];
    if (section?.reason !== "rest" || points.length === 0) {
      pins.push({ ids: [id], lat, lon });
      continue;
    }
    const rest = rests.get(section.index);
    if (rest) {
      rest.ids.push(id);
      continue;
    }
    const pin: PhotoPin = {
      ids: [id],
      lon: points.reduce((sum, [x]) => sum + x, 0) / points.length,
      lat: points.reduce((sum, [, y]) => sum + y, 0) / points.length,
    };
    rests.set(section.index, pin);
    pins.push(pin);
  }
  return pins;
}

/** Looks for `query` among all photos of the years these were taken in. */
export function folderQuery(query: Query, photos: readonly FolderPhoto[]): LibraryQuery {
  const years = photos.map(({ time_ms }) => new Date(time_ms).getFullYear());
  return { ...query, source: "all", years: [Math.min(...years), Math.max(...years)], month: null, person: null };
}

/** Which of these photos of folders were found. */
export function folderHits({ months }: Pick<LibraryFound, "months">, photos: readonly FolderPhoto[]): string[] {
  const ours = new Set(photos.map(({ id }) => id));
  return months.flatMap(({ photos: hits }) => hits.filter(({ id, tour }) => !tour && ours.has(id)).map(({ id }) => id));
}

/** The photos of folders that were taken on the open tour. They come after the tour, and a fault shows nothing. */
export class FolderPhotos {
  private track: string | null = null;
  private shown: readonly FolderPhoto[] = [];
  /** Counts the questions: only the answer to the last one counts. */
  private asked = 0;
  private readonly ask: (track: string) => Promise<FolderPhoto[]>;
  private readonly changed: () => void;
  private readonly log: (code: string) => void;

  // Spelled out: `node --test` knows no parameter properties.
  /**
   * `changed`: an answer brought others, or `reset` took them away. `log` gets
   * the code of a question that failed, never what it says.
   */
  constructor(ask: (track: string) => Promise<FolderPhoto[]>, changed: () => void, log: (code: string) => void) {
    this.ask = ask;
    this.changed = changed;
    this.log = log;
  }

  get now(): readonly FolderPhoto[] {
    return this.shown;
  }

  /** This tour is open now, or was read anew; `null`: none is. Those of another one are gone at once, without `changed`. */
  of(track: string | null): void {
    if (track !== this.track) this.shown = [];
    this.track = track;
    this.again();
  }

  /** There may be others by now; until the answer those shown stay. */
  again(): void {
    const asked = ++this.asked;
    if (this.track === null) return;
    const told = (photos: FolderPhoto[]) => {
      if (asked === this.asked) this.show(photos);
    };
    this.ask(this.track).then(told, (e) => {
      const code = (e as { code?: unknown } | null)?.code;
      // Nothing is wrong then: the library is at work, or the tour is gone.
      if (code !== "busy" && code !== "not_found") this.log(typeof code === "string" ? code : "failed");
      told([]);
    });
  }

  /** Another account is open, or none. */
  reset(): void {
    this.asked++;
    this.track = null;
    this.show([]);
  }

  private show(photos: readonly FolderPhoto[]): void {
    if (JSON.stringify(photos) === JSON.stringify(this.shown)) return;
    this.shown = photos;
    this.changed();
  }
}
