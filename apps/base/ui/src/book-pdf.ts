/** "Als PDF speichern …" on the page of a book: the button, its menu and what became of it. */
import { closeMenu, openMenu, type BarAction } from "./action-bar";
import { books, type SavedPdf } from "./api";
import { PdfSaving, type BookMaps, type PdfBook, type PdfState } from "./book-work";
import { coarseLines, defaultPath, pdfError } from "./books-logic";
import { button, make } from "./gear-form";
import { t } from "./i18n";

/** How long a PDF waits for the maps of its book, all together; then it has the plain lines. */
const MAPS_MS = 30_000;

export interface BookPdfHost {
  /** The finished book whose page is in sight. */
  book(): PdfBook | null;
  maps: BookMaps;
  /** Stores what is typed in the book and waits for it; whether all of it is stored. */
  stored(book: string): Promise<boolean>;
  /** The name of a text of the book that is not stored, and the way to it. */
  unstored(book: string): { what: string; show(): void } | null;
  /** Where to save a file of this name; `null`: nowhere. */
  choose(name: string): Promise<string | null>;
  showMessage(text: string): void;
  showError(e: unknown): void;
}

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

export class BookPdf {
  private readonly button = $<HTMLButtonElement>("book-pdf");
  private readonly saving: PdfSaving;
  /** The text the last PDF was not saved for, as it is said. */
  private missing: { book: string; what: string } | null = null;
  /** The book of which it is said that a PDF was saved. */
  private savedOf: string | null = null;
  /** It was changed since, but another PDF is being saved. */
  private outdated = false;
  private state: PdfState = null;

  constructor(private readonly host: BookPdfHost) {
    this.saving = new PdfSaving({
      ask: ({ title }) => host.choose(defaultPath(title)),
      drawing: ({ id }) => host.maps.busy(id),
      ready: ({ id }) => host.maps.ready(id, MAPS_MS),
      write: async ({ id }, print, path) => {
        // Something may have been typed while the file was chosen or the maps were drawn.
        if (await host.stored(id)) return books.pdf(id, print, path);
        this.toldUnstored(id);
        return null;
      },
      changed: (state) => this.show(state),
      saved: (book, saved, print) => this.told(book, saved, print),
      failed: (e) => {
        const error = pdfError(e);
        if (error !== null) host.showError(error);
      },
    });
    this.button.textContent = t("books.pdf");
    this.button.addEventListener("click", () => this.open());
  }

  /** What was said of a book goes with it. */
  clear(): void {
    this.missing = null;
    this.savedOf = null;
    this.outdated = false;
    $("book-saved").replaceChildren();
  }

  /**
   * A book is another one: a PDF saved of it is not that of the book any more,
   * and the text that held one up may be stored now, or have no place any more.
   */
  changed(book: string): void {
    if (this.savedOf === book) {
      if (this.state === null) this.clear();
      else this.outdated = true;
    }
    if (this.missing?.book !== book) return;
    const text = this.host.unstored(book);
    if (text === null) this.clear();
    else if (text.what !== this.missing.what) this.toldUnstored(book);
  }

  /** `book` is deleted; without one, the account changes. */
  stop(book?: string): void {
    this.saving.stop(book);
  }

  private open(): void {
    if (this.button.getAttribute("aria-expanded") === "true") {
      closeMenu(this.button);
      return;
    }
    const begin = (print: boolean) => () => void this.begin(print);
    const items: BarAction[] = [
      { id: "screen", label: t("books.pdf.screen"), run: begin(false) },
      { id: "print", label: t("books.pdf.print"), run: begin(true) },
    ];
    // Below: above it would cover the title.
    openMenu(this.button, items, undefined, { around: [this.button] });
  }

  private async begin(print: boolean): Promise<void> {
    const id = this.host.book()?.id;
    if (id === undefined) return;
    if (!(await this.host.stored(id))) {
      this.toldUnstored(id);
      return;
    }
    // Its title may just have been stored.
    const book = this.host.book();
    if (book?.id === id) void this.saving.save(book, print);
  }

  private show(state: PdfState): void {
    this.state = state;
    const { button } = this;
    const title = $("book-title");
    const focused = document.activeElement === button;
    button.disabled = state !== null;
    button.textContent = t(state === "draws" ? "books.pdf.drawing" : state === "writes" ? "books.pdf.saving" : "books.pdf");
    if (state === "draws" || state === "writes" || (state === null && this.outdated)) this.clear();
    // Greyed out it loses the focus, and gets it back afterwards.
    if (focused) title.focus({ preventScroll: true });
    if (state === null && document.activeElement === title) button.focus({ preventScroll: true });
  }

  private toldUnstored(id: string): void {
    const text = this.host.unstored(id);
    if (text === null) return;
    const said = t("books.pdf.unstored", { what: text.what });
    if (this.host.book()?.id !== id) {
      this.host.showMessage(said);
      return;
    }
    const show = button("book-unstored-show", t("books.write.show"));
    show.addEventListener("click", () => {
      this.clear();
      text.show();
    });
    this.clear();
    const line = make("div", "book-news");
    line.append(make("p", "", said), show);
    $("book-saved").replaceChildren(line);
    this.missing = { book: id, what: text.what };
  }

  private told({ id, title }: PdfBook, { pages, coarse }: SavedPdf, print: boolean): void {
    if (this.host.book()?.id !== id) {
      this.host.showMessage(t("books.pdf.saved.named", { title: title || t("books.no_title"), n: pages }));
      return;
    }
    this.clear();
    this.savedOf = id;
    const said: HTMLElement[] = [make("p", "", t("books.pdf.saved", { n: pages }))];
    if (print && coarse.length > 0) {
      const list = make("ul");
      list.append(...coarseLines(coarse).map((line) => make("li", "", line)));
      said.push(make("p", "", t("books.pdf.coarse")), list);
    }
    $("book-saved").replaceChildren(...said);
  }
}
