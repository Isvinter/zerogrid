// Putting the list of a review together, which takes some seconds. Without the DOM
// and without run-time imports, so `node --test` can load it.

export interface ComposeHost<A> {
  /** What is to be stored first; without it there is no list. */
  before(): Promise<void>;
  /** Resolves with the id of the new draft. */
  compose(asked: A): Promise<string>;
  /** It began, or is over. */
  changed(busy: boolean): void;
  /** Resolves once the draft is open, or could not be opened: until then the order goes on. */
  composed(id: string): Promise<void>;
  failed(e: unknown): void;
  /** Failed too, but nobody waits for it any more: only for the log. */
  dropped(e: unknown): void;
}

/** One order at a time; who does not wait for the answer finds the draft in the list. */
export class Composing<A> {
  /** Another object for each order: a late answer finds that it is not this any more. */
  private run: object | null = null;
  private readonly host: ComposeHost<A>;

  // Spelled out: `node --test` knows no parameter properties.
  constructor(host: ComposeHost<A>) {
    this.host = host;
  }

  get busy(): boolean {
    return this.run !== null;
  }

  async begin(asked: A): Promise<void> {
    if (this.run !== null) return;
    const run = {};
    this.run = run;
    this.host.changed(true);
    try {
      await this.host.before();
      if (this.run !== run) return;
      const id = await this.host.compose(asked);
      if (this.run !== run) return;
      await this.host.composed(id);
      if (this.run === run) this.stop();
    } catch (e) {
      if (this.run !== run) {
        this.host.dropped(e);
        return;
      }
      this.stop();
      this.host.failed(e);
    }
  }

  /** The form is left, or the account changes: the answer is not waited for. */
  stop(): void {
    if (this.run === null) return;
    this.run = null;
    this.host.changed(false);
  }
}

/** Ticks that are stored one after the other. */
export class Storing {
  private readonly waiting = new Set<Promise<void>>();
  private last: Promise<unknown> = Promise.resolve();

  /** Stores one more, also if the one before it could not be. */
  add(store: () => Promise<void>): void {
    const mine = this.last.then(store);
    this.waiting.add(mine);
    this.last = mine.catch(() => undefined).then(() => this.waiting.delete(mine));
  }

  /** Resolves once those are stored that wait now; fails if one of them could not be. */
  async all(): Promise<void> {
    await Promise.all(this.waiting);
  }
}
