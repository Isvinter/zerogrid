/**
 * The list of the area "Kreativ": photo books and photo calendars together, the
 * newest first. It also knows which one is being made: there is only one at a
 * time, so nothing else can begin meanwhile.
 */
import { newestFirst } from "./calendar-logic";
import { t } from "./i18n";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** Books or calendars, as the list needs them. */
export interface Listed {
  readonly one: "book" | "calendar";
  readonly many: "books" | "calendars";
  /** Those there are; `null`: not read yet. */
  listed(): { id: string; created_ms: number | null }[] | null;
  /** The row of one of them; `data-book` or `data-calendar` has its id. */
  rowOf(id: string): HTMLLIElement;
  /** One of them is being made. */
  isMaking(): boolean;
}

export class CreativeList {
  private readonly kinds: Listed[] = [];

  /** `making`: what is being made now, or nothing any more. */
  constructor(private readonly making: (what: Listed | null) => void) {}

  add(kind: Listed): void {
    this.kinds.push(kind);
  }

  /** What is being made. */
  made(): Listed | null {
    return this.kinds.find((kind) => kind.isMaking()) ?? null;
  }

  /** Why nothing new can begin; empty: it can. */
  whyBusy(): string {
    const made = this.made();
    return made === null ? "" : t(`${made.many}.busy`);
  }

  /** Something began to be made, or ended. */
  madeChanged(): void {
    const why = this.whyBusy();
    for (const { many } of this.kinds) {
      const begin = $<HTMLButtonElement>(`${many}-new`);
      begin.disabled = why !== "";
      begin.title = why;
    }
    $("creative-busy").textContent = why;
    $("creative-busy").hidden = why === "";
    this.making(this.made());
  }

  render(): void {
    const focused = document.activeElement;
    const row = focused?.closest<HTMLElement>("#books-list > li");
    const lists = this.kinds.map((kind) => (kind.listed() ?? []).map(({ id, created_ms }) => ({ kind, id, created_ms })));
    const works = newestFirst(lists.flat());
    $("books-empty").hidden = works.length > 0 || this.kinds.some((kind) => kind.listed() === null);
    $("books-list").replaceChildren(...works.map(({ kind, id }) => kind.rowOf(id)));
    if (!focused || !row) return;
    const one = row.dataset.book === undefined ? "calendar" : "book";
    // "Fortsetzen" and "Abbrechen" go with what they did: then the row itself.
    const again = document.getElementById(focused.id) ?? document.getElementById(`${one}-row-${row.dataset[one]}`) ?? $(`${one}s-new`);
    again.focus({ preventScroll: true });
  }
}
