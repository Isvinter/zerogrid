// GPX files in an import, several hundred at once: what came of them, the
// question about deleted tours, the progress and the words of the last line.
// Without the DOM.

// No run-time imports, so `node --test` can load it. The page hands over its
// `t` once (`speakWith`), so the texts stay in `de.ts`.

import type { Activity, GpxImport, ImportMode, TrackRecord } from "./api";
import type { MessageKey } from "./i18n";

type Say = (key: MessageKey, values?: Record<string, string | number>) => string;
let say: Say = (key) => key;

export function speakWith(texts: Say): void {
  say = texts;
}

/** From how many files on the progress is told. */
const MANY_FILES = 10;
/** The least time between two lines of progress. */
const PROGRESS_MS = 250;

/** What came of the GPX files. */
export interface GpxCounts {
  /** Tours, not files. The same goes for `known`. */
  imported: number;
  /** Tours that were there already. */
  known: number;
  /** The files with tours that were deleted in Base. */
  deleted: string[];
}

/** Tells now and then how far an import is, if it has many files. */
export class ImportProgress {
  private told = -Infinity;
  private readonly all: number;
  private readonly now: () => number;

  constructor(all: number, now: () => number = () => performance.now()) {
    this.all = all;
    this.now = now;
  }

  /** "Importiert 120 von 429 …"; `null` below 10 files or if the last one was told less than 250 ms ago. */
  step(done: number): string | null {
    const now = this.now();
    if (this.all < MANY_FILES || now - this.told < PROGRESS_MS) return null;
    this.told = now;
    return say("tracks.importing", { n: done, all: this.all });
  }
}

/** How many tours came and how many were known; `restored` are those made again after the question. */
export function gpxLines(counts: GpxCounts, restored: number): string[] {
  const lines: string[] = [];
  const imported = counts.imported + restored;
  if (imported > 0) lines.push(say(`tracks.imported.${imported === 1 ? "one" : "many"}`, { count: imported }));
  if (counts.known > 0) lines.push(say(`tracks.known.${counts.known === 1 ? "one" : "many"}`, { count: counts.known }));
  return lines;
}

/** What `GpxFiles` needs from the page. */
export interface GpxHost {
  take(path: string, activity: Activity | null, mode: ImportMode): Promise<GpxImport>;
  /** The sport for files that name none. */
  activity(): Activity;
}

/** The GPX files of one import. */
export class GpxFiles {
  readonly counts: GpxCounts = { imported: 0, known: 0, deleted: [] };
  /** The tour that was there already, the last one if there were several. */
  lastKnown: string | null = null;
  /** The sport of tours whose file names none; `null` if there were none. */
  importedAs: Activity | null = null;
  private restored = 0;
  private deletedTours = 0;
  /** Asked for once: the user can change the choice while the import runs. */
  private chosen: Activity | null = null;
  private readonly host: GpxHost;

  constructor(host: GpxHost) {
    this.host = host;
  }

  /** Imports a file, with `recreate` its deleted tours, after the question; returns the new tours. */
  async take(path: string, mode: "default" | "recreate"): Promise<TrackRecord[]> {
    let done: GpxImport;
    try {
      done = await this.host.take(path, null, mode);
    } catch (e) {
      if ((e as { code?: unknown } | null)?.code !== "activity_required") throw e;
      this.chosen ??= this.host.activity();
      done = await this.host.take(path, this.chosen, mode);
      if (done.imported.length > 0) this.importedAs = this.chosen;
    }
    if (mode === "recreate") {
      // Its other tours were counted the first time.
      this.restored += done.imported.length;
      return done.imported;
    }
    this.counts.imported += done.imported.length;
    this.counts.known += done.known.length;
    this.lastKnown = done.known.at(-1) ?? this.lastKnown;
    if (done.deleted > 0) this.counts.deleted.push(path);
    this.deletedTours += done.deleted;
    return done.imported;
  }

  /** Whether to make the deleted tours again; `null` if there are none. */
  question(): string | null {
    const count = this.deletedTours;
    return count === 0 ? null : say(`tracks.deleted.confirm.${count === 1 ? "one" : "many"}`, { count });
  }

  /** For the summary of the import. */
  lines(): string[] {
    const lines = gpxLines(this.counts, this.restored);
    if (this.importedAs) lines.push(say("tracks.imported_as", { activity: say(`activity.${this.importedAs}`) }));
    return lines;
  }
}
