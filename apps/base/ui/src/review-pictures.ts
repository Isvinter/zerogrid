/**
 * The small pictures of an unfolded day in the list of a review, below its line.
 * They load when they come into sight, as a day can have hundreds. For Tab they are
 * one stop; the keys move within them, and take one out of the book or in again.
 */
import { libraryUrl, type DayPhoto, type ReviewDay } from "./api";
import { make } from "./gear-form";
import { t } from "./i18n";
import { ICONS_OF_PHOTO } from "./icons";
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

/** What is done with a small picture. */
export interface PictureHost {
  open(photo: DayPhoto): void;
  /** `on`: it may be in the book from now on. */
  take(photo: DayPhoto, on: boolean): void;
}

/** What the button does that takes a photo out, or in again. */
export const takeText = (isOut: boolean): string => t(isOut ? "reviews.list.photo.in" : "reviews.list.photo.out");

/** Only this, and only once: a key that is held down would take the next ones as well. */
export const isTakeKey = (e: KeyboardEvent): boolean => e.key === "Delete" && !e.repeat && !(e.altKey || e.ctrlKey || e.metaKey || e.shiftKey);

/** A small picture, and the button at its corner. */
class Picture {
  readonly el = make("span", "review-picture");
  readonly tile = make("button", "library-tile");
  /** Out of the way of Tab: the picture itself hears the key. */
  private readonly corner = make("button", "icon review-picture-take");
  /** What it is called among those of its day. */
  name = "";
  private isOut = false;

  constructor(
    readonly photo: DayPhoto,
    private readonly host: PictureHost,
  ) {
    const { tile, corner } = this;
    tile.type = corner.type = "button";
    tile.tabIndex = corner.tabIndex = -1;
    tile.dataset.part = pictureOf(photo);
    tile.dataset.url = libraryUrl(photo, true);
    tile.setAttribute("aria-keyshortcuts", "Delete");
    tile.addEventListener("click", () => host.open(photo));
    corner.addEventListener("click", () => {
      tile.focus({ preventScroll: true });
      this.take();
    });
    loadTile(tile, true);
    this.el.append(tile, corner);
  }

  /** Takes it out, or in again. */
  take(): void {
    this.host.take(this.photo, this.isOut);
  }

  draw(isOut: boolean): void {
    const label = isOut ? t("reviews.list.photo.named_out", { photo: this.name }) : this.name;
    if (this.tile.getAttribute("aria-label") === label) return;
    this.isOut = isOut;
    this.el.toggleAttribute("data-out", isOut);
    this.tile.setAttribute("aria-label", label);
    this.corner.setAttribute("aria-label", `${takeText(isOut)}: ${this.name}`);
    this.corner.title = t("reviews.list.photo.hint", { what: takeText(isOut) });
    this.corner.innerHTML = isOut ? ICONS_OF_PHOTO.in : ICONS_OF_PHOTO.out;
  }
}

export class DayPictures {
  readonly el = make("div", "review-pictures");
  private pictures = new Map<string, Picture>();
  /** What is drawn; `null`: the places of those to come. */
  private shown: readonly DayPhoto[] | null = null;
  /** The one Tab leads to. */
  private stop: HTMLButtonElement | undefined;

  constructor(private readonly host: PictureHost) {
    this.el.setAttribute("role", "group");
    // Else the key that closes the photo in large opens it again.
    pressOnce(this.el);
    this.el.addEventListener("keydown", (e) => this.key(e));
    this.el.addEventListener("focusin", (e) => {
      const into = [...this.pictures.values()].find(({ el }) => el.contains(e.target as HTMLElement));
      this.markStop(into?.tile);
    });
  }

  /** `day`: so many are to come while there are none yet, and some of them may not be in the book. */
  show({ photos }: Unfolded, day: ReviewDay, label: string): void {
    if (this.el.getAttribute("aria-label") !== label) this.el.setAttribute("aria-label", label);
    this.el.setAttribute("aria-busy", String(photos === null));
    if (photos === null) {
      if (this.el.childElementCount !== day.photos) this.el.replaceChildren(...Array.from({ length: day.photos }, () => make("span", "library-tile")));
      return;
    }
    if (photos !== this.shown) this.place(photos);
    const out = new Set(day.photos_without);
    for (const picture of this.pictures.values()) picture.draw(out.has(picture.photo.id));
  }

  private place(photos: readonly DayPhoto[]): void {
    this.shown = photos;
    const pictures = new Map(photos.map((photo) => [keyOf(photo), this.pictures.get(keyOf(photo)) ?? new Picture(photo, this.host)]));
    this.pictures = pictures;
    for (const photo of photos) pictures.get(keyOf(photo))!.name = pictureName(photo, photos);
    placeRows(this.el, [...pictures.values()].map(({ el }) => el), document.activeElement);
    this.markStop(this.stop && this.el.contains(this.stop) ? this.stop : pictures.values().next().value?.tile);
  }

  private markStop(tile: HTMLButtonElement | undefined): void {
    if (this.stop) this.stop.tabIndex = -1;
    this.stop = tile;
    if (tile) tile.tabIndex = 0;
  }

  private key(e: KeyboardEvent): void {
    if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const pictures = [...this.pictures.values()];
    const at = pictures.findIndex(({ tile }) => tile === document.activeElement);
    if (at >= 0 && isTakeKey(e)) {
      e.preventDefault();
      pictures[at]!.take();
      return;
    }
    const places = pictures.map(({ el }) => el);
    const next = at < 0 ? undefined : tileAfter(places, at, e.key);
    if (next === undefined) return;
    e.preventDefault();
    if (next !== null) pictures[places.indexOf(next)]!.tile.focus();
  }
}
