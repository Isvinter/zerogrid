/**
 * The changes of flights on their way to the core. Per flight they are saved
 * one after the other; flights do not wait for each other. Of each field only
 * the newest value counts: it replaces one that waits or has failed, and comes
 * after one that is being saved. No DOM.
 */
import type { FlightChange } from "./api";
import type { FlushResult } from "./notes";

type Field = FlightChange["field"];

/** It stays, marked as failed, if it could not be saved. */
interface Edit {
  change: FlightChange;
  failed: boolean;
}

export class FlightEdits {
  /** What is not saved, per flight: the newest change of each field, in their order. */
  private readonly edits = new Map<string, Map<Field, Edit>>();
  /** The flights being saved. */
  private readonly running = new Map<string, Promise<void>>();
  private readonly forgotten = new Set<string>();
  private edited = 0;

  /**
   * `store` saves a change and throws if that fails (and tells the user).
   * `changed` is told after each change that was saved.
   */
  constructor(
    private readonly store: (id: string, change: FlightChange) => Promise<void>,
    private readonly changed: (id: string) => void,
  ) {}

  /** Saves a change after those before it. One that failed is tried again if it comes again. */
  set(id: string, change: FlightChange): void {
    if (this.forgotten.has(id)) return;
    const edits = this.edits.get(id) ?? new Map<Field, Edit>();
    this.edits.set(id, edits);
    const before = edits.get(change.field);
    if (before && JSON.stringify(before.change.value) === JSON.stringify(change.value)) {
      before.failed = false;
    } else {
      this.edited += 1;
      edits.delete(change.field);
      edits.set(change.field, { change, failed: false });
    }
    this.save(id);
  }

  /** The newest change of a field that is not saved, also if that failed. */
  pending(id: string, field: Field): FlightChange | undefined {
    return this.edits.get(id)?.get(field)?.change;
  }

  /**
   * Saves everything, also what failed before. Waits at most `timeoutMs`, as a
   * save may never return. What failed counts more than what still runs.
   */
  async flush(timeoutMs: number): Promise<FlushResult> {
    for (const [id, edits] of this.edits) {
      for (const edit of edits.values()) edit.failed = false;
      this.save(id);
    }
    let timer: ReturnType<typeof setTimeout> | undefined;
    let late = false;
    const timeout = new Promise<void>((resolve) => {
      timer = setTimeout(() => {
        late = true;
        resolve();
      }, timeoutMs);
    });
    // Others may begin meanwhile.
    while (this.running.size > 0 && !late) await Promise.race([Promise.all(this.running.values()), timeout]);
    clearTimeout(timer);
    if ([...this.edits.values()].some((edits) => [...edits.values()].some((edit) => edit.failed))) return "failed";
    return this.running.size > 0 ? "timeout" : "saved";
  }

  /** Resolves when nothing of the flight is being saved or waits for it. What failed stays pending. */
  async settled(id: string): Promise<void> {
    for (let run = this.running.get(id); run; run = this.running.get(id)) await run;
  }

  /** The flight is gone: nothing more is sent for it, and nothing more is told about it. */
  forget(id: string): void {
    this.forgotten.add(id);
    this.edits.delete(id);
    this.running.delete(id);
  }

  /** Counts the changes, but not further tries to save one. */
  newEdits(): number {
    return this.edited;
  }

  private save(id: string): void {
    if (this.running.has(id) || !this.next(id)) return;
    const run = this.saveAll(id).finally(() => {
      this.running.delete(id);
      // Set after the last save was done, but before this.
      this.save(id);
    });
    this.running.set(id, run);
  }

  private next(id: string): Edit | undefined {
    return [...(this.edits.get(id)?.values() ?? [])].find((edit) => !edit.failed);
  }

  private async saveAll(id: string): Promise<void> {
    for (let edit = this.next(id); edit; edit = this.next(id)) {
      const { change } = edit;
      let stored = true;
      try {
        await this.store(id, change);
      } catch {
        stored = false;
      }
      // Replaced by a newer one, or the flight is gone.
      const wanted = this.edits.get(id)?.get(change.field) === edit;
      if (wanted && stored) this.edits.get(id)?.delete(change.field);
      else if (wanted) edit.failed = true;
      // Whatever goes wrong in there, the saves go on.
      if (stored) queueMicrotask(() => !this.forgotten.has(id) && this.changed(id));
    }
  }
}
