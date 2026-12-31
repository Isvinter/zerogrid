/** A chosen photo of a book in the side bar: another one, leaving it out, moving it within its place. */
import { bookPhotoUrl, books, mediaUrl, people, photoSearch, type BookCandidate, type BookCandidates, type BookEdit, type OpenBook } from "./api";
import { cropNote, goneLine, photoName, photoPlace, photoTime, tileLabels, tilesOf, type Place } from "./book-edit-logic";
import type { BookSpots } from "./book-spots";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import type { LabelRun } from "./photo-run";
import { PhotoFinder } from "./photo-search";
import { looksFor, type Query } from "./photo-search-logic";

export interface BookPhotoHost {
  spots: BookSpots;
  /** Resolves to whether it was stored; `follow`: what is chosen afterwards. */
  send(edit: BookEdit, follow?: Place): Promise<boolean>;
  /** No place is chosen any more. */
  leave(): void;
  showError(e: unknown): void;
  labels: LabelRun;
  /** "Einstellungen → Kreativ". */
  openSettings(): void;
}

/** What can take the place of the chosen photo. */
interface Offer {
  book: string;
  cover: boolean;
  candidates: BookCandidates;
}

export type PhotoPlace = Extract<Place, { photo: string }>;

export class BookPhotoPanel {
  readonly el = make("div", "book-panel");
  /** The photos to choose from; they stand below everything else, as there can be many. */
  readonly choice = make("div", "book-panel");
  private readonly other = button("book-photo-other", t("books.photo.other"));
  private readonly crop = button("book-photo-crop", t("books.photo.crop"));
  private readonly out = button("book-photo-out", t("books.photo.leave_out"));
  private readonly cropNote = make("p", "gear-note");
  private readonly note = make("p", "gear-note");
  private readonly gone = make("p", "gear-note");
  private readonly tiles = make("div", "photo-grid book-tiles");
  private readonly finder: PhotoFinder;
  private offer: Offer | null = null;
  private labels: ReturnType<typeof tileLabels> = null;
  /** What the search found, and with what; `null`: nothing is looked for. */
  private hits: ReadonlySet<string> | null = null;
  private query: Query = { text: "", shows: null };
  /** Drops what an older search found. */
  private finds = 0;
  private readonly known = new Map<string, HTMLButtonElement>();
  private shown: { book: OpenBook; at: number; place: PhotoPlace } | null = null;
  private open = false;
  /** Drops candidates that arrive after a newer question. */
  private asked = 0;
  private replacing = false;

  constructor(private readonly host: BookPhotoHost) {
    this.other.setAttribute("aria-expanded", "false");
    this.other.addEventListener("click", () => this.toggle());
    this.cropNote.id = "book-photo-crop-note";
    this.crop.setAttribute("aria-describedby", this.cropNote.id);
    this.crop.setAttribute("aria-pressed", "false");
    this.crop.addEventListener("click", () => {
      if (this.host.spots.isMoving()) this.host.spots.stopMoving();
      else if (this.shown) this.host.spots.startMoving(this.shown.place.key);
      this.renderCrop();
    });
    this.out.addEventListener("click", () => {
      if (this.shown === null) return;
      const { at, place } = this.shown;
      void this.host.send({ LeaveOut: { spread: at - 1, photo: place.photo, out: true } });
      this.host.leave();
    });
    this.note.setAttribute("role", "status");
    const actions = make("div", "gear-actions");
    actions.append(this.other, this.crop, this.out);
    this.el.append(actions, this.cropNote);
    this.finder = new PhotoFinder("book-labels", () => this.tiles, host.labels, {
      changed: () => void this.find(),
      tours: () => this.shown?.book.order.tours ?? [],
      openSettings: () => host.openSettings(),
      showError: (e) => host.showError(e),
    });
    host.labels.follow({
      draw: () => this.renderFinder(),
      look: () => {
        if (this.open) void this.look();
      },
    });
    this.choice.append(this.note, this.finder.el, this.tiles, this.gone);
    this.choice.hidden = true;
  }

  show(book: OpenBook, at: number, place: PhotoPlace): void {
    const before = this.shown;
    this.shown = { book, at, place };
    this.el.hidden = false;
    this.out.hidden = place.what === "cover";
    if (before?.place.key !== place.key && !this.replacing) this.close();
    // What is used, and with it the order, may be another one after any change.
    else if (this.open && before?.book !== book) void this.load();
    this.renderCrop();
  }

  hide(): void {
    this.shown = null;
    this.el.hidden = true;
    this.close();
  }

  focus(): void {
    this.other.focus({ preventScroll: true });
  }

  /** The moving began or ended, or the page is another one. */
  renderCrop(): void {
    if (this.shown === null) return;
    const { spots } = this.host;
    const moving = spots.isMoving();
    const can = moving || spots.canMove(this.shown.place.key);
    // Until the new page is in sight the places are those of the last one.
    const seen = spots.shows(this.shown.book);
    this.crop.disabled = !can;
    this.crop.textContent = t(moving ? "books.photo.crop.done" : "books.photo.crop");
    this.crop.setAttribute("aria-pressed", String(moving));
    this.cropNote.textContent = cropNote(moving, can, seen);
    this.cropNote.hidden = this.cropNote.textContent === "";
  }

  private toggle(): void {
    if (this.open) {
      this.close();
      return;
    }
    this.open = true;
    this.other.setAttribute("aria-expanded", "true");
    this.choice.hidden = false;
    this.note.textContent = t("books.photo.loading");
    void this.load();
  }

  private close(): void {
    this.asked++;
    this.open = false;
    this.other.setAttribute("aria-expanded", "false");
    this.choice.hidden = true;
    this.finds++;
    this.offer = this.labels = this.hits = null;
    this.finder.search.reset();
    this.finder.show(null);
    this.known.clear();
    this.tiles.replaceChildren();
    this.gone.textContent = "";
  }

  private async load(): Promise<void> {
    if (this.shown === null) return;
    const { book, at, place } = this.shown;
    const asked = ++this.asked;
    try {
      const cover = place.what === "cover";
      const found = await books.candidates(book.entry.id, cover ? null : at - 1, place.photo);
      if (asked !== this.asked) return;
      this.offer = { book: book.entry.id, cover, candidates: found };
      await this.look();
    } catch (e) {
      if (asked !== this.asked) return;
      this.close();
      this.host.showError(e);
    }
  }

  /** Whether a run goes on, and what is found by now. */
  private async look(): Promise<void> {
    // Of no tour: the labels come from the photos themselves.
    await this.host.labels.look([]).catch(() => null);
    await this.find();
  }

  /** The search stays as it is while the photos to choose from change. */
  private async find(): Promise<void> {
    const { offer } = this;
    const find = ++this.finds;
    if (offer === null) return;
    const photos = offer.candidates.photos.map(({ photo }) => photo);
    const query = this.finder.search.query();
    const looks = looksFor(query);
    let labels: typeof this.labels = null;
    let hits: typeof this.hits = null;
    if (photos.length > 1) {
      try {
        const [labelled, fit] = await Promise.all([
          photoSearch.find({ text: "", shows: null }, { photos }),
          looks ? photoSearch.find(query, { photos }) : null,
        ]);
        // Only then it matters; persons that cannot be counted are none.
        const named = labelled.found.length === 0 && (await people.count().catch(() => 0)) > 0;
        labels = tileLabels(photos.length, labelled, named);
        hits = fit && new Set(fit.found.map(({ media }) => media));
      } catch (e) {
        if (find === this.finds) this.host.showError(e);
      }
    }
    if (find !== this.finds) return;
    // What is being looked for does not go with the last photo that has a label.
    this.labels = labels && { ...labels, searchable: labels.searchable || looks };
    this.hits = hits;
    this.query = query;
    this.render(offer);
  }

  private renderFinder(): void {
    const { labels, offer, hits, query } = this;
    if (offer === null) return;
    const found = hits && tilesOf(offer.candidates, offer.cover, hits).length;
    this.finder.show(labels && { ...labels, found, query, everywhere: false });
  }

  private render({ book, cover, candidates }: Offer): void {
    const photos = tilesOf(candidates, cover, this.hits);
    const { gone } = candidates;
    const swaps = !cover && photos.some(({ used }) => used);
    this.note.textContent = tilesOf(candidates, cover).length === 0 ? t("books.photo.none") : swaps ? t("books.photo.used.hint") : "";
    this.note.hidden = this.note.textContent === "";
    this.gone.textContent = goneLine(gone);
    this.gone.hidden = gone === 0;
    this.renderFinder();
    const focused = document.activeElement;
    const inside = this.tiles.contains(focused);
    const tiles = photos.map((photo) => this.tile(book, photo, cover));
    if (tiles.length !== this.tiles.children.length || tiles.some((tile, i) => tile !== this.tiles.children[i])) {
      this.tiles.replaceChildren(...tiles);
      if (inside && focused instanceof HTMLElement) {
        if (this.tiles.contains(focused)) focused.focus({ preventScroll: true });
        // The chosen one is on the page now.
        else this.focus();
      }
    }
  }

  /** The tile of a photo stays the same, so that its picture is not loaded again. */
  private tile(book: string, { photo, used, taken, in_book }: BookCandidate, cover: boolean): HTMLButtonElement {
    let tile = this.known.get(photo);
    if (tile === undefined) {
      tile = button("", "");
      tile.removeAttribute("id");
      tile.dataset.photo = photo;
      const picture = make("img");
      picture.loading = "lazy";
      picture.decoding = "async";
      picture.alt = "";
      picture.src = in_book ? bookPhotoUrl(book, photo, true) : mediaUrl(photo, true);
      tile.append(picture, make("span", "book-tile-time", photoTime(taken)), make("span", "book-tile-used", t("books.photo.used")));
      tile.addEventListener("click", () => void this.replace(photo));
      this.known.set(photo, tile);
    }
    const marked = used && !cover;
    tile.querySelector<HTMLElement>(".book-tile-used")!.hidden = !marked;
    tile.setAttribute("aria-label", marked ? t("books.photo.used.named", { photo: photoName(taken) }) : photoName(taken));
    return tile;
  }

  /** One after the other: the next choice is for the photo that is on the page then. */
  private async replace(photo: string): Promise<void> {
    if (this.shown === null || this.replacing) return;
    const { at, place } = this.shown;
    this.replacing = true;
    this.tiles.setAttribute("aria-busy", "true");
    try {
      if (place.what === "cover") await this.host.send({ Cover: photo }, place);
      else await this.host.send({ Replace: { spread: at - 1, photo: place.photo, with: photo } }, photoPlace(photo));
    } finally {
      this.replacing = false;
      this.tiles.removeAttribute("aria-busy");
    }
  }
}
