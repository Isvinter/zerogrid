/** Leafing through a finished book, in place of the map. */
import { bookPartUrl, type OpenBook } from "./api";
import { fitPart, isCover, partLabel, pixelsWide, turned } from "./books-logic";
import { t } from "./i18n";
import { PHOTO_ICONS } from "./icons";
import { typing } from "./photos";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** Where a key means something else than leafing. */
const OWN_KEYS = "dialog, [role=dialog], [role=menu], [role=tablist]";

export class BookPages {
  private book: OpenBook | null = null;
  private open = false;
  /** The part to be in sight; the last one stays until its picture is there. */
  private at = 0;
  /** What is in sight, by its address. */
  private seen: string | null = null;
  /** The pictures of the part in sight and of its neighbours, by their addresses. */
  private readonly pictures = new Map<string, Promise<HTMLImageElement>>();
  private drawing = false;
  private readonly stage = $("book-stage");

  constructor() {
    const pane = $("book-pane");
    pane.setAttribute("aria-label", t("books.pages.region"));
    for (const [id, sign, label, step] of [
      ["book-prev", PHOTO_ICONS.prev, "books.page.prev", -1],
      ["book-next", PHOTO_ICONS.next, "books.page.next", 1],
    ] as const) {
      const arrow = $(id);
      arrow.innerHTML = sign;
      arrow.title = t(label);
      arrow.setAttribute("aria-label", t(label));
      arrow.addEventListener("click", () => this.go(step));
    }
    document.addEventListener("keydown", (e) => this.key(e));
    new ResizeObserver(() => this.resized()).observe(this.stage);
  }

  /** The same book again keeps its place, unless `at` names another part. */
  show(book: OpenBook, at?: number): void {
    const same = this.book?.entry.id === book.entry.id;
    if (!same) this.clear();
    this.book = book;
    this.at = turned(book.parts, at ?? (same ? this.at : 0), 0);
    this.open = true;
    $("book-pane").hidden = false;
    this.update();
  }

  close(): void {
    this.open = false;
    $("book-pane").hidden = true;
    this.pictures.clear();
  }

  /** Leafs by `step` parts; an infinite step goes to the end. */
  go(step: number): void {
    if (!this.open || this.book === null) return;
    this.at = turned(this.book.parts, this.at, step);
    this.update();
  }

  private key(e: KeyboardEvent): void {
    if (!this.open || e.defaultPrevented || e.ctrlKey || e.altKey || e.metaKey || e.shiftKey || typing(e.target)) return;
    if (e.target instanceof Element && e.target.closest(OWN_KEYS) !== null) return;
    if (e.key === "ArrowLeft") this.go(-1);
    else if (e.key === "ArrowRight") this.go(1);
    else if (e.key === "Home") this.go(-Infinity);
    else if (e.key === "End") this.go(Infinity);
    else return;
    e.preventDefault();
  }

  private clear(): void {
    this.seen = null;
    this.pictures.clear();
    this.stage.replaceChildren();
    $("book-at").textContent = "";
  }

  private update(): void {
    const parts = this.book?.parts ?? [];
    const [prev, next] = [$<HTMLButtonElement>("book-prev"), $<HTMLButtonElement>("book-next")];
    const focused = document.activeElement;
    prev.disabled = turned(parts, this.at, -1) === this.at;
    next.disabled = turned(parts, this.at, 1) === this.at;
    // An arrow greyed out would take the focus with it.
    if (focused === prev && prev.disabled) next.focus({ preventScroll: true });
    if (focused === next && next.disabled) prev.focus({ preventScroll: true });
    void this.draw();
  }

  private size(at: number): { width: number; height: number } {
    return fitPart(isCover(this.book?.parts ?? [], at), this.stage.clientWidth, this.stage.clientHeight);
  }

  /** The address of a part in the size it has here; `null`: there is nothing to show, or no room. */
  private url(at: number): string | null {
    const part = this.book?.parts[at];
    const { width } = this.size(at);
    if (!this.open || !this.book || !part || width === 0) return null;
    return bookPartUrl(this.book.entry.id, at, part.key, pixelsWide(width, devicePixelRatio));
  }

  /** The picture at `url`, ready to be drawn at once. */
  private picture(url: string): Promise<HTMLImageElement> {
    let picture = this.pictures.get(url);
    if (picture === undefined) {
      const image = new Image();
      image.src = url;
      picture = image.decode().then(() => image);
      this.pictures.set(url, picture);
      // Asked for again when the part comes into sight the next time.
      picture.catch(() => this.pictures.delete(url));
    }
    return picture;
  }

  /** One at a time: who leafs fast sees some parts and ends at the right one. */
  private async draw(): Promise<void> {
    if (this.drawing) return;
    this.drawing = true;
    try {
      for (;;) {
        const { book, at } = this;
        const url = this.url(at);
        if (url === null || book === null || url === this.seen) break;
        const picture = await this.picture(url).catch(() => null);
        if (this.open && this.book?.entry.id === book.entry.id) this.put(url, book, at, picture);
      }
    } finally {
      this.drawing = false;
    }
    this.loadNeighbours();
  }

  private put(url: string, book: OpenBook, at: number, picture: HTMLImageElement | null): void {
    this.seen = url;
    const label = partLabel(book.parts, at);
    $("book-at").textContent = label;
    if (picture === null) {
      const broken = document.createElement("p");
      broken.textContent = t("books.page.broken");
      this.stage.replaceChildren(broken);
      return;
    }
    picture.alt = label;
    picture.draggable = false;
    picture.dataset.part = String(at);
    this.stage.replaceChildren(picture);
    this.fit();
  }

  private loadNeighbours(): void {
    const { book, at } = this;
    if (book === null) return;
    const near = [at, turned(book.parts, at, 1), turned(book.parts, at, -1)].map((part) => this.url(part));
    for (const url of this.pictures.keys()) if (!near.includes(url)) this.pictures.delete(url);
    for (const url of near) if (url !== null) this.picture(url).catch(() => undefined);
  }

  /** The picture in sight fills its room at once; a sharper one follows if it is needed. */
  private fit(): void {
    const picture = this.stage.querySelector("img");
    if (picture === null) return;
    const { width, height } = this.size(Number(picture.dataset.part));
    picture.style.width = `${width}px`;
    picture.style.height = `${height}px`;
  }

  private resized(): void {
    if (!this.open) return;
    this.fit();
    void this.draw();
  }
}
