// The changes of finished calendars on their way to the core. Without the DOM and
// without run-time imports, so `node --test` can load it.

import type { OpenCalendar } from "./api";
import type { FlushResult } from "./notes";

export interface CalendarEditsHost {
  open(id: string): Promise<OpenCalendar>;
  /** The calendar as it is after a change. */
  changed(calendar: OpenCalendar): void;
  /** A change of this calendar was not made. */
  failed(e: unknown, calendar: OpenCalendar): void;
  /** The error says that the calendar is deleted, or its account closed. */
  gone(e: unknown): boolean;
}

/** A calendar before and after a change. */
export interface Changed {
  before: OpenCalendar;
  after: OpenCalendar;
}

/** Asks the core for a change of the calendar as it is by then; `null`: there is nothing to change. */
export type Step = (now: OpenCalendar) => Promise<OpenCalendar> | null;

/** What waits for one calendar. */
interface Line {
  tail: Promise<unknown>;
  jobs: number;
  /** How many of them are changes, not readings. */
  changes: number;
}

/** After these the page may show something else than the calendar: `io` can come after it was stored. */
const UNSURE: unknown[] = ["calendar_changed", "io"];
const GONE = { code: "not_found", message: "nobody waits for this calendar any more" };

const codeOf = (e: unknown): unknown => (e as { code?: unknown } | null)?.code;
const isSame = (a: OpenCalendar, b: OpenCalendar): boolean => JSON.stringify([a.undo, a.made]) === JSON.stringify([b.undo, b.made]);

/**
 * Per calendar one change goes after the other, also those of its birthdays and
 * holidays, and reading it waits for them: so every answer is newer than the one
 * before, and each change is made from what the last one answered.
 */
export class CalendarEdits {
  private readonly lines = new Map<string, Line>();
  private readonly last = new Map<string, OpenCalendar>();
  private failures = 0;
  private readonly host: CalendarEditsHost;

  // Spelled out: `node --test` knows no parameter properties.
  constructor(host: CalendarEditsHost) {
    this.host = host;
  }

  /** Changes are on their way. */
  busy(id: string): boolean {
    return (this.lines.get(id)?.changes ?? 0) > 0;
  }

  /** The calendar after the changes asked for so far. */
  read(id: string): Promise<OpenCalendar> {
    return this.after(id, async (isOpen) => {
      const calendar = await this.host.open(id);
      if (isOpen()) this.last.set(id, calendar);
      return calendar;
    }, false);
  }

  /** `null` if it was not made, which is told. `done` runs before the page is told. */
  async send(id: string, step: Step, done?: (changed: Changed) => void): Promise<Changed | null> {
    return this.after(id, async (isOpen) => {
      if (!isOpen()) return null;
      const before = this.last.get(id);
      if (before === undefined) return null;
      const made = (after: OpenCalendar): Changed => {
        this.last.set(id, after);
        const changed = { before, after };
        done?.(changed);
        this.host.changed(after);
        return changed;
      };
      try {
        const after = await step(before);
        return after === null || !isOpen() ? null : made(after);
      } catch (e) {
        if (!isOpen()) return null;
        if (this.host.gone(e)) {
          this.forget(id);
          return null;
        }
        const now = UNSURE.includes(codeOf(e)) ? await this.host.open(id).catch(() => null) : null;
        if (!isOpen()) return null;
        if (now !== null && codeOf(e) === "io" && !isSame(before, now)) return made(now);
        this.failures++;
        this.host.failed(e, before);
        if (now !== null) {
          this.last.set(id, now);
          this.host.changed(now);
        }
        return null;
      }
    });
  }

  /** Another change, in the same line: what comes of it goes only to who asked. */
  run(id: string, change: () => Promise<OpenCalendar>): Promise<OpenCalendar> {
    return this.after(id, async (isOpen) => {
      if (!isOpen()) throw GONE;
      const calendar = await change();
      if (!isOpen()) throw GONE;
      this.last.set(id, calendar);
      return calendar;
    });
  }

  /** Resolves when nothing waits any more for the calendar. */
  async settled(id: string): Promise<void> {
    for (let line = this.lines.get(id); line !== undefined; line = this.lines.get(id)) await line.tail;
  }

  /** Waits for all that is on its way, at most `timeoutMs`, as an answer may never come. */
  async flush(timeoutMs: number): Promise<FlushResult> {
    const { failures } = this;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const timeout = new Promise<FlushResult>((resolve) => (timer = setTimeout(() => resolve("timeout"), timeoutMs)));
    const all = Promise.all([...this.lines.keys()].map((id) => this.settled(id)));
    const done = all.then((): FlushResult => (failures === this.failures ? "saved" : "failed"));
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

  /** `isOpen`: nobody forgot the calendar since the job was asked for. */
  private after<T>(id: string, job: (isOpen: () => boolean) => Promise<T>, changes = true): Promise<T> {
    const line = this.lines.get(id) ?? { tail: Promise.resolve(), jobs: 0, changes: 0 };
    this.lines.set(id, line);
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
