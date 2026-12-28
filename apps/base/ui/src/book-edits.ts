// The changes of finished books on their way to the core, and the texts the
// model writes anew. Without the DOM and without run-time imports, so
// `node --test` can load it.

import type { BookEdit, BookText, OpenBook } from "./api";
import type { FlushResult } from "./notes";

export interface BookEditsHost {
  edit(book: string, edit: BookEdit): Promise<OpenBook>;
  open(book: string): Promise<OpenBook>;
  /** The book as it is after an edit. */
  changed(book: OpenBook): void;
  failed(e: unknown, edit: BookEdit): void;
  /** The error says that the book is deleted, or its account closed. */
  gone(e: unknown): boolean;
}

/** After these the page may show something else than the book: `io` can come after it was stored. */
const UNSURE: unknown[] = ["io", "book_not_here"];

/** A typed text that is not stored; it stays, marked as failed, if it could not be. */
interface Draft {
  book: string;
  text: string;
  edit: BookEdit;
  failed: boolean;
}

/**
 * Per book one edit goes after the other, and reading the book waits for them:
 * so every answer is newer than the one before.
 */
export class BookEdits {
  private tails = new Map<string, Promise<unknown>>();
  private drafts = new Map<string, Draft>();
  /** Another object for each account: a job of the last one finds that it is not this any more. */
  private account = {};
  private edited = 0;
  private readonly host: BookEditsHost;

  // Spelled out: `node --test` knows no parameter properties.
  constructor(host: BookEditsHost) {
    this.host = host;
  }

  /** The book after the edits asked for so far. */
  read(book: string): Promise<OpenBook> {
    return this.after(book, () => this.host.open(book));
  }

  /** Resolves to whether it was stored. */
  send(book: string, edit: BookEdit): Promise<boolean> {
    const { account } = this;
    return this.after(book, () => this.store(book, edit, account));
  }

  /** Stores a typed text; `place` names where it stands. A newer one replaces one that still waits. */
  write(book: string, place: string, text: string, edit: BookEdit): void {
    const key = draftKey(book, place);
    if (this.drafts.get(key)?.text !== text) this.edited += 1;
    const draft: Draft = { book, text, edit, failed: false };
    this.drafts.set(key, draft);
    this.storeDraft(key, draft);
  }

  /** The text typed for a place, as long as it is not stored. */
  draft(book: string, place: string): string | undefined {
    return this.drafts.get(draftKey(book, place))?.text;
  }

  /** Something else takes the place of the text. */
  dropDraft(book: string, place: string): void {
    this.drafts.delete(draftKey(book, place));
  }

  /** Resolves when the edits of the book are done: to whether every typed text is stored. */
  async settled(book: string): Promise<boolean> {
    for (let tail = this.tails.get(book); tail !== undefined; tail = this.tails.get(book)) await tail;
    return ![...this.drafts.values()].some((draft) => draft.book === book);
  }

  /** Stores everything, also what failed before. Waits at most `timeoutMs`, as an answer may never come. */
  async flush(timeoutMs: number): Promise<FlushResult> {
    for (const [key, draft] of [...this.drafts]) {
      if (!draft.failed) continue;
      draft.failed = false;
      this.storeDraft(key, draft);
    }
    let timer: ReturnType<typeof setTimeout> | undefined;
    const timeout = new Promise<FlushResult>((resolve) => (timer = setTimeout(() => resolve("timeout"), timeoutMs)));
    const done = Promise.all([...this.tails.keys()].map((book) => this.settled(book))).then(
      (): FlushResult => (this.drafts.size === 0 ? "saved" : "failed"),
    );
    return Promise.race([done, timeout]).finally(() => clearTimeout(timer));
  }

  /** Counts the texts typed, but not further tries to store one. */
  newEdits(): number {
    return this.edited;
  }

  /** `book` is deleted; without one, the account changes. */
  forget(book?: string): void {
    if (book === undefined) {
      this.account = {};
      this.tails.clear();
      this.drafts.clear();
      return;
    }
    for (const [key, draft] of this.drafts) if (draft.book === book) this.drafts.delete(key);
  }

  private storeDraft(key: string, draft: Draft): void {
    const { account } = this;
    // Replaced by a newer text, or not wanted any more.
    const wanted = () => this.drafts.get(key) === draft;
    void this.after(draft.book, async () => {
      if (!wanted()) return;
      const stored = await this.store(draft.book, draft.edit, account, () => wanted() && this.drafts.delete(key));
      if (!stored && wanted()) draft.failed = true;
    });
  }

  /** `done` runs before the page is told, so that it finds the text stored. */
  private async store(book: string, edit: BookEdit, account: object, done?: () => void): Promise<boolean> {
    if (account !== this.account) return false;
    try {
      const changed = await this.host.edit(book, edit);
      done?.();
      if (account === this.account) this.host.changed(changed);
      return true;
    } catch (e) {
      if (account !== this.account) return false;
      if (this.host.gone(e)) {
        this.forget(book);
        return false;
      }
      this.host.failed(e, edit);
      if (!UNSURE.includes((e as { code?: unknown } | null)?.code)) return false;
      const now = await this.host.open(book).catch(() => null);
      if (now !== null && account === this.account) this.host.changed(now);
      return false;
    }
  }

  private after<T>(book: string, job: () => Promise<T>): Promise<T> {
    const run = (this.tails.get(book) ?? Promise.resolve()).then(job);
    const tail = run.catch(() => undefined).then(() => {
      if (this.tails.get(book) === tail) this.tails.delete(book);
    });
    this.tails.set(book, tail);
    return run;
  }
}

const draftKey = (book: string, place: string) => `${book} ${place}`;

/** What became of a text to be written anew. */
export type Rewrite =
  | { state: "writes" }
  | { state: "proposal"; text: string }
  /** The model had nothing good enough. */
  | { state: "nothing" }
  | { state: "failed"; error: unknown };

/** The texts the model writes anew, one at a time. Each waits at its place until its book is left. */
export class Rewrites {
  private book: string | null = null;
  private places = new Map<string, { which: BookText; rewrite: Rewrite }>();
  /** The model writes, maybe for a book that was left: it cannot be stopped. */
  private writing = false;
  private readonly write: (book: string, which: BookText) => Promise<string | null>;
  private readonly changed: () => void;

  constructor(write: (book: string, which: BookText) => Promise<string | null>, changed: () => void) {
    this.write = write;
    this.changed = changed;
  }

  /** `book` is open; what waits for another one is dropped. */
  open(book: string | null): void {
    if (book === this.book) return;
    this.book = book;
    this.places = new Map();
  }

  ask(place: string, which: BookText): void {
    const { book, places } = this;
    if (book === null || this.writing) return;
    this.writing = true;
    places.set(place, { which, rewrite: { state: "writes" } });
    this.write(book, which)
      .then(
        (text): Rewrite => (text === null ? { state: "nothing" } : { state: "proposal", text }),
        (error: unknown): Rewrite => ({ state: "failed", error }),
      )
      .then((rewrite) => {
        this.writing = false;
        places.set(place, { which, rewrite });
        this.changed();
      });
    this.changed();
  }

  at(place: string): Rewrite | undefined {
    return this.places.get(place)?.rewrite;
  }

  busy(): boolean {
    return this.writing;
  }

  /** The texts a proposal waits for, but for that at the place `chosen`. */
  waiting(chosen: string | null): BookText[] {
    const others = [...this.places].filter(([place, { rewrite }]) => rewrite.state === "proposal" && place !== chosen);
    return others.map(([, { which }]) => which);
  }

  drop(place: string): void {
    this.places.delete(place);
  }
}
