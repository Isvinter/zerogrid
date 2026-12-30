/**
 * The tiles of the photos of a tour, in the filmstrip and in the grid of the
 * tab "Fotos" alike: the picture, or what stands in its place, the label as the
 * name, and a mark on those of photo folders. A tile stays while its photo is
 * shown, so that no picture is loaded again and the focus stays where it is.
 */
import { libraryUrl } from "./api";
import { make } from "./gear-form";
import { t } from "./i18n";
import { FOLDER_MARK } from "./icons";
import type { TourPhoto } from "./tour-photos";

/** Whether the file of a photo is on this computer, as far as that is known. */
export const fileHere = (photo: TourPhoto): boolean => photo.file_state === "here";

/** The address of a photo; `thumb`: of its small picture. */
export const photoUrl = ({ id, folder }: TourPhoto, thumb = false): string => libraryUrl({ id, tour: !folder }, thumb);

/** What is said of a photo that cannot be shown: "Foto wird geholt …" and so on. */
export function awayText({ folder, file_state }: TourPhoto): string {
  if (folder) return t("photos.folder.missing");
  return t(`photos.file.${file_state === "here" ? "missing" : file_state}`);
}

/** What stands in place of a photo that cannot be shown. */
export function placeholder(photo: TourPhoto, tag: "span" | "div"): HTMLElement {
  const element = make(tag, "photo-pending", awayText(photo));
  element.dataset.fileState = photo.file_state === "here" ? "missing" : photo.file_state;
  return element;
}

/** The small picture of a photo, loaded once it comes into sight. */
export function smallPicture(photo: TourPhoto, label: string): HTMLImageElement {
  const picture = make("img");
  picture.loading = "lazy";
  picture.alt = label;
  picture.src = photoUrl(photo, true);
  return picture;
}

/** What the tiles are drawn with. */
export interface TilesShown {
  photos: readonly TourPhoto[];
  labels: ReadonlyMap<string, string>;
  /** The photo shown large. */
  current: string | null;
  /** Whether a photo is among those looked for. */
  fits(id: string): boolean;
}

interface Tile {
  photo: TourPhoto;
  label: string;
  el: HTMLButtonElement;
}

export class PhotoTiles {
  /** By photo and what is known of its file. */
  private tiles = new Map<string, Tile>();

  /** `el` holds the tiles and `last` behind them; `scroller` is what scrolls them, sideways if that is `el`. */
  constructor(
    private readonly el: HTMLElement,
    private readonly scroller: HTMLElement,
    private readonly last: HTMLButtonElement,
    private readonly open: (id: string) => void,
  ) {}

  show({ photos, labels, current, fits }: TilesShown): void {
    const tiles = new Map<string, Tile>();
    for (const photo of photos) {
      const key = `${photo.folder ? "f" : "t"}${photo.id} ${photo.file_state}`;
      const tile = this.tiles.get(key) ?? this.make(photo);
      tile.label = labels.get(photo.id) ?? "";
      tile.el.classList.toggle("selected", photo.id === current);
      tile.el.hidden = !fits(photo.id);
      name(tile);
      tiles.set(key, tile);
    }
    this.tiles = tiles;
    this.arrange([...tiles.values()].map(({ el }) => el));
  }

  /** Marks the photo shown large; `null`: none is. */
  select(id: string | null): void {
    for (const { photo, el } of this.tiles.values()) el.classList.toggle("selected", photo.id === id);
  }

  /** Leaves only these photos in sight, and returns how many. */
  filter(fits: (id: string) => boolean): number {
    let shown = 0;
    for (const { photo, el } of this.tiles.values()) {
      el.hidden = !fits(photo.id);
      if (!el.hidden) shown++;
    }
    return shown;
  }

  /** Pictures that could not be loaded may be there by now. Nothing of the try is seen until they are. */
  tryAgain(): void {
    for (const tile of this.tiles.values()) {
      const { photo, el } = tile;
      const away = el.querySelector(".photo-pending");
      if (!fileHere(photo) || away === null || el.querySelector("img") !== null) continue;
      const picture = smallPicture(photo, "");
      picture.className = "again";
      picture.addEventListener("load", () => {
        picture.className = "";
        away.replaceWith(picture);
        this.watch(tile, picture);
        name(tile);
      });
      picture.addEventListener("error", () => picture.remove());
      el.append(picture);
    }
  }

  private make(photo: TourPhoto): Tile {
    const el = make("button");
    const tile: Tile = { photo, label: "", el };
    el.type = "button";
    el.dataset.id = photo.id;
    if (fileHere(photo)) {
      const picture = smallPicture(photo, "");
      this.watch(tile, picture);
      el.append(picture);
      el.addEventListener("click", () => this.open(photo.id));
    } else {
      // Nothing to open: the photo view does not open for it.
      el.classList.add("pending");
      el.append(placeholder(photo, "span"));
    }
    if (photo.folder) {
      const mark = make("span", "photo-mark");
      mark.innerHTML = FOLDER_MARK;
      mark.title = t("photos.folder");
      el.append(mark);
    }
    return tile;
  }

  private watch(tile: Tile, picture: HTMLImageElement): void {
    picture.addEventListener("error", () => {
      picture.replaceWith(placeholder(tile.photo, "span"));
      name(tile);
    });
  }

  /** Puts these tiles there; those that stay are not touched. */
  private arrange(tiles: HTMLButtonElement[]): void {
    const { el } = this;
    const all = [...tiles, this.last];
    const focus = document.activeElement;
    const focused = focus instanceof HTMLElement && el.contains(focus) ? focus : null;
    const stay = new Set(all);
    this.keepPlace(tiles, () => {
      for (const child of [...el.children]) if (!stay.has(child as HTMLButtonElement)) child.remove();
      all.forEach((tile, i) => {
        if (el.children[i] !== tile) el.insertBefore(tile, el.children[i] ?? null);
      });
    });
    if (focused === null || document.activeElement === focused) return;
    // It was moved, or its photo got another tile.
    all.find((tile) => tile.dataset.id === focused.dataset.id)?.focus({ preventScroll: true });
  }

  /**
   * What comes or goes before the tiles in sight does not move them, if somebody
   * scrolled there: the one with the focus or of the photo shown large stays in
   * its place, else the first one. In a row that one does even at the begin,
   * where new ones are to be seen otherwise.
   */
  private keepPlace(tiles: HTMLButtonElement[], change: () => void): void {
    const { el, scroller } = this;
    const sideways = scroller === el;
    const box = scroller.getBoundingClientRect();
    const begin = (tile: HTMLElement) => (sideways ? tile.getBoundingClientRect().left : tile.getBoundingClientRect().top);
    const inSight = tiles.filter((tile) => {
      if (tile.parentElement !== el || tile.getClientRects().length === 0) return false;
      const { left, right, top, bottom } = tile.getBoundingClientRect();
      return sideways ? right > box.left && left < box.right : bottom > box.top && top < box.bottom;
    });
    const scrolled = (sideways ? scroller.scrollLeft : scroller.scrollTop) > 0;
    const own = inSight.find((tile) => tile === document.activeElement || tile.classList.contains("selected"));
    // Above the grid stands the rest of the tour, which would go out of sight.
    const held = scrolled ? (own ?? inSight[0]) : sideways ? own : undefined;
    const before = held && begin(held);
    change();
    if (held === undefined || before === undefined || held.getClientRects().length === 0) return;
    const by = begin(held) - before;
    if (sideways) scroller.scrollLeft += by;
    else scroller.scrollTop += by;
  }
}

/** One name for a tile, for the pointer and for screen readers: its label, that it is of a folder, and that it cannot be shown. */
function name({ photo, label, el }: Tile): void {
  const away = el.querySelector(".photo-pending") !== null;
  const text = [label, photo.folder ? t("photos.folder") : "", away ? awayText(photo) : ""].filter((part) => part).join(" · ");
  if (el.title === text) return;
  el.title = text;
  el.setAttribute("aria-label", text);
  const picture = el.querySelector("img");
  if (picture) picture.alt = label;
}
