/** What the self-tests of the calendar and the review share: the page in sight with its places, and the photos to choose from. */
import { click } from "./books-selftest";
import { pressKey, until, untilCore } from "./diagnostics";
import { $, all } from "./messages-selftest-tools";
import { placesOn } from "./page-edit-logic";
import type { Paged, PageKind } from "./page-kind";

/** Drawing a page takes a second or two in a debug build. */
export const SHOWN_MS = 30_000;

export const shown = (el: Element | null) => (el?.getClientRects().length ?? 0) > 0;

/** What is in sight of the one or the other. */
export function sightOf(one: "calendar" | "review") {
  const image = () => document.querySelector<HTMLImageElement>(`#${one}-stage .book-page > img`);
  const said = () => $(`${one}-said`).textContent!;
  return {
    image,
    /** The page whose picture is in sight. */
    at: () => Number(image()?.dataset.part ?? -1),
    /** The places in sight, all or of one kind. */
    spots: (kind = "") => all(`#${one}-stage .book-spot`).filter((spot) => spot.dataset.place!.startsWith(kind)),
    chosen: () => document.querySelector<HTMLElement>(`#${one}-stage .book-spot[aria-pressed="true"]`)?.dataset.place ?? null,
    tiles: (list: string) => all(`#${one}-photos-list-${list} button[data-photo]`).filter(shown),
    said,
    /** What came of a change is told as an error. */
    isTold: (words: string) => said().includes(words) && $(`${one}-said`).className === "book-said",
  };
}

interface Work<M> {
  made: M | null;
  undo: boolean;
}

/** A finished one whose pages are in sight. */
export class PagesInSight<M extends Paged, O extends Work<M>> {
  private readonly sight: ReturnType<typeof sightOf>;

  constructor(
    readonly id: string,
    private readonly one: "calendar" | "review",
    private readonly kind: PageKind<M, unknown, string>,
    private readonly read: (id: string) => Promise<O>,
  ) {
    this.sight = sightOf(one);
  }

  open(): Promise<O> {
    return this.read(this.id);
  }

  async made(): Promise<M> {
    return (await this.open()).made!;
  }

  async page(at: number): Promise<M["pages"][number]> {
    return (await this.made()).pages[at]!;
  }

  /** All of it, to be compared. */
  async state(): Promise<string> {
    return JSON.stringify(await this.made());
  }

  /** The page in sight is the one the core has, with its places; without `wanted` whichever it is by then. */
  async drawn(wanted?: number): Promise<void> {
    const { at, spots, image } = this.sight;
    await untilCore(
      "the page as it is now",
      async () => {
        const made = await this.made();
        const page = wanted ?? at();
        if (page < 0) return false;
        const keys = placesOn(this.kind, made, page).map(({ key }) => key);
        const there = spots().map((spot) => spot.dataset.place!);
        const key = encodeURIComponent(made.pages[page]?.key ?? "none");
        return at() === page && image()!.src.includes(`k=${key}&`) && keys.join() === there.join();
      },
      SHOWN_MS,
    );
  }

  /** Leafs to a page with the arrows beside it. */
  async go(page: number): Promise<void> {
    const { at, chosen } = this.sight;
    if (chosen() !== null) pressKey("Escape");
    for (let now = at(); now !== page; now = at()) {
      const next = now < page ? now + 1 : now - 1;
      click($(`${this.one}-${now < page ? "next" : "prev"}`));
      await until("the next page", () => at() === next, SHOWN_MS);
    }
    await this.drawn(page);
  }

  /** Presses something that changes it, and waits until the page in sight shows it. */
  async change(press: () => void): Promise<M> {
    const before = await this.state();
    press();
    await untilCore("the change", async () => (await this.state()) !== before, SHOWN_MS);
    await this.drawn();
    return this.made();
  }

  /** Takes the last change back. It may lead to another page, and is told once it is there. */
  async undo(press: () => void = () => click($(`${this.one}-undo`))): Promise<M> {
    press();
    await until("what was taken back", () => this.sight.said() !== "", SHOWN_MS);
    await this.drawn();
    return this.made();
  }

  /** Takes so many changes back; whether it is then as it was. */
  async back(state: string, steps: number): Promise<boolean> {
    for (let i = 0; i < steps; i++) await this.undo();
    return (await this.state()) === state;
  }

  /** Chooses the photo in a field with the mouse. */
  async choosePhoto(page: number, field: number): Promise<string> {
    const { photo } = (await this.page(page)).fields[field]!;
    const spot = this.sight.spots(`photo:${photo}`)[0]!;
    if (this.sight.chosen() !== spot.dataset.place) click(spot);
    await until("the chosen photo", () => this.sight.chosen() === spot.dataset.place && shown($(`${this.one}-photo-other`)));
    return photo!;
  }

  /** Shows the photos to choose from. */
  async showPhotos(): Promise<void> {
    const other = $(`${this.one}-photo-other`);
    if (other.getAttribute("aria-expanded") !== "true") click(other);
    await until("photos to choose", () => this.sight.tiles("kept").length > 0);
  }
}
