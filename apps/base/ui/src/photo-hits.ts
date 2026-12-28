/** The photos of all tours a search found: tiles with the name of the tour and the day, the first 60 and more on request. */
import { mediaUrl, type FoundPhoto } from "./api";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import { HITS_STEP, shownHits } from "./photo-search-logic";

export interface PhotoHitsHost {
  /** The name of its tour, and the day. */
  describe(hit: FoundPhoto): { name: string; day: string };
  open(hit: FoundPhoto): void;
}

export class PhotoHits {
  private readonly grid = make("div", "photo-grid");
  private readonly more = button("photo-hits-more", t("labels.more"));
  private found: FoundPhoto[] = [];
  private limit = HITS_STEP;
  /** A tile stays the same while it is shown, so that its picture is not loaded again. */
  private tiles = new Map<string, HTMLButtonElement>();

  constructor(
    readonly el: HTMLElement,
    private readonly host: PhotoHitsHost,
  ) {
    this.more.addEventListener("click", () => {
      const next = this.limit;
      this.limit += HITS_STEP;
      this.render();
      (this.grid.children[next] as HTMLElement | undefined)?.focus({ preventScroll: true });
    });
    el.append(this.grid, this.more);
  }

  /** `fresh`: something else is looked for, so it begins with the first ones again. */
  show(found: FoundPhoto[], fresh: boolean): void {
    this.found = found;
    if (fresh) this.limit = HITS_STEP;
    this.render();
  }

  private render(): void {
    const { hits, more } = shownHits(this.found, this.limit);
    const tiles = new Map(hits.map((hit) => [hit.media, this.tiles.get(hit.media) ?? this.tile(hit)]));
    for (const hit of hits) this.fill(tiles.get(hit.media)!, hit);
    this.tiles = tiles;
    this.more.hidden = !more;
    const now = [...tiles.values()];
    if (now.length === this.grid.children.length && now.every((tile, i) => tile === this.grid.children[i])) return;
    const focused = document.activeElement;
    const inside = focused instanceof HTMLElement && this.grid.contains(focused);
    this.grid.replaceChildren(...now);
    if (inside && this.grid.contains(focused)) focused.focus({ preventScroll: true });
  }

  private tile(hit: FoundPhoto): HTMLButtonElement {
    const tile = make("button", "photo-hit");
    tile.type = "button";
    tile.dataset.photo = hit.media;
    const picture = make("img");
    picture.loading = "lazy";
    picture.decoding = "async";
    picture.alt = "";
    picture.addEventListener("error", () => picture.replaceWith(make("span", "photo-pending", t("photos.file.missing"))));
    picture.src = mediaUrl(hit.media, true);
    tile.append(picture, make("span", "photo-hit-tour"), make("span", "photo-hit-day"));
    tile.addEventListener("click", () => this.host.open(hit));
    return tile;
  }

  /** What can change while the tile is shown: the name of the tour, and a file that arrives. */
  private fill(tile: HTMLButtonElement, hit: FoundPhoto): void {
    const { name, day } = this.host.describe(hit);
    const [picture, tour, date] = tile.children as unknown as [HTMLElement, HTMLElement, HTMLElement];
    if (tour.textContent !== name) tour.textContent = tile.title = name;
    if (date.textContent !== day) date.textContent = day;
    if (picture instanceof HTMLImageElement || picture.dataset.again) return;
    // Loaded out of sight, so that a file still missing does not flicker.
    picture.dataset.again = "1";
    const again = make("img");
    again.alt = "";
    again.addEventListener("load", () => picture.replaceWith(again));
    again.addEventListener("error", () => delete picture.dataset.again);
    again.src = mediaUrl(hit.media, true);
  }
}
