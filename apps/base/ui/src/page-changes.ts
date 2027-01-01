// The part of `PageEditor` that needs no page to be tried: which page of which work is in
// sight, what is chosen there, and the changes asked for it. Each of them is for a page or
// a place, and goes with it through the changes before its turn. Without the DOM and
// without run-time imports, so `node --test` can load it.

import type { Meant } from "./page-edit-logic";
import type { Changed, Opened, Step } from "./page-edits";
import type { Paged, PageEditHost, PageKind, PageOwn, PageWork } from "./page-kind";

/** What is chosen. Its key goes with the changes, so that what waits finds the place it was meant for. */
export type Chosen = Meant & { key: string };

/** What of `page-edit-logic.ts` is needed here. It is handed in, as it cannot be imported. */
type Logic = Pick<typeof import("./page-edit-logic"), "isThere" | "takeAlong" | "undoneText" | "whatChanged">;

/** The fields for the texts of a page, as far as they are needed here. */
interface Texts<M> {
  show(id: string, made: M, at: number): void;
  follow(made: M, pageAfter: (at: number) => number | null): void;
}

export abstract class PageChanges<O extends Opened<M>, M extends Paged, E, K extends string> {
  protected readonly host: PageEditHost<O>;
  protected readonly own: PageOwn<O, M, E, K>;
  protected readonly kind: PageKind<M, E, K>;
  protected work: PageWork<M> | null = null;
  protected at = 0;
  protected chosen: Chosen | null = null;
  /** The page whose picture is in sight; that of `at` may still be on its way. `null`: it has another place by now. */
  protected seenAt: number | null = 0;
  /** The pages are in sight. */
  protected open = false;
  private readonly logic: Logic;
  /** What the changes on their way are meant for, each with the id of its work. */
  private waiting: { id: string; on: Meant }[] = [];
  /** Counts the pages the user turned to, and what was typed: only who does neither is led to another page. */
  private turns = 0;
  private leading = false;

  // Spelled out: `node --test` knows no parameter properties.
  protected constructor(host: PageEditHost<O>, own: PageOwn<O, M, E, K>, logic: Logic) {
    this.host = host;
    this.own = own;
    this.kind = own.kind;
    this.logic = logic;
  }

  protected abstract readonly texts: Texts<M>;
  /** Ends what is being typed or moved, and stores it, but not again what could not be stored: an undo is not for that. */
  protected abstract finish(): void;
  /** What is chosen is no longer: what was typed or moved is stored. `other`: another work comes into sight. */
  protected abstract leave(other: boolean): void;
  /** What is chosen is not there any more. */
  protected abstract lose(): void;
  /** Nothing may be on its way any more. */
  protected abstract settle(): void;
  protected abstract render(): void;
  /** Says what came of a change; the next one takes it back. */
  abstract tell(text: string): void;

  /** The work as it is now, with the page that comes into sight. */
  show(work: PageWork<M>, at: number): void {
    const other = this.work?.entry.id !== work.entry.id;
    if (other || at !== this.at) {
      this.leave(other);
      this.went();
      this.tell("");
    }
    this.open = true;
    this.work = work;
    this.at = at;
    if (this.chosen !== null && !this.logic.isThere(this.kind, work.made, at, this.chosen.key)) this.lose();
    this.texts.show(work.entry.id, work.made, at);
    this.render();
  }

  /** The user turned to another page, or types in this one: nothing asked for before leads away from it. */
  protected went(): void {
    if (!this.leading) this.turns++;
  }

  // --- what is asked for ------------------------------------------------------------------

  /**
   * Makes a change of `id`, also one that is asked for elsewhere in the side bar; what
   * becomes of it is told here. `on`: what it is meant for, where `wanted` is to come.
   */
  async store(id: string, step: Step<O>, on: Meant | null = null, wanted?: string): Promise<Changed<O> | null> {
    this.tell("");
    const waits = on === null ? [] : [{ id, on }];
    this.waiting.push(...waits);
    const changed = await this.after(id, this.host.edits.send(id, step, (done) => this.follow(done, on, wanted)));
    this.waiting = this.waiting.filter((one) => !waits.includes(one));
    return changed;
  }

  /** A change of the page in sight, see `ChangePage`. */
  async change(edit: (now: M, at: number) => E | null): Promise<number | null> {
    const on: Meant = { at: this.at, key: null };
    const id = this.work?.entry.id;
    const { turns } = this;
    const changed = await this.send(on, edit);
    return changed !== null && this.open && this.work?.entry.id === id && turns === this.turns ? on.at : null;
  }

  /** Asks for a change of the work as it is when its turn comes, `on` the page or place it is meant for; `null`: it was not made. */
  protected async send(on: Meant, edit: (now: M, at: number) => E | null, wanted?: string): Promise<Changed<O> | null> {
    const { work } = this;
    if (work === null) return null;
    const { id } = work.entry;
    const step: Step<O> = ({ made }) => {
      // With its page what was to be changed is gone.
      const asked = made === null || on.at === null ? null : edit(made, on.at);
      return asked === null ? null : this.own.edit(id, asked);
    };
    return this.store(id, step, on, wanted);
  }

  protected async write(at: number, key: K, text: string): Promise<boolean> {
    const isSo = (now: M, on: number) => this.kind.texts(now, on).find((one) => one.key === key)?.text === text;
    return (await this.send({ at, key }, (now, on) => (isSo(now, on) ? null : this.kind.write(now, on, key, text)))) !== null;
  }

  /** What was sent shows at once that it is on its way, and at the end that nothing is any more. */
  private async after(id: string, sent: Promise<Changed<O> | null>): Promise<Changed<O> | null> {
    this.render();
    const changed = await sent;
    await this.host.edits.settled(id);
    this.settle();
    this.render();
    return changed;
  }

  /** The page in sight, the place that was changed, the chosen one and all that waits are where they are now. */
  follow({ before, after }: Changed<O>, on: Meant | null = null, wanted?: string): void {
    const [had, made] = [before.made, after.made];
    if (had === null || made === null) return;
    const { id } = after.entry;
    const isShown = this.work?.entry.id === id;
    const waiting = this.waiting.filter((one) => one.id === id).map((one) => one.on);
    const chosen = isShown ? this.chosen : null;
    const stays = this.logic.takeAlong(this.kind, had, made, { chosen, on, wanted, waiting });
    if (!isShown) return;
    if (!stays) this.lose();
    const pageAfter = (at: number) => this.kind.pageAfter(had, made, at);
    this.texts.follow(made, pageAfter);
    const now = pageAfter(this.at);
    if (now === this.at) return;
    // Of a page that is gone the next one takes the place.
    this.at = now ?? Math.min(this.at, made.pages.length - 1);
    this.seenAt = null;
    this.host.moved(this.at);
  }

  // --- taking it back ---------------------------------------------------------------------

  protected async undo(): Promise<void> {
    if (this.work === null || !this.open) return;
    this.finish();
    const { id } = this.work.entry;
    const { turns, chosen } = this;
    this.tell("");
    const step: Step<O> = (now) => (now.undo ? this.own.undo(id) : null);
    const changed = await this.after(id, this.host.edits.undo(id, step, (done) => this.follow(done, chosen)));
    if (changed === null || !this.open || this.work?.entry.id !== id) return;
    this.tellUndone(changed, turns === this.turns);
  }

  private tellUndone({ before, after }: Changed<O>, stays: boolean): void {
    if (before.made === null || after.made === null) return;
    const what = this.logic.whatChanged(this.kind, before.made, after.made, this.at);
    if (what !== null && what.at !== this.at && stays) {
      this.leading = true;
      this.host.goTo(what.at);
      this.leading = false;
    }
    this.tell(this.logic.undoneText(after.made, what, this.at));
  }

  protected canUndo(): boolean {
    return this.work !== null && (this.work.undo || this.host.edits.busy(this.work.entry.id));
  }
}
