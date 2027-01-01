// The changes of the list of a review on their way to the core, and the words being
// typed into it. Without the DOM and without run-time imports, so `node --test` can
// load it.

import type { OpenReview, ReviewChapter, ReviewEdit, ReviewList } from "./api";
import type { FlushResult } from "./notes";

/** As in `review-list-logic.ts`: the change that is due by then, asked for in the list `clicked`, or `null`. */
type Step = (now: ReviewList, clicked: ReviewList) => ReviewEdit | null;

export interface ReviewEditsHost {
  open(id: string): Promise<OpenReview>;
  edit(id: string, edit: ReviewEdit): Promise<OpenReview>;
  renew(id: string): Promise<OpenReview>;
  /** The review as it is to be shown now, with what is still on its way. */
  changed(review: OpenReview): void;
  /** A change was not made; the list is told by `changed` as it is stored. */
  failed(e: unknown, review: OpenReview): void;
  /** The error says that the review is deleted, or its account closed. */
  gone(e: unknown): boolean;
  /** The new list of this one begins, or is over, as `renewing` tells. What is typed at the beginning goes before it. */
  renewing(id: string): void;
  /** What stands in the field of a title that was refused; `null`: it is not in sight. */
  titleField(id: string, chapter: string): string | null;
  /** These words have no place in the review any more, which is told by `changed` or `read`. */
  lost(review: OpenReview, words: LostWords[]): void;
}

/** Words that were not stored, and the chapter they were for. */
export interface LostWords {
  title: string;
  text: string;
}

/** `none`: there was nothing to change. `gone`: nobody waits for it any more. */
export type Sent = "made" | "none" | "failed" | "gone";
export type TextField = "title" | "keywords";

/** What waits for one review. */
interface Line {
  tail: Promise<unknown>;
  /** Resolves with the last of the changes, which readings are not. */
  changed: Promise<unknown>;
  jobs: number;
  /** How many of them are changes. */
  changes: number;
  failures: number;
}

/** Words that are not stored yet. */
interface Draft {
  id: string;
  field: TextField;
  chapter: string;
  /** The title of the chapter. */
  of: string;
  text: string;
  /** The words on their way to the core. */
  sent: string | null;
  /** The core did not take these. */
  refused: boolean;
  timer?: ReturnType<typeof setTimeout>;
}

/** So long nobody types before keywords are stored. */
const REST_MS = 600;
/** After these the list may be another one than is shown: `io` can come after it was stored. */
const UNSURE: unknown[] = ["io", "review_not_here", "review_finished", "book_busy"];
const codeOf = (e: unknown): unknown => (e as { code?: unknown } | null)?.code;

/**
 * Per review one change goes after the other, and reading it waits for them: so every
 * answer is newer than the one before, and each change fits the list it meets. What is
 * typed goes before any other change.
 */
export class ReviewEdits {
  private readonly lines = new Map<string, Line>();
  /** The reviews as the core told them last. */
  private readonly last = new Map<string, OpenReview>();
  private readonly drafts = new Map<string, Draft>();
  /** The ticks on their way, by review and row: the one clicked last counts. */
  private readonly ticks = new Map<string, Map<string, { on: boolean }>>();
  /** By review, the words without a place, until the user has read them. */
  private readonly homeless = new Map<string, LostWords[]>();
  /** The new lists on their way, by review, and the chapters the next one is on its way into. */
  private readonly renewals = new Map<string, Set<{ into: string | null }>>();
  private edited = 0;
  private readonly host: ReviewEditsHost;
  private readonly rest: number;

  // Spelled out: `node --test` knows no parameter properties.
  constructor(host: ReviewEditsHost, rest = REST_MS) {
    this.host = host;
    this.rest = rest;
  }

  /** The review after the changes asked for so far. */
  read(id: string): Promise<OpenReview> {
    return this.after(id, false, async (isOpen) => {
      const review = await this.host.open(id);
      if (isOpen()) this.know(id, review);
      return this.asShown(review);
    });
  }

  /** Asks the core for something of the list as it has it then; `null`: there is nothing to ask for, or nobody waits for it. */
  ask<T>(id: string, ask: (now: ReviewList) => Promise<T> | null): Promise<T | null> {
    return this.after(id, false, async (isOpen) => {
      const now = isOpen() ? this.last.get(id)?.list : null;
      return now ? ask(now) : null;
    });
  }

  send(id: string, step: Step): Promise<Sent> {
    this.commit(id);
    return this.change(id, step);
  }

  /** Is seen at once, and stays so whatever is answered to changes before it. */
  async tick(id: string, key: string, on: boolean, step: Step): Promise<Sent> {
    const ticks = this.ticks.get(id) ?? new Map<string, { on: boolean }>();
    this.ticks.set(id, ticks);
    const mine = { on };
    ticks.set(key, mine);
    this.show(id);
    this.commit(id);
    return this.change(id, step, () => {
      if (ticks.get(key) === mine) ticks.delete(key);
    });
  }

  /** Puts the list together from what there is now. That takes some seconds, and chapters may go. */
  renew(id: string): Promise<Sent> {
    const over = this.begins(id, null);
    this.host.renewing(id);
    let isOver = false;
    const ended = () => {
      if (isOver) return;
      isOver = true;
      over();
      this.host.renewing(id);
    };
    this.commit(id);
    return this.change(id, null, ended).finally(ended);
  }

  /** Puts the next chapter into `chapter`, whose keywords get those of the next one: until then `joining` tells that they rest. */
  join(id: string, chapter: string, step: Step): Promise<Sent> {
    const over = this.begins(id, chapter);
    this.commit(id);
    this.show(id);
    // Words that were refused are still to be stored, and would take the place of both.
    const due: Step = (now, clicked) => (this.typed(id, "keywords", chapter) === null ? step(now, clicked) : null);
    return this.change(id, due, over).finally(over);
  }

  /** What this returns ends it. */
  private begins(id: string, into: string | null): () => void {
    const mine = { into };
    this.renewals.set(id, (this.renewals.get(id) ?? new Set()).add(mine));
    return () => void this.renewals.get(id)?.delete(mine);
  }

  /** A new list is on its way. */
  renewing(id: string): boolean {
    return this.joining(id, null);
  }

  /** The next chapter is on its way into this one; `null`: a new list is. */
  joining(id: string, chapter: string | null): boolean {
    return [...(this.renewals.get(id) ?? [])].some(({ into }) => into === chapter);
  }

  // --- what is typed ---------------------------------------------------------------------

  /** Keywords are stored after a rest, a title only with `commit`. */
  type(id: string, field: TextField, chapter: string, text: string): void {
    const key = keyOf(id, field, chapter);
    const known = this.drafts.get(key);
    const draft = known ?? { id, field, chapter, of: this.chapter(id, chapter)?.title ?? "", text, sent: null, refused: false };
    this.drafts.set(key, draft);
    // Another try with the same words is nothing new.
    if (known?.text !== text) this.edited++;
    Object.assign(draft, { text, refused: false });
    clearTimeout(draft.timer);
    if (field === "keywords") draft.timer = setTimeout(() => this.store(key, draft), this.rest);
  }

  /** What is typed is not wanted. */
  drop(id: string, field: TextField, chapter: string): void {
    this.remove(keyOf(id, field, chapter));
    this.show(id);
  }

  /** Stores what is typed; without `id`, of all reviews. */
  commit(id?: string): void {
    for (const [key, draft] of this.drafts) if (id === undefined || draft.id === id) this.store(key, draft);
  }

  /** The words that are not stored yet. */
  typed(id: string, field: TextField, chapter: string): string | null {
    return this.drafts.get(keyOf(id, field, chapter))?.text ?? null;
  }

  /** The words the core did not take, which are still to be stored. */
  refused(id: string, field: TextField, chapter: string): string | null {
    const draft = this.drafts.get(keyOf(id, field, chapter));
    return draft?.refused ? draft.text : null;
  }

  /** Counts what was typed. */
  newEdits(): number {
    return this.edited;
  }

  private store(key: string, draft: Draft): void {
    clearTimeout(draft.timer);
    const { id, field, chapter, text } = draft;
    if (draft.sent === text) return;
    draft.sent = text;
    const step: Step = ({ chapters }) => {
      const now = chapters.find((one) => one.id === chapter);
      if (!now) return null;
      if (field === "keywords") return now.keywords === text ? null : { keywords: { chapter, keywords: text } };
      return (text === "" ? !now.own_title : now.own_title && now.title === text) ? null : { title: { chapter, title: text } };
    };
    void this.change(id, step, (sent) => {
      if (this.drafts.get(key) !== draft) return;
      if (draft.sent === text) draft.sent = null;
      if (draft.text !== text) return;
      if (sent === "failed") draft.refused = true;
      else this.remove(key);
    });
  }

  private remove(key: string): void {
    clearTimeout(this.drafts.get(key)?.timer);
    this.drafts.delete(key);
  }

  private isTyped(id: string): boolean {
    return [...this.drafts.values()].some((draft) => draft.id === id);
  }

  // --- words without a place ----------------------------------------------------------------

  /** The words of a review whose chapters are gone, until `dismiss`. */
  lost(id: string): readonly LostWords[] {
    return this.homeless.get(id) ?? [];
  }

  /** The user has read them. */
  dismiss(id: string): void {
    this.homeless.delete(id);
  }

  /** Words nothing can be done with but to show them: closing waits once for the user. */
  lose(id: string, words: LostWords[]): void {
    const review = this.last.get(id);
    if (words.length === 0 || review === undefined) return;
    this.homeless.set(id, [...this.lost(id), ...words]);
    const line = this.lines.get(id);
    if (line) line.failures++;
    this.host.lost(review, words);
  }

  // --- waiting for it -------------------------------------------------------------------------

  /** Stores what is typed and waits for all changes, not for readings: whether all of it is stored. */
  async stored(id: string): Promise<boolean> {
    this.commit(id);
    let made = true;
    for (let line = this.lines.get(id); line !== undefined && line.changes > 0; line = this.lines.get(id)) {
      const { failures } = line;
      await line.changed;
      made &&= line.failures === failures;
    }
    return made && !this.isTyped(id);
  }

  /**
   * As `stored` for all reviews, but waits at most `timeoutMs`, as an answer may never
   * come. Words that wait then count as not stored, so that the user knows of them.
   */
  async flush(timeoutMs: number): Promise<FlushResult> {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const late = (): FlushResult => (this.drafts.size > 0 ? "failed" : "timeout");
    const timeout = new Promise<FlushResult>((resolve) => (timer = setTimeout(() => resolve(late()), timeoutMs)));
    this.commit();
    const all = Promise.all([...this.lines.keys()].map((id) => this.stored(id)));
    const done = all.then((stored): FlushResult => (stored.every(Boolean) ? "saved" : "failed"));
    return Promise.race([done, timeout]).finally(() => clearTimeout(timer));
  }

  /** `id` is deleted; without one, the account changes. What waits is not sent, and no answer counts. */
  forget(id?: string): void {
    for (const [key, draft] of this.drafts) if (id === undefined || draft.id === id) this.remove(key);
    for (const known of [this.lines, this.last, this.ticks, this.homeless, this.renewals]) {
      if (id === undefined) known.clear();
      else known.delete(id);
    }
  }

  // --- one change ------------------------------------------------------------------------------

  /** `step` `null`: the list is put together anew. `ended` runs before the page is told. */
  private async change(id: string, step: Step | null, ended: (sent: Sent) => void = () => undefined): Promise<Sent> {
    // What the page shows now.
    const clicked = this.last.get(id)?.list;
    return this.after(id, true, async (isOpen) => {
      const before = this.last.get(id);
      if (!isOpen() || before === undefined) return "gone";
      const over = (sent: Sent, now: OpenReview): Sent => {
        this.know(id, now);
        ended(sent);
        this.show(id);
        return sent;
      };
      const due = (now: ReviewList) => step?.(now, clicked ?? now) ?? null;
      const edit = before.list === null ? null : due(before.list);
      if (before.list === null || (step !== null && edit === null)) return over("none", before);
      try {
        const after = await (edit === null ? this.host.renew(id) : this.host.edit(id, edit));
        return isOpen() ? over("made", after) : "gone";
      } catch (e) {
        if (!isOpen()) return "gone";
        if (this.host.gone(e)) {
          this.forget(id);
          return "gone";
        }
        const now = UNSURE.includes(codeOf(e)) ? await this.host.open(id).catch(() => null) : null;
        if (!isOpen()) return "gone";
        // It is there although it failed: nothing is left to be done.
        if (codeOf(e) === "io" && step !== null && now?.list && due(now.list) === null) return over("made", now);
        this.lines.get(id)!.failures++;
        const sent = over("failed", now ?? before);
        this.host.failed(e, now ?? before);
        return sent;
      }
    });
  }

  private know(id: string, review: OpenReview): void {
    const lost: LostWords[] = [];
    for (const [key, draft] of this.drafts) {
      if (draft.id !== id || review.list?.chapters.some((chapter) => chapter.id === draft.chapter)) continue;
      this.remove(key);
      const { of, field, chapter, refused } = draft;
      // Its field is open again, and may have been changed since.
      const text = (refused && field === "title" ? this.host.titleField(id, chapter)?.trim() : null) ?? draft.text;
      if (text.trim() !== "" && text !== this.chapter(id, chapter)?.[field]) lost.push({ title: of, text });
    }
    this.last.set(id, review);
    this.lose(id, lost);
  }

  /** A chapter as the core told it last. */
  private chapter(id: string, chapter: string): ReviewChapter | undefined {
    return this.last.get(id)?.list?.chapters.find((one) => one.id === chapter);
  }

  private show(id: string): void {
    const review = this.last.get(id);
    if (review !== undefined) this.host.changed(this.asShown(review));
  }

  /** The review with what was clicked and typed since. */
  private asShown(review: OpenReview): OpenReview {
    const { id } = review.entry;
    const { list } = review;
    if (list === null) return review;
    const ticks = this.ticks.get(id);
    const ticked = (key: string, stored: boolean) => ticks?.get(key)?.on ?? stored;
    const typed = (field: TextField, chapter: string) => this.drafts.get(keyOf(id, field, chapter))?.text;
    const chapters = list.chapters.map((chapter) => ({
      ...chapter,
      ticked: ticked(`chapter ${chapter.id}`, chapter.ticked),
      keywords: typed("keywords", chapter.id) ?? chapter.keywords,
      // One that was emptied has the old one until the core proposes another.
      title: typed("title", chapter.id) || chapter.title,
      days: chapter.days.map((day) => ({ ...day, ticked: ticked(`day ${chapter.id} ${day.date}`, day.ticked) })),
    }));
    const between = list.between && { ...list.between, ticked: ticked("between", list.between.ticked) };
    return { ...review, list: { ...list, chapters, between } };
  }

  /** `isOpen`: nobody forgot the review since the job was asked for. */
  private after<T>(id: string, changes: boolean, job: (isOpen: () => boolean) => Promise<T>): Promise<T> {
    const line = this.lines.get(id) ?? { tail: Promise.resolve(), changed: Promise.resolve(), jobs: 0, changes: 0, failures: 0 };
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
    if (changes) line.changed = line.tail;
    return run;
  }
}

const keyOf = (id: string, field: TextField, chapter: string): string => `${id} ${field} ${chapter}`;
