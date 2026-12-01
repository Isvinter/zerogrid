/**
 * Reads of a list, one at a time. A call while a read runs gets the one read
 * that follows it; all calls made during the same running read share that
 * following read, which begins after the running one ended. So every caller
 * gets a list that was read after its call, responses never overlap, and
 * nothing has to be put in order.
 *
 * Local changes (a rename or a deletion that succeeded) are counted with
 * `changed()`. A read during which one happened is not applied, as it may not
 * know it; it is made again. If that fails, the list stays as it was patched
 * locally and the error goes to the callers. No DOM, nothing to wait for but
 * the reads themselves.
 */
export class ListReads<T> {
  private running: Promise<void> | null = null;
  private following: Promise<void> | null = null;
  private changes = 0;

  /** `apply` takes over a list; it runs at once after the read and must not wait for anything. */
  constructor(
    private readonly read: () => Promise<T>,
    private readonly apply: (list: T) => void,
  ) {}

  /** A local change that is known to have succeeded. */
  changed(): void {
    this.changes += 1;
  }

  /** Resolves once a list that was read after this call is applied; rejects if that read failed. */
  refresh(): Promise<void> {
    if (this.running === null) return this.start();
    if (this.following === null) {
      const start = () => this.start();
      this.following = this.running.then(start, start);
    }
    return this.following;
  }

  private start(): Promise<void> {
    // Calls from now on wait for the next one.
    this.following = null;
    const run = this.readCurrent();
    this.running = run;
    const done = () => {
      if (this.running === run) this.running = null;
    };
    run.then(done, done);
    return run;
  }

  /** Reads again for as long as local changes happened during the read: one more read per change. */
  private async readCurrent(): Promise<void> {
    for (;;) {
      const before = this.changes;
      const list = await this.read();
      if (before === this.changes) {
        this.apply(list);
        return;
      }
    }
  }
}
