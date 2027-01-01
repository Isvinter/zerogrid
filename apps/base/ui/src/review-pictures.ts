/**
 * The small pictures of an unfolded day in the list of a review, below its line.
 * They load when they come into sight, as a day can have hundreds. For Tab they are
 * one stop; the keys move within them.
 */
import { libraryUrl, type DayPhoto } from "./api";
import { make } from "./gear-form";
import { t } from "./i18n";
import { dateLine, keyOf } from "./library-logic";
import { loadTile } from "./library-tile";
import { pressOnce } from "./people-cards";
import type { Unfolded } from "./review-day-photos";
import { placeRows } from "./review-list-logic";
import { tileAfter } from "./tile-keys";

/** The part of its row a picture is: so it is found again in another one. */
export const pictureOf = (photo: DayPhoto): string => `photo ${keyOf(photo)}`;

/** Which of `photos` it is. */
export function pictureAt(photo: DayPhoto, photos: readonly DayPhoto[]): string {
  const at = photos.findIndex((other) => keyOf(other) === keyOf(photo));
  return t("reviews.list.photo.at", { n: at + 1, all: photos.length });
}

/** What a screen reader says of one of `photos`. */
export const pictureName = (photo: DayPhoto, photos: readonly DayPhoto[]): string =>
  t("reviews.list.photo", { at: pictureAt(photo, photos), taken: dateLine(photo) });

export class DayPictures {
  readonly el = make("div", "review-pictures");
  private tiles = new Map<string, HTMLButtonElement>();
  /** What is drawn; `null`: the places of those to come. */
  private shown: readonly DayPhoto[] | null = null;
  /** The one Tab leads to. */
  private stop: HTMLButtonElement | undefined;

  constructor(private readonly open: (photo: DayPhoto) => void) {
    this.el.setAttribute("role", "group");
    // Else the key that closes the photo in large opens it again.
    pressOnce(this.el);
    this.el.addEventListener("keydown", (e) => this.key(e));
    this.el.addEventListener("focusin", (e) => this.markStop(e.target as HTMLButtonElement));
  }

  /** `count`: so many are to come while there are none yet. */
  show({ photos }: Unfolded, count: number, label: string): void {
    if (this.el.getAttribute("aria-label") !== label) this.el.setAttribute("aria-label", label);
    this.el.setAttribute("aria-busy", String(photos === null));
    if (photos === null) {
      if (this.el.childElementCount !== count) this.el.replaceChildren(...Array.from({ length: count }, () => make("span", "library-tile")));
      return;
    }
    if (photos === this.shown) return;
    this.shown = photos;
    const tiles = new Map(photos.map((photo) => [keyOf(photo), this.tiles.get(keyOf(photo)) ?? this.tile(photo)]));
    this.tiles = tiles;
    for (const photo of photos) tiles.get(keyOf(photo))!.setAttribute("aria-label", pictureName(photo, photos));
    placeRows(this.el, [...tiles.values()], document.activeElement);
    this.markStop(this.stop?.parentElement === this.el ? this.stop : tiles.values().next().value);
  }

  private tile(photo: DayPhoto): HTMLButtonElement {
    const tile = make("button", "library-tile");
    tile.type = "button";
    tile.tabIndex = -1;
    tile.dataset.part = pictureOf(photo);
    tile.dataset.url = libraryUrl(photo, true);
    tile.addEventListener("click", () => this.open(photo));
    loadTile(tile, true);
    return tile;
  }

  private markStop(tile: HTMLButtonElement | undefined): void {
    if (this.stop) this.stop.tabIndex = -1;
    this.stop = tile;
    if (tile) tile.tabIndex = 0;
  }

  private key(e: KeyboardEvent): void {
    if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const tiles = [...this.tiles.values()];
    const at = tiles.indexOf(document.activeElement as HTMLButtonElement);
    const next = at < 0 ? undefined : tileAfter(tiles, at, e.key);
    if (next === undefined) return;
    e.preventDefault();
    next?.focus();
  }
}
