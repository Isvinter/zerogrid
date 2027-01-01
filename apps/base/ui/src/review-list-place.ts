/**
 * Where the rows of the list of a review stand in the window, and which one has the
 * focus: both stay as they are when the list is drawn anew, as far as there is a row for it.
 */
import { visible } from "./action-bar";
import type { ReviewList } from "./api";
import { focusAfter, heldRow } from "./review-list-logic";
import { lineOf, partOf, type GroupRow } from "./review-list-row";

/** A row, and the part of it that has the focus. */
export interface At {
  key: string;
  part: string;
}

export class RowsPlace {
  constructor(
    /** What scrolls. */
    private readonly body: HTMLElement,
    private readonly groups: HTMLElement,
    private readonly rows: ReadonlyMap<string, GroupRow>,
    /** Gives the focus to what is there in any case; `typing`: to what does nothing with the keys. */
    private readonly leave: (typing: boolean) => void,
  ) {}

  /** The element of a row, or a part of it, if it is in the page. */
  private element(key: string, part?: string): HTMLElement | null {
    let row: HTMLElement | null = null;
    for (const group of this.rows.values()) row ??= group.row(key);
    return row === null || part === undefined ? row : partOf(row, part);
  }

  focused(): At | null {
    const active = document.activeElement;
    if (!(active instanceof HTMLElement) || !this.groups.contains(active)) return null;
    const key = active.closest<HTMLElement>("[data-key]")?.dataset.key;
    return key === undefined ? null : { key, part: active.dataset.part ?? "" };
  }

  /** The row worked on, or the first in sight, is where it was once what this returns is called. */
  hold(working: string | null, now: ReadonlySet<string>): () => void {
    const { top, bottom } = this.body.getBoundingClientRect();
    const tops = new Map<string, number>();
    for (const row of this.groups.querySelectorAll<HTMLElement>("[data-key]")) {
      const box = lineOf(row).getBoundingClientRect();
      if (box.height > 0 && box.bottom > top && box.top < bottom) tops.set(row.dataset.key!, box.top);
    }
    const key = heldRow([...tops.keys()], working, now);
    return () => {
      const row = key === null ? null : this.element(key);
      // A chapter that is closed takes its days with it.
      if (!visible(row)) return;
      const by = lineOf(row).getBoundingClientRect().top - tops.get(key!)!;
      if (Math.abs(by) >= 1) this.body.scrollTop += by;
    };
  }

  /** The row that had the focus went, or the part of it. */
  keepFocus(before: ReviewList, after: ReviewList, { key, part }: At): void {
    const active = document.activeElement;
    if (active instanceof HTMLElement && this.groups.contains(active) && visible(active)) return;
    // Who goes on typing must not type into another chapter.
    const typing = part === "keywords" || part === "field";
    if (typing && this.element(key) === null) return this.leave(true);
    const { top, bottom } = this.body.getBoundingClientRect();
    for (const next of focusAfter(before, after, key)) {
      const row = this.element(next.key);
      if (!visible(row)) continue;
      const box = lineOf(row).getBoundingClientRect();
      if (next.inSight && (box.top < top || box.bottom > bottom)) continue;
      if (this.focus(next.key, part)) return;
    }
    this.leave(false);
  }

  /** The part of a row, or what of it can take the focus. */
  focus(key: string, part: string): boolean {
    // A title the core did not take is in its field, and a picture may be folded away.
    const names = [part, ...(part === "title" ? ["field"] : part.startsWith("photo ") ? ["photos"] : []), "more", "back", "fold"];
    const parts = names.map((name) => (name === "" ? null : this.element(key, name)));
    const target = parts.find((one) => visible(one));
    target?.focus({ preventScroll: true });
    // The next one may be just out of sight.
    target?.scrollIntoView({ block: "nearest" });
    return target !== undefined;
  }
}
