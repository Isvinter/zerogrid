/** The photos to choose from for a place of a page: those of the lists the core offers for the page, or what is looked for. */
import { library, libraryUrl, photoFolders, pictureUrl, type LibraryQuery } from "./api";
import type { One } from "./creative-list";
import { folderName } from "./folders-logic";
import { button, make } from "./gear-form";
import { currentLocale, t } from "./i18n";
import { foundLine, isNarrowed, keyOf, LibraryFinds, photoName, speakWith } from "./library-logic";
import { LibraryPeriod } from "./library-period";
import { markOf, monthShort, takenName, takenText, tileName, tilesOf, type Tile } from "./page-edit-logic";
import type { Offer, Paged, PageKind } from "./page-kind";
import { say } from "./people-cards";
import { PhotoSearch } from "./photo-search";
import { looksFor, shownHits } from "./photo-search-logic";

speakWith(t, currentLocale);

/** So many photos of a list at first, and more with each press of "Mehr zeigen". */
const STEP = 240;
/** Finds none, but tells of which years there are photos. */
const ONLY_YEARS: LibraryQuery = { text: "", shows: null, source: "all", years: [1, 1], month: null, person: null };

export interface PagePhotosHost<M> {
  offer(id: string, made: M, at: number): Promise<Offer>;
  chosen(photo: string): void;
  showError(e: unknown): void;
}

/** A photo as its tile shows it. */
interface Offered {
  /** Names the tile within its list. */
  key: string;
  photo: string;
  url: string;
  time: string;
  name: string;
}

/** Whose place the photos are for. */
interface Place<M> {
  id: string;
  made: M;
  at: number;
  /** The key of the chosen place. */
  key: string;
}

/** A heading, its photos, and "Mehr zeigen" if there are too many. */
class PhotoList {
  readonly el = make("div", "calendar-photos");
  private readonly head = make("h4", "zg-group-title");
  private readonly line = make("p", "gear-note");
  private readonly tiles = make("div", "photo-grid book-tiles");
  private readonly more = button("", t("labels.more"));
  private readonly known = new Map<string, HTMLButtonElement>();
  private limit = STEP;
  private photos: Offered[] = [];
  private mark: (photo: string) => { short: string; long: string } | null = () => null;

  constructor(private readonly choose: (photo: string) => void) {
    this.more.removeAttribute("id");
    this.more.addEventListener("click", () => {
      const next = this.limit;
      this.limit += STEP;
      this.render();
      // It stays under the finger, unless all are there.
      if (this.more.hidden) (this.tiles.children[next] as HTMLElement | undefined)?.focus({ preventScroll: true });
    });
    this.el.append(this.head, this.line, this.tiles, this.more);
  }

  /** `fresh`: others than before, not only some more or fewer. */
  show(head: string, line: string, photos: Offered[], mark: PhotoList["mark"], fresh: boolean): void {
    say(this.head, head);
    say(this.line, line);
    if (fresh) this.clear();
    this.photos = photos;
    this.mark = mark;
    this.render();
  }

  clear(): void {
    this.limit = STEP;
    this.known.clear();
    this.photos = [];
    this.tiles.replaceChildren();
  }

  private render(): void {
    const { hits, more } = shownHits(this.photos, this.limit);
    this.more.hidden = !more;
    const tiles = hits.map((photo) => this.tile(photo));
    if (tiles.length === this.tiles.children.length && tiles.every((tile, i) => tile === this.tiles.children[i])) return;
    const focused = document.activeElement;
    const inside = this.tiles.contains(focused);
    this.tiles.replaceChildren(...tiles);
    if (inside && focused instanceof HTMLElement && this.tiles.contains(focused)) focused.focus({ preventScroll: true });
  }

  /** The tile of a photo stays the same, so that its picture is not loaded again. */
  private tile({ key, photo, url, time, name }: Offered): HTMLButtonElement {
    let tile = this.known.get(key);
    if (tile === undefined) {
      const made = button("", "");
      made.removeAttribute("id");
      made.dataset.photo = photo;
      const picture = make("img");
      picture.loading = "lazy";
      picture.decoding = "async";
      picture.alt = "";
      picture.addEventListener("error", () => {
        picture.replaceWith(make("span", "book-tile-missing", t("calendars.photo.missing")));
        made.setAttribute("aria-label", tileName(name, this.mark(photo), true));
      });
      picture.src = url;
      made.append(picture, make("span", "book-tile-time", time), make("span", "book-tile-used"));
      made.addEventListener("click", () => this.choose(photo));
      this.known.set(key, made);
      tile = made;
    }
    const mark = this.mark(photo);
    say(tile.querySelector<HTMLElement>(".book-tile-used")!, mark?.short ?? "");
    tile.setAttribute("aria-pressed", String(mark?.long === ""));
    tile.setAttribute("aria-label", tileName(name, mark, tile.querySelector(".book-tile-missing") !== null));
    return tile;
  }
}

export class PagePhotos<M extends Paged> {
  readonly el = make("div", "book-panel");
  private readonly search: PhotoSearch;
  private readonly period: LibraryPeriod;
  private readonly note = make("p", "gear-note");
  private readonly away = make("p", "gear-note");
  /** Those the core offers, as `PageKind.lists` has them. */
  private readonly lists: readonly { list: PhotoList; of: PageKind<M, unknown, string>["lists"][number] }[];
  private readonly found: PhotoList;
  private readonly finds = new LibraryFinds(library.find);
  private place: Place<M> | null = null;
  private tiles: Tile[] = [];
  private offer: Offer | null = null;
  /** The names of the folders that are not connected; empty: not known. */
  private awayNames: string[] = [];
  /** Drops candidates that arrive after a newer question. */
  private asked = 0;
  /** Drops the years that arrive after it was closed. */
  private opened = 0;

  constructor(
    one: One,
    private readonly kind: Pick<PageKind<M, unknown, string>, "lists" | "noOther" | "standsOn" | "words">,
    private readonly host: PagePhotosHost<M>,
  ) {
    const id = `${one}-photos`;
    this.search = new PhotoSearch({ changed: () => void this.find() });
    this.period = new LibraryPeriod(id, () => void this.find());
    const named = (name: string) => {
      const list = new PhotoList((photo) => host.chosen(photo));
      // Not `${id}-month`: that is the month in the period.
      list.el.id = `${id}-list-${name}`;
      return list;
    };
    this.lists = kind.lists.map((of) => ({ list: named(of.group), of }));
    this.found = named("found");
    this.note.id = `${id}-note`;
    this.note.setAttribute("role", "status");
    this.el.id = id;
    this.el.append(this.search.el, this.period.el, this.note, this.found.el, ...this.lists.map(({ list }) => list.el), this.away);
    this.el.hidden = true;
  }

  get isOpen(): boolean {
    return this.place !== null;
  }

  /** The place has another key as soon as another photo is in it; `other`: it is another place. */
  show(place: Place<M>, other: boolean): void {
    if (other) this.close();
    const before = this.place;
    this.place = place;
    this.el.hidden = false;
    if (before === null) {
      say(this.note, t("calendars.photo.loading"));
      void this.loadYears();
    }
    this.render();
    // Which ones are spare may be another matter after any change.
    if (before?.made !== place.made) void this.load(place);
  }

  close(): void {
    this.asked++;
    this.opened++;
    this.place = this.offer = null;
    this.tiles = [];
    this.awayNames = [];
    this.search.reset();
    this.period.reset();
    this.period.offer(null);
    this.finds.reset();
    for (const list of [...this.lists.map(({ list: one }) => one), this.found]) list.clear();
    // Nor the names of the folders, for the next account.
    say(this.note, "");
    say(this.away, "");
    this.el.hidden = true;
  }

  private async load({ id, made, at }: Place<M>): Promise<void> {
    const asked = ++this.asked;
    try {
      const offer = await this.host.offer(id, made, at);
      if (asked !== this.asked) return;
      this.tiles = tilesOf(offer.lists, this.tiles);
      this.offer = offer;
      this.render();
      if (offer.away.length === 0) return;
      const folders = await photoFolders.list();
      if (asked !== this.asked) return;
      this.awayNames = folders.filter(({ id }) => offer.away.includes(id)).map(({ path }) => folderName(path));
      this.render();
    } catch (e) {
      if (asked !== this.asked) return;
      if (this.offer === null) say(this.note, t("calendars.photo.unread"));
      this.host.showError(e);
    }
  }

  private async loadYears(): Promise<void> {
    const { opened } = this;
    // If they cannot be read, a search says so, and the next one brings them.
    const found = await library.find(ONLY_YEARS).catch(() => null);
    if (found !== null && opened === this.opened) this.period.offer(found.years);
  }

  /** Words, a kind or a period, or any of them together. */
  private async find(): Promise<void> {
    const query: LibraryQuery = { ...this.search.query(), source: "all", ...this.period.chosen(), person: null };
    if (!looksFor(query) && !isNarrowed(query)) {
      this.finds.reset();
      this.found.clear();
      this.render();
      return;
    }
    const answer = await this.finds.ask(query);
    if (answer === null || this.place === null) return;
    if (this.finds.found !== null) this.period.offer(this.finds.found.years);
    this.render(answer.fresh);
  }

  private render(fresh = false): void {
    const { place, offer, finds } = this;
    if (place === null) return;
    const { made, at, key } = place;
    const looks = finds.query !== null;
    const mark = (photo: string) => markOf(this.kind, made, photo, at, key);
    this.renderFound(looks, mark, fresh);
    for (const { list, of } of this.lists) {
      const photos = this.tiles.filter(({ group }) => group === of.group).map(offered);
      list.el.hidden = looks || photos.length === 0;
      if (!looks) list.show(of.head(made, at), "", photos, mark, false);
    }
    if (offer === null) return;
    const others = this.tiles.some(({ photo }) => mark(photo)?.long !== "");
    const swaps = (looks ? this.foundPhotos() : this.tiles).some(({ photo }) => (mark(photo)?.long ?? "") !== "");
    const none = !looks && !others && offer.unread === null;
    say(this.note, none ? this.kind.noOther(made, at) : swaps ? t(this.kind.words.swap) : "");
    const lines = offer.unread === null || looks ? [] : [t("calendars.photo.unread")];
    if (offer.away.length > 0) {
      const names = this.awayNames.join(", ");
      lines.push(names === "" ? t("calendars.photo.away.unnamed") : t("calendars.photo.away", { names }));
    }
    say(this.away, lines.join(" "));
  }

  private foundPhotos(): Offered[] {
    return (this.finds.found?.months ?? []).flatMap(({ month, photos }) =>
      photos.map((hit, i) => ({
        key: keyOf(hit),
        photo: hit.id,
        url: libraryUrl(hit, true),
        time: monthShort(month),
        name: photoName(month, i, photos.length),
      })),
    );
  }

  private renderFound(looks: boolean, mark: PhotoList["mark"], fresh: boolean): void {
    this.found.el.hidden = !looks;
    if (!looks) return;
    const { found, failed, query } = this.finds;
    const photos = this.foundPhotos();
    // Without words all of the period are there, labelled or not.
    const words = query !== null && looksFor(query);
    const period = query !== null && isNarrowed(query);
    const line =
      failed !== null || found === null
        ? t("calendars.photo.search.failed")
        : foundLine({ looks: words, found: photos.length, total: found.total, unlabelled: words ? found.unlabelled : 0, away: 0 });
    this.found.show(t(period ? "calendars.photo.found.period" : "calendars.photo.found"), line, photos, mark, fresh);
  }
}

const offered = ({ photo, taken, picture }: Tile): Offered => ({
  key: photo,
  photo,
  url: pictureUrl(picture),
  time: takenText(taken),
  name: takenName(taken),
});
