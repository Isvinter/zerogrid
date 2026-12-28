// What goes on with a book beside the page: the queue of its maps and the saving
// of its PDF. Without the DOM and without run-time imports, so `node --test` can load it.

import type { Line, OpenBook, SavedPdf } from "./api";

export interface BookMap {
  jpeg: Uint8Array;
  /** Whose data the map shows. */
  credit: string;
}

export interface BookMapsHost {
  open(book: string): Promise<Pick<OpenBook, "maps" | "map_place">>;
  /** `null`: no map can be drawn for this way. */
  draw(line: Line, place: OpenBook["map_place"], signal: AbortSignal): Promise<BookMap | null>;
  store(book: string, route: number, map: BookMap | null): Promise<void>;
  /** A page of the book shows a map now. */
  drawn(book: string): void;
  /** The error says that the book is deleted, or its account closed. */
  gone(e: unknown): boolean;
  failed(e: unknown): void;
}

/** Draws the maps books still lack, one after the other. */
export class BookMaps {
  private readonly jobs = new Map<string, Promise<void>>();
  private last: Promise<void> = Promise.resolve();
  private stopper = new AbortController();
  private readonly host: BookMapsHost;

  // Spelled out: `node --test` knows no parameter properties.
  constructor(host: BookMapsHost) {
    this.host = host;
  }

  /** One that fails keeps its line and is tried again the next time. */
  draw(book: string): void {
    if (this.jobs.has(book)) return;
    const { signal } = this.stopper;
    const job = this.last
      .then(() => this.drawAll(book, signal))
      // It cannot be read, or not any more.
      .catch(() => undefined)
      .finally(() => {
        if (this.jobs.get(book) === job) this.jobs.delete(book);
      });
    this.jobs.set(book, job);
    this.last = job;
  }

  /** Maps of the book are being drawn, or wait for others. */
  busy(book: string): boolean {
    return this.jobs.has(book);
  }

  /** Resolves when no map of the book is being drawn, or after `limitMs`. */
  async ready(book: string, limitMs: number): Promise<void> {
    const job = this.jobs.get(book);
    if (job === undefined) return;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const limit = new Promise<void>((resolve) => (timer = setTimeout(resolve, limitMs)));
    await Promise.race([job, limit]);
    clearTimeout(timer);
  }

  /** The account changes: nothing more is drawn for the last one. */
  stop(): void {
    this.stopper.abort();
    this.stopper = new AbortController();
    this.jobs.clear();
  }

  private async drawAll(book: string, signal: AbortSignal): Promise<void> {
    if (signal.aborted) return;
    const { maps, map_place } = await this.host.open(book);
    for (const { route, line } of maps) {
      if (signal.aborted) return;
      try {
        const map = await this.host.draw(line, map_place, signal);
        if (signal.aborted) return;
        await this.host.store(book, route, map);
        if (map !== null && !signal.aborted) this.host.drawn(book);
      } catch (e) {
        if (signal.aborted || this.host.gone(e)) return;
        this.host.failed(e);
      }
    }
  }
}

/** The file is being chosen, maps are still being drawn, the PDF is being written; `null`: nothing. */
export type PdfState = "asks" | "draws" | "writes" | null;

export interface PdfBook {
  id: string;
  title: string;
}

export interface PdfSavingHost {
  /** Where to save it; `null`: nowhere. */
  ask(book: PdfBook): Promise<string | null>;
  drawing(book: PdfBook): boolean;
  /** Resolves when its maps are drawn, or took too long. */
  ready(book: PdfBook): Promise<void>;
  /** `null`: it was not written, and why was told already. */
  write(book: PdfBook, print: boolean, path: string): Promise<SavedPdf | null>;
  changed(state: PdfState): void;
  saved(book: PdfBook, saved: SavedPdf, print: boolean): void;
  failed(e: unknown): void;
}

/** Saves one PDF at a time. */
export class PdfSaving {
  /** Another object for each saving: one that was stopped finds that it is not this any more. */
  private run: { book: string } | null = null;
  private readonly host: PdfSavingHost;

  constructor(host: PdfSavingHost) {
    this.host = host;
  }

  async save(book: PdfBook, print: boolean): Promise<void> {
    if (this.run !== null) return;
    const run = { book: book.id };
    this.run = run;
    this.host.changed("asks");
    try {
      const path = await this.host.ask(book);
      if (this.run !== run || !path) return;
      if (this.host.drawing(book)) {
        // Else it would have the plain lines the maps are about to replace.
        this.host.changed("draws");
        await this.host.ready(book);
        if (this.run !== run) return;
      }
      this.host.changed("writes");
      const saved = await this.host.write(book, print, path);
      if (this.run === run && saved !== null) this.host.saved(book, saved, print);
    } catch (e) {
      if (this.run === run) this.host.failed(e);
    } finally {
      if (this.run === run) this.end();
    }
  }

  /** `book` is deleted; without one, the account changes. A saving under way ends without a word. */
  stop(book?: string): void {
    if (this.run !== null && (book === undefined || this.run.book === book)) this.end();
  }

  private end(): void {
    this.run = null;
    this.host.changed(null);
  }
}
