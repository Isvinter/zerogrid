// The changes of finished calendars on their way to the core. Without the DOM and
// without run-time imports, so `node --test` can load it.

import type { OpenCalendar } from "./api";
import type { FlushResult } from "./notes";

export interface CalendarEditsHost {
  open(id: string): Promise<OpenCalendar>;
  /** The calendar as it is after a change. */
  changed(calendar: OpenCalendar): void;
  /** A change of this calendar was not made; `reopened`: it was read again for that, and is told next. */
  failed(e: unknown, calendar: OpenCalendar, reopened: boolean): void;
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

/** A change that was asked for, and what became of it. */
interface Asked {
  at: number;
  /** `none`: it changed nothing, for which the core keeps no step to take back. */
  outcome: "waits" | "made" | "failed" | "none";
  over: number;
}

/** What waits for one calendar. */
interface Line {
  tail: Promise<unknown>;
  jobs: number;
  /** How many of them are changes, not readings. */
  changes: number;
  /** The changes no undo was for yet, while anything waits. */
  asked: Asked[];
}

/** After these the page may show something else than the calendar: `io` can come after it was stored. */
const UNSURE: unknown[] = ["calendar_changed", "io"];
const GONE = { code: "not_found", message: "nobody waits for this calendar any more" };

export const codeOf = (e: unknown): unknown => (e as { code?: unknown } | null)?.code;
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
  /** Tells what was before and after: counts the askings and their ends. */
  private clock = 0;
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
  send(id: string, step: Step, done?: (changed: Changed) => void): Promise<Changed | null> {
    return this.change(id, this.ask(id), step, done);
  }

  /**
   * Like `send`, for taking back the last change. Asked for while changes are on
   * their way it is meant for the last of them: if that is not made, nothing is
   * taken back in its place.
   */
  undo(id: string, step: Step, done?: (changed: Changed) => void): Promise<Changed | null> {
    const at = ++this.clock;
    return this.change(id, null, (now) => (this.isThere(id, at) ? step(now) : null), done);
  }

  private change(id: string, asked: Asked | null, step: Step, done?: (changed: Changed) => void): Promise<Changed | null> {
    return this.after(id, async (isOpen) => {
      if (!isOpen()) return null;
      const before = this.last.get(id);
      if (before === undefined) return null;
      const made = (after: OpenCalendar): Changed => {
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
        const now = UNSURE.includes(codeOf(e)) ? await this.host.open(id).catch(() => null) : null;
        if (!isOpen()) return null;
        if (now !== null && codeOf(e) === "io" && !isSame(before, now)) return made(now);
        this.end(asked, "failed");
        this.failures++;
        this.host.failed(e, before, now !== null);
        if (now !== null) {
          this.last.set(id, now);
          this.host.changed(now);
        }
        return null;
      }
    });
  }

  /** Another change, in the same line: what comes of it goes only to who asked. */
  run(id: string, change: (now: OpenCalendar) => Promise<OpenCalendar>): Promise<OpenCalendar> {
    const asked = this.ask(id);
    return this.after(id, async (isOpen) => {
      const now = this.last.get(id);
      if (!isOpen() || now === undefined) throw GONE;
      try {
        const calendar = await change(now);
        if (!isOpen()) throw GONE;
        this.last.set(id, calendar);
        this.end(asked, isSame(now, calendar) ? "none" : "made");
        return calendar;
      } catch (e) {
        this.end(asked, "failed");
        throw e;
      }
    });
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

  private line(id: string): Line {
    let line = this.lines.get(id);
    if (line === undefined) this.lines.set(id, (line = { tail: Promise.resolve(), jobs: 0, changes: 0, asked: [] }));
    return line;
  }

  /** `isOpen`: nobody forgot the calendar since the job was asked for. */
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
