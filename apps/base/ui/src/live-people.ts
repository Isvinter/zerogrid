/**
 * The live positions of others. Base only shows them; they are sent by Trail.
 * `LivePeople` asks the core for them while an account is open and the window
 * is in sight, and lets their age grow. The core decides who is seen and for
 * how long, and tells of every change once: whoever makes one calls `refresh`
 * for that and has to listen before the first `reset`.
 */

// No run-time imports, so `node --test` can load it.

import type { LivePosition } from "./api";

/** How often the age grows while somebody is seen. */
const AGE_MS = 10_000;

export interface LivePeopleHost {
  /** What the core has seen. */
  positions(): Promise<LivePosition[]>;
  /** Whether the core asks the server for them. */
  watch(on: boolean): Promise<void>;
  /** Who is seen changed, or time has passed. */
  changed(people: LivePosition[]): void;
  showError(error: unknown): void;
}

export class LivePeople {
  private people: LivePosition[] = [];
  private signedIn = false;
  /** Counts the reads and the changes of account: only the answer to the newest read counts. */
  private reads = 0;
  private timer: number | undefined;
  private readonly host: LivePeopleHost;

  constructor(host: LivePeopleHost) {
    this.host = host;
    document.addEventListener("visibilitychange", () => {
      this.watch();
      this.tick();
      if (this.inSight()) void this.refresh();
    });
  }

  of(user: string): LivePosition | null {
    return this.people.find((person) => person.user === user) ?? null;
  }

  /** Whose account is open changed: nobody is seen until `refresh`. */
  reset(signedIn: boolean): void {
    this.reads++;
    this.signedIn = signedIn;
    this.set([]);
    this.watch();
  }

  /** Reads what the core has seen; it tells of every change. */
  async refresh(): Promise<void> {
    if (!this.signedIn) return;
    const read = ++this.reads;
    try {
      const people = await this.host.positions();
      if (read === this.reads) this.set(people);
    } catch (e) {
      if (read === this.reads) this.host.showError(e);
    }
  }

  private inSight(): boolean {
    return document.visibilityState === "visible";
  }

  private watch(): void {
    this.host.watch(this.signedIn && this.inSight()).catch((e: unknown) => this.host.showError(e));
  }

  private set(people: LivePosition[]): void {
    this.people = people;
    this.tick();
  }

  /** Shows everything as of now, and again in a while as long as there is somebody to see. */
  private tick(): void {
    window.clearTimeout(this.timer);
    this.timer = undefined;
    this.host.changed(this.people);
    if (this.people.length > 0 && this.inSight()) this.timer = window.setTimeout(() => this.tick(), AGE_MS);
  }
}
