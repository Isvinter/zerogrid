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
  failed(e: unknown, edit: BookEdit, book: string): void;
  /** An edit is stored; told before `changed`. */
  done(edit: BookEdit, book: string): void;
  /** Whether the text of an edit has a place on a page that is printed. */
  printed(book: string, edit: BookEdit): boolean;
  /** Whether the book has the text of an edit. */
  has(book: OpenBook, edit: BookEdit): boolean;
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
  /** How many edits are on their way that would take its place: it waits for what becomes of them. */
  held: number;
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
    return this.after(book, async () => this.withoutStored(await this.host.open(book)));
  }

  /**
   * Resolves to whether it was stored. With `place` it takes the place of the
   * text typed there, which stays until then, and for good if it fails.
   */
  send(book: string, edit: BookEdit, place?: string): Promise<boolean> {
    const { account } = this;
    const key = place === undefined ? null : draftKey(book, place);
    const draft = key === null ? undefined : this.drafts.get(key);
    if (key === null || draft === undefined) return this.after(book, () => this.store(book, edit, account));
    const wanted = () => this.drafts.get(key) === draft;
    draft.held += 1;
    return this.after(book, async () => {
      const stored = await this.store(book, edit, account, () => wanted() && this.drafts.delete(key));
      draft.held -= 1;
      // Its own turn has passed meanwhile.
      if (!stored && wanted() && !draft.failed) this.storeDraft(key, draft);
      return stored;
    });
  }

  /** Stores a typed text; `place` names where it stands. A newer one replaces one that still waits. */
  write(book: string, place: string, text: string, edit: BookEdit): void {
    const key = draftKey(book, place);
    if (this.drafts.get(key)?.text !== text) this.edited += 1;
    const draft: Draft = { book, text, edit, failed: false, held: 0 };
    this.drafts.set(key, draft);
    this.storeDraft(key, draft);
  }

  /** The text typed for a place, as long as it is not stored. */
  draft(book: string, place: string): string | undefined {
    return this.drafts.get(draftKey(book, place))?.text;
  }

  /** Sends the text at a place once more if it failed before. */
  retry(book: string, place: string): void {
    this.retryAll((_, key) => key === draftKey(book, place));
  }

  /**
   * Stores what is typed in the book, also what failed before; resolves to
   * whether all of it is stored that is printed. Another text only waits until
   * its place is back.
   */
  async stored(book: string): Promise<boolean> {
    this.retryAll((draft) => draft.book === book && this.host.printed(book, draft.edit));
    await this.settled(book);
    return this.unstored(book).length === 0;
  }

  /** The edits of the texts of a book that are not stored but would be printed. */
  unstored(book: string): BookEdit[] {
    const edits = [...this.drafts.values()].filter((draft) => draft.book === book).map(({ edit }) => edit);
    return edits.filter((edit) => this.host.printed(book, edit));
  }

  /** Resolves when the edits of the book are done: to whether every typed text is stored. */
  async settled(book: string): Promise<boolean> {
    for (let tail = this.tails.get(book); tail !== undefined; tail = this.tails.get(book)) await tail;
    return ![...this.drafts.values()].some((draft) => draft.book === book);
  }

  /** Stores everything, also what failed before. Waits at most `timeoutMs`, as an answer may never come. */
  async flush(timeoutMs: number): Promise<FlushResult> {
    this.retryAll(() => true);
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

  private retryAll(wanted: (draft: Draft, key: string) => boolean): void {
    for (const [key, draft] of [...this.drafts]) {
      if (!draft.failed || draft.held > 0 || !wanted(draft, key)) continue;
      draft.failed = false;
      this.storeDraft(key, draft);
    }
  }

  private storeDraft(key: string, draft: Draft): void {
    const { account } = this;
    // Replaced by a newer text, or not wanted any more.
    const wanted = () => this.drafts.get(key) === draft;
    void this.after(draft.book, async () => {
      if (!wanted() || draft.held > 0) return;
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
      if (account !== this.account) return true;
      this.host.done(edit, book);
      this.host.changed(changed);
      return true;
    } catch (e) {
      if (account !== this.account) return false;
      if (this.host.gone(e)) {
        this.forget(book);
        return false;
      }
      const unsure = UNSURE.includes((e as { code?: unknown } | null)?.code);
      const now = unsure ? await this.host.open(book).catch(() => null) : null;
      if (account !== this.account) return false;
      const there = now !== null && this.host.has(now, edit);
      if (there) {
        done?.();
        this.host.done(edit, book);
      } else this.host.failed(e, edit, book);
      if (now !== null) this.host.changed(this.withoutStored(now));
      return there;
    }
  }

  /** Drops the texts that failed and are in the book all the same. */
  private withoutStored(book: OpenBook): OpenBook {
    for (const [key, draft] of [...this.drafts]) {
      if (!draft.failed || draft.book !== book.entry.id || !this.host.has(book, draft.edit)) continue;
      this.drafts.delete(key);
      this.host.done(draft.edit, draft.book);
    }
    return book;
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
  /** `stopping`: the model was told to stop, and is still at work. */
  | { state: "writes"; stopping?: true }
  | { state: "stopped" }
  | { state: "proposal"; text: string }
  /** The model had nothing good enough. */
  | { state: "nothing" }
  | { state: "failed"; error: unknown };

interface Written<W> {
  which: W;
  rewrite: Rewrite;
  /** The model is asked: only then it can be stopped. */
  asked?: boolean;
  /** That nothing came of it is known. */
  known?: boolean;
}

/** `null`: none was good enough. */
type Write<W> = (book: string, which: W, wish: string | null) => Promise<string | null>;

/**
 * The texts of a book or a review the model writes anew, one at a time. Each waits at its
 * place until its book is left. `W`: how the core names a text.
 */
export class Rewrites<W = BookText> {
  private book: string | null = null;
  private places = new Map<string, Written<W>>();
  /** The model writes, maybe for a book that was left. */
  private writing = false;
  private readonly write: Write<W>;
  private readonly changed: () => void;
  private readonly halt: (() => Promise<void>) | null;
  private readonly ready: ((book: string) => Promise<unknown>) | null;

  /**
   * `halt` tells the model to stop, where it can be: `write` ends then, but not at once.
   * `ready`: what has to be over before the model is asked. Who stops or leaves until then
   * asks nothing of it.
   */
  constructor(write: Write<W>, changed: () => void, halt: (() => Promise<void>) | null = null, ready: ((book: string) => Promise<unknown>) | null = null) {
    this.write = write;
    this.changed = changed;
    this.halt = halt;
    this.ready = ready;
  }

  /** `book` is open; what waits for another one is dropped. */
  open(book: string | null): void {
    if (book === this.book) return;
    const writes = [...this.places.values()].some(({ rewrite, asked }) => asked && rewrite.state === "writes" && !rewrite.stopping);
    this.book = book;
    this.places = new Map();
    // Nobody waits for it any more. If it writes on all the same, it ends by itself.
    if (writes) this.halt?.().catch(() => undefined);
  }

  /** Ends the writing for a place. The model is busy until it has done so; rejects if it cannot be told. */
  async stop(place: string): Promise<void> {
    const written = this.places.get(place);
    if (this.halt === null || written?.rewrite.state !== "writes" || written.rewrite.stopping) return;
    written.rewrite = { state: "writes", stopping: true };
    this.changed();
    if (!written.asked) return;
    try {
      await this.halt();
    } catch (e) {
      if (written.rewrite.state === "writes") written.rewrite = { state: "writes" };
      this.changed();
      throw e;
    }
  }

  /** `wish`: what the user wants of the text. */
  ask(place: string, which: W, wish: string | null): void {
    const { book, places } = this;
    if (book === null || this.writing) return;
    this.writing = true;
    const written: Written<W> = { which, rewrite: { state: "writes" } };
    places.set(place, written);
    const text = (): Promise<string | null> => {
      written.asked = true;
      return this.write(book, which, wish);
    };
    const isStopped = () => written.rewrite.state === "writes" && written.rewrite.stopping === true;
    const unwanted = () => this.places !== places || isStopped();
    (this.ready === null ? text() : this.ready(book).then(() => (unwanted() ? null : text())))
      .then(
        (text): Rewrite => (text === null ? { state: "nothing" } : { state: "proposal", text }),
        (error: unknown): Rewrite => ({ state: "failed", error }),
      )
      .then((rewrite) => {
        this.writing = false;
        // A text that comes all the same is not wanted, and who stopped it knows.
        places.set(place, isStopped() ? { which, rewrite: { state: "stopped" }, known: true } : { which, rewrite });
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

  /** The texts to be looked at, but for that at the place `chosen`; `ready`: there is a proposal. */
  waiting(chosen: string | null): { which: W; ready: boolean }[] {
    return [...this.places]
      .filter(([place, { rewrite, known }]) => place !== chosen && rewrite.state !== "writes" && !known)
      .map(([, { which, rewrite }]) => ({ which, ready: rewrite.state === "proposal" }));
  }

  /** The place is in sight. A proposal goes on waiting for its answer. */
  looked(place: string): void {
    const written = this.places.get(place);
    if (written && (written.rewrite.state === "nothing" || written.rewrite.state === "failed")) written.known = true;
  }

  drop(place: string): void {
    this.places.delete(place);
  }
}
