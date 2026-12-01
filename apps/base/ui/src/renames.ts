/**
 * The renames of tours. Per tour they run one after the other, in the order
 * they were asked for; the name a tour has, or is about to have, is its
 * baseline: a name that equals it needs no new request. No DOM.
 */
export class RenameQueue {
  /** The last name known to be stored, per tour. */
  private readonly stored = new Map<string, string | null>();
  /** The renames that are not done: the last name asked for, and the end of the line. */
  private readonly pending = new Map<string, { wanted: string; tail: Promise<boolean>; open: number }>();

  /**
   * `store` stores a name and throws if that fails (and tells the user).
   * `failed` is told when the newest rename of a tour failed and none came after it.
   */
  constructor(
    private readonly store: (id: string, name: string) => Promise<void>,
    private readonly failed: (id: string, name: string) => void,
  ) {}

  /** The name the tour has or is about to have; `undefined` if nothing is known. */
  baseline(id: string): string | null | undefined {
    return this.pending.get(id)?.wanted ?? this.stored.get(id);
  }

  /** The name asked for last, while a rename is not done. */
  pendingName(id: string): string | undefined {
    return this.pending.get(id)?.wanted;
  }

  /** The name a load that is not outdated has; a rename that is not done knows better. */
  known(id: string, name: string | null): void {
    if (!this.pending.has(id)) this.stored.set(id, name);
  }

  /** Forgets the tours that are not in `ids` and have nothing pending. */
  keepOnly(ids: Set<string>): void {
    for (const id of [...this.stored.keys()]) {
      if (!ids.has(id) && !this.pending.has(id)) this.stored.delete(id);
    }
  }

  forget(id: string): void {
    if (!this.pending.has(id)) this.stored.delete(id);
  }

  /** Asks for a rename after those before it; resolves to whether it was stored. */
  request(id: string, name: string): Promise<boolean> {
    const entry = this.pending.get(id) ?? { wanted: name, tail: Promise.resolve(true), open: 0 };
    entry.wanted = name;
    entry.open += 1;
    const run = entry.tail.then(() =>
      this.store(id, name).then(
        () => {
          this.stored.set(id, name);
          return true;
        },
        () => false,
      ),
    );
    entry.tail = run;
    this.pending.set(id, entry);
    void run.then((ok) => {
      entry.open -= 1;
      const newest = entry.tail === run;
      if (entry.open === 0) this.pending.delete(id);
      if (!ok && newest) this.failed(id, name);
    });
    return run;
  }

  /**
   * Resolves when the renames of the tour that are asked for are done: to
   * whether the last one was stored (`true` if there is none).
   */
  settled(id: string): Promise<boolean> {
    return this.pending.get(id)?.tail ?? Promise.resolve(true);
  }

  /** Like `settled`, for the renames of all tours. */
  async allSettled(): Promise<boolean> {
    const done = await Promise.all([...this.pending.values()].map(({ tail }) => tail));
    return done.every((stored) => stored);
  }
}
