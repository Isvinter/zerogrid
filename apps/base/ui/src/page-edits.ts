// The changes of finished calendars and reviews, here called works, on their way to
// the core. Without the DOM and without run-time imports, so `node --test` can load it.

import type { FlushResult } from "./notes";

/** What the core answers of a calendar or a review. */
export interface Opened<M = unknown> {
  entry: { id: string };
  /** A change can be taken back. */
  undo: boolean;
  /** `null` while it is not finished. */
  made: M | null;
}

export interface PageEditsHost<O> {
  open(id: string): Promise<O>;
  /** The work as it is after a change. */
  changed(work: O): void;
  /** The work was read again and is not as it was, which is shown next: what was meant for the one before is to go along. */
  reread(changed: Changed<O>): void;
  /** A change of this work was not made; `reopened`: it was read again for that, and is told next. */
  failed(e: unknown, work: O, reopened: boolean): void;
  /** The error says that the work is deleted, or its account closed. */
  gone(e: unknown): boolean;
  /** The codes of a change that was made for something else than is there by now. */
  outdated: readonly string[];
}

/** A work before and after a change. */
export interface Changed<O> {
  before: O;
  after: O;
}

/** Asks the core for a change of the work as it is by then; `null`: there is nothing to change. */
export type Step<O> = (now: O) => Promise<O> | null;

/** A change that was asked for, and what became of it. */
interface Asked {
  at: number;
  /** `none`: it changed nothing, for which the core keeps no step to take back. */
  outcome: "waits" | "made" | "failed" | "none";
  over: number;
}

/** What waits for one work. */
interface Line {
  tail: Promise<unknown>;
  jobs: number;
  /** How many of them are changes, not readings. */
  changes: number;
  /** How many changes were not made. */
  failures: number;
  /** The changes no undo was for yet, while anything waits. */
  asked: Asked[];
}

export const codeOf = (e: unknown): unknown => (e as { code?: unknown } | null)?.code;
/** Whether an error has one of these codes. */
export const isOneOf = (codes: readonly string[], e: unknown): boolean => codes.some((code) => code === codeOf(e));
const isSame = (a: Opened, b: Opened): boolean => JSON.stringify([a.undo, a.made]) === JSON.stringify([b.undo, b.made]);

/**
 * Per work one change goes after the other, also those of the birthdays and holidays
 * of a calendar, and reading it waits for them: so every answer is newer than the one
 * before, and each change is made from what the last one answered.
 */
export class PageEdits<O extends Opened> {
  private readonly lines = new Map<string, Line>();
  private readonly last = new Map<string, O>();
  /** Tells what was before and after: counts the askings and their ends. */
  private clock = 0;
  private readonly host: PageEditsHost<O>;

  // Spelled out: `node --test` knows no parameter properties.
  constructor(host: PageEditsHost<O>) {
    this.host = host;
  }

  /** Changes are on their way. */
  busy(id: string): boolean {
    return (this.lines.get(id)?.changes ?? 0) > 0;
  }

  /** The work after the changes asked for so far. */
  read(id: string): Promise<O> {
    return this.after(id, async (isOpen) => {
      const work = await this.host.open(id);
      if (isOpen()) this.again(id, work);
      return work;
    }, false);
  }

  /** `null` if it was not made, which is told. `done` runs before the page is told. */
  send(id: string, step: Step<O>, done?: (changed: Changed<O>) => void): Promise<Changed<O> | null> {
    return this.change(id, this.ask(id), step, done);
  }

  /**
   * Like `send`, for taking back the last change. Asked for while changes are on
   * their way it is meant for the last of them: if that is not made, nothing is
   * taken back in its place.
   */
  undo(id: string, step: Step<O>, done?: (changed: Changed<O>) => void): Promise<Changed<O> | null> {
    const at = ++this.clock;
    return this.change(id, null, (now) => (this.isThere(id, at) ? step(now) : null), done);
  }

  private change(id: string, asked: Asked | null, step: Step<O>, done?: (changed: Changed<O>) => void): Promise<Changed<O> | null> {
    return this.after(id, async (isOpen) => {
      if (!isOpen()) return null;
      const before = this.last.get(id);
      if (before === undefined) return null;
      const made = (after: O): Changed<O> => {
        this.last.set(id, after);
        this.end(asked, isSame(before, after) ? "none" : "made");
        const changed = { before, after };
        done?.(changed);
        this.host.changed(after);
        return changed;
      };
      try {
        const after = await step(before);
        if (after !== null && isOpen()) return made(after);
        this.end(asked, "none");
        return null;
      } catch (e) {
        if (!isOpen()) return null;
        if (this.host.gone(e)) {
          this.forget(id);
          return null;
        }
        // The page may show something else than the work: `io` can come after it was stored.
        const unsure = isOneOf(this.host.outdated, e) || codeOf(e) === "io";
        const now = unsure ? await this.host.open(id).catch(() => null) : null;
        if (!isOpen()) return null;
        if (now !== null && codeOf(e) === "io" && !isSame(before, now)) return made(now);
        this.end(asked, "failed");
        this.line(id).failures++;
        this.host.failed(e, before, now !== null);
        if (now !== null) {
          this.again(id, now);
          this.host.changed(now);
        }
        return null;
      }
    });
  }

  /** The work was read again. */
  private again(id: string, after: O): void {
    const before = this.last.get(id);
    this.last.set(id, after);
    if (before !== undefined && !isSame(before, after)) this.host.reread({ before, after });
  }

  // --- what an undo is for -------------------------------------------------------------

  private ask(id: string): Asked {
    const asked: Asked = { at: ++this.clock, outcome: "waits", over: 0 };
    this.line(id).asked.push(asked);
    return asked;
  }

  private end(asked: Asked | null, outcome: Asked["outcome"]): void {
    if (asked !== null) Object.assign(asked, { outcome, over: ++this.clock });
  }

  /** Whether the change is there that an undo asked for at `at` is meant for. All asked for before that are over. */
  private isThere(id: string, at: number): boolean {
    const { asked } = this.line(id);
    for (;;) {
      const last = asked.map((one) => one.at < at).lastIndexOf(true);
      if (last < 0) return true;
      const [one] = asked.splice(last, 1);
      if (one!.outcome === "made") return true;
      // One that had failed before was known not to be there.
      if (one!.outcome === "failed" && one!.over > at) return false;
    }
  }

  /** Resolves when nothing waits any more for the work: to whether all changes were made that were on their way. */
  async settled(id: string): Promise<boolean> {
    let made = true;
    for (let line = this.lines.get(id); line !== undefined; line = this.lines.get(id)) {
      const { failures } = line;
      await line.tail;
      made &&= line.failures === failures;
    }
    return made;
  }

  /** Waits for all that is on its way, at most `timeoutMs`, as an answer may never come. */
  async flush(timeoutMs: number): Promise<FlushResult> {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const timeout = new Promise<FlushResult>((resolve) => (timer = setTimeout(() => resolve("timeout"), timeoutMs)));
    const all = Promise.all([...this.lines.keys()].map((id) => this.settled(id)));
    const done = all.then((made): FlushResult => (made.every(Boolean) ? "saved" : "failed"));
    return Promise.race([done, timeout]).finally(() => clearTimeout(timer));
  }

  /** `id` is deleted; without one, the account changes. What waits is not sent, and no answer counts. */
  forget(id?: string): void {
    if (id === undefined) {
      this.lines.clear();
      this.last.clear();
      return;
    }
    this.lines.delete(id);
    this.last.delete(id);
  }

  private line(id: string): Line {
    let line = this.lines.get(id);
    if (line === undefined) this.lines.set(id, (line = { tail: Promise.resolve(), jobs: 0, changes: 0, failures: 0, asked: [] }));
    return line;
  }

  /** `isOpen`: nobody forgot the work since the job was asked for. */
  private after<T>(id: string, job: (isOpen: () => boolean) => Promise<T>, changes = true): Promise<T> {
    const line = this.line(id);
    line.jobs++;
    if (changes) line.changes++;
    const isOpen = () => this.lines.get(id) === line;
    const run = line.tail.then(() => job(isOpen));
    line.tail = run.catch(() => undefined).then(() => {
      line.jobs--;
      if (changes) line.changes--;
      if (line.jobs === 0 && isOpen()) this.lines.delete(id);
    });
    return run;
  }
}
