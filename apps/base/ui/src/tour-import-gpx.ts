// An import of several hundred files: one after the other for as long as its
// account is open, the progress, and what came of the GPX files with the
// question about deleted tours and the words of the last line. Without the DOM.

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

/** The code of an error of a command; anything else has none. */
const codeOf = (e: unknown) => (e as { code?: unknown } | null)?.code;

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

  /**
   * "Importiert 120 von 429 …"; `null` below 10 files or if the last one was
   * told less than 250 ms ago. The end is always told, as it may stand there
   * while the user is asked something.
   */
  step(done: number): string | null {
    const now = this.now();
    if (this.all < MANY_FILES || (done < this.all && now - this.told < PROGRESS_MS)) return null;
    this.told = now;
    return say("tracks.importing", { n: done, all: this.all });
  }
}

/** The message line as an import uses it. */
export class ProgressLine {
  /** What the imports wrote there last. */
  private last = "";
  private readonly line: { text(): string; show(text: string): void };

  constructor(line: { text(): string; show(text: string): void }) {
    this.line = line;
  }

  /** Progress: only where nothing stands, or what an import wrote. A message from elsewhere stays. */
  tell(text: string): void {
    const now = this.line.text();
    if (now === "" || now === this.last) this.show(text);
  }

  /** A summary: whatever stands there. */
  show(text: string): void {
    this.last = text;
    this.line.show(text);
  }
}

/** What `ImportRun` needs from the page. */
export interface RunHost {
  /** Whether the page knows of another account than the one the import began in. */
  moved(): boolean;
  failed(path: string, e: unknown): void;
  tell(progress: string): void;
}

/**
 * The files of one import, which belongs to the account it began in. Once that
 * is no longer open it stops for good. The commands refuse then
 * (`account_changed`), as the page hears of the change later.
 */
export class ImportRun {
  stopped = false;
  /** How many files were left out because of that. */
  left = 0;
  private readonly host: RunHost;

  constructor(host: RunHost) {
    this.host = host;
  }

  /** Whether to go on with these many files; else they are left out. */
  goesOn(files: number): boolean {
    if (!this.stopped && this.host.moved()) this.stopped = true;
    if (this.stopped) this.left += files;
    return !this.stopped;
  }

  /** Does `work` for each file and tells the progress. A file that fails does not stop the others. */
  async each(paths: string[], work: (path: string) => Promise<void>): Promise<void> {
    const progress = new ImportProgress(paths.length);
    for (const [index, path] of paths.entries()) {
      if (!this.goesOn(paths.length - index)) return;
      try {
        await work(path);
      } catch (e) {
        if (!this.refused(e, paths.length - index)) this.host.failed(path, e);
      }
      if (this.stopped) return;
      const told = progress.step(index + 1);
      if (told) this.host.tell(told);
    }
  }

  /** Whether a command refused as another account is open: these many files are left out then. */
  refused(e: unknown, files: number): boolean {
    if (codeOf(e) !== "account_changed") return false;
    this.stopped = true;
    this.left += files;
    return true;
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

/**
 * What an import stopped by a change of account says about the files it did not
 * take: how many had failed or were not added before, and how many were left.
 */
export function stoppedLines({ left, failed, skipped }: { left: number; failed: number; skipped: number }): string[] {
  const files = (count: number) => say(`count.files.${count === 1 ? "one" : "many"}`, { count });
  const lines: string[] = [];
  if (failed > 0) lines.push(say("tours.import.stopped_failed", { files: files(failed) }));
  if (skipped > 0) lines.push(say("tours.import.stopped_skipped", { files: files(skipped) }));
  if (left > 0) lines.push(say("tours.import.stopped", { files: files(left) }));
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
  /** Not the number of files: a recording can be in several. */
  private readonly deletedTours = new Set<string>();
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
      if (codeOf(e) !== "activity_required") throw e;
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
    if (done.deleted.length > 0) this.counts.deleted.push(path);
    for (const id of done.deleted) this.deletedTours.add(id);
    return done.imported;
  }

  /** Whether to make the deleted tours again; `null` if there are none. */
  question(): string | null {
    const count = this.deletedTours.size;
    return count === 0 ? null : say(`tracks.deleted.confirm.${count === 1 ? "one" : "many"}`, { count });
  }

  /** For the summary of the import. */
  lines(): string[] {
    const lines = gpxLines(this.counts, this.restored);
    if (this.importedAs) lines.push(say("tracks.imported_as", { activity: say(`activity.${this.importedAs}`) }));
    return lines;
  }
}
