// The days of the list of a review whose photos are unfolded. Nothing of it is stored.
// Without the DOM and without run-time imports, so `node --test` can load it.

import type { DayPhoto, ReviewDay } from "./api";
import type { GroupView } from "./review-list-logic";

/** The photos of a row, and its `photos_key` in the list they were asked for with. */
export interface RowPhotos {
  photos: readonly DayPhoto[];
  of: string;
}

/** A day that is unfolded. It stays the same wherever the day goes. */
export interface Unfolded {
  /** Those in sight; `null`: none came yet. */
  readonly photos: readonly DayPhoto[] | null;
}

export interface UnfoldedHost {
  /** The photos of a row of the list as the core has it; `null`: it is not there. */
  ask(key: string): Promise<RowPhotos | null>;
  /** Other photos are to be shown. */
  changed(): void;
  failed(e: unknown): void;
}

interface Entry {
  readonly shown: { photos: readonly DayPhoto[] | null };
  /** The row it is now. */
  key: string;
  /** The `photos_key` of what is shown, and of what was asked for last. */
  of: string | null;
  asked: string | null;
}

export class UnfoldedDays {
  private entries: Entry[] = [];
  /** The rows in sight, by key. */
  private rows = new Map<string, ReviewDay>();
  private readonly host: UnfoldedHost;

  // Spelled out: `node --test` knows no parameter properties.
  constructor(host: UnfoldedHost) {
    this.host = host;
  }

  /** `null`: it is folded. */
  of(key: string): Unfolded | null {
    return this.entry(key)?.shown ?? null;
  }

  /** The row of an unfolded day; `null`: it is there no more. */
  keyOf(day: Unfolded): string | null {
    return this.entries.find(({ shown }) => shown === day)?.key ?? null;
  }

  toggle(key: string): void {
    const entry = this.entry(key);
    if (entry !== undefined) return this.drop(entry);
    const added = { shown: { photos: null }, key, of: null, asked: null };
    this.entries.push(added);
    this.fill(added);
  }

  /** All are folded. */
  clear(): void {
    this.entries = [];
  }

  /** This list is in sight now. What is unfolded goes along with its day, and other photos are asked for; `isOpen`: whether a group is. */
  follow(groups: readonly GroupView[], isOpen: (group: string) => boolean): void {
    const before = this.rows;
    this.rows = new Map(groups.flatMap(({ days }) => days.map(({ key, day }) => [key, day])));
    // Found before any goes: one that is unfolded already takes no other.
    const fresh = [...this.rows].filter(([key]) => !before.has(key));
    for (const entry of [...this.entries]) {
      if (this.rows.has(entry.key)) continue;
      const to = whereTo(before.get(entry.key), fresh);
      // Two days can become one, which is unfolded once.
      if (to === null || this.entry(to) !== undefined) this.drop(entry);
      else entry.key = to;
    }
    const inSight = new Set(groups.filter(({ key }) => isOpen(key)).flatMap(({ days }) => days.map(({ key }) => key)));
    for (const entry of this.entries) if (inSight.has(entry.key)) this.fill(entry);
  }

  private entry(key: string): Entry | undefined {
    return this.entries.find((entry) => entry.key === key);
  }

  private drop(entry: Entry): void {
    this.entries = this.entries.filter((other) => other !== entry);
  }

  /** Asks for the photos the row has in the list in sight, if they are not here and not on their way. */
  private fill(entry: Entry): void {
    const { key } = entry;
    const wanted = this.rows.get(key)?.photos_key;
    if (wanted === undefined || wanted === entry.of || wanted === entry.asked) return;
    entry.asked = wanted;
    if (wanted !== "") return void this.ask(entry, key, wanted);
    entry.shown.photos = [];
    entry.of = wanted;
  }

  private async ask(entry: Entry, key: string, wanted: string): Promise<void> {
    /** Nobody asked for it again since. */
    const isLast = () => this.entries.includes(entry) && entry.asked === wanted;
    try {
      const found = await this.host.ask(key);
      if (!this.entries.includes(entry)) return;
      if (found !== null && found.of === this.rows.get(entry.key)?.photos_key) {
        entry.shown.photos = found.photos;
        entry.of = entry.asked = found.of;
        this.host.changed();
      } else if (isLast()) {
        // The core has another list than the one in sight, which comes and asks again.
        entry.asked = null;
        // That one came before this answer.
        if (found === null && entry.key !== key) this.fill(entry);
      }
    } catch (e) {
      if (!isLast()) return;
      this.drop(entry);
      this.host.changed();
      this.host.failed(e);
    }
  }
}

/**
 * Where a day went whose row is gone: to the new row with its photos, else to the one of
 * its date, as a list put together anew can have other photos in a chapter with another id.
 */
function whereTo(was: ReviewDay | undefined, fresh: readonly (readonly [string, ReviewDay])[]): string | null {
  if (was === undefined) return null;
  const same = fresh.filter(([, day]) => was.photos_key !== "" && day.photos_key === was.photos_key);
  const found = same.length > 0 ? same : fresh.filter(([, day]) => day.date === was.date);
  return found.length === 1 ? found[0]![0] : null;
}
