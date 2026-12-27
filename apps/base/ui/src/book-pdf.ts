/** "Als PDF speichern …" on the page of a book: the button, its menu and what became of it. */
import { save } from "@tauri-apps/plugin-dialog";
import { closeMenu, openMenu, type BarAction } from "./action-bar";
import { books, type SavedPdf } from "./api";
import { PdfSaving, type BookMaps, type PdfBook, type PdfState } from "./book-work";
import { coarseLines, defaultPath, pdfError } from "./books-logic";
import { make } from "./gear-form";
import { t } from "./i18n";

/** How long a PDF waits for the maps of its book, all together; then it has the plain lines. */
const MAPS_MS = 30_000;

export interface BookPdfHost {
  /** The finished book whose page is in sight. */
  book(): PdfBook | null;
  maps: BookMaps;
  showMessage(text: string): void;
  showError(e: unknown): void;
}

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

export class BookPdf {
  private readonly button = $<HTMLButtonElement>("book-pdf");
  private readonly saving: PdfSaving;

  constructor(private readonly host: BookPdfHost) {
    this.saving = new PdfSaving({
      ask: ({ title }) => save({ defaultPath: defaultPath(title), filters: [{ name: t("dialog.pdf"), extensions: ["pdf"] }] }),
      drawing: ({ id }) => host.maps.busy(id),
      ready: ({ id }) => host.maps.ready(id, MAPS_MS),
      write: ({ id }, print, path) => books.pdf(id, print, path),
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
    $("book-saved").replaceChildren();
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
    const begin = (print: boolean) => () => {
      const book = this.host.book();
      if (book) void this.saving.save(book, print);
    };
    const items: BarAction[] = [
      { id: "screen", label: t("books.pdf.screen"), run: begin(false) },
      { id: "print", label: t("books.pdf.print"), run: begin(true) },
    ];
    // Below: above it would cover the title.
    openMenu(this.button, items, undefined, { around: [this.button] });
  }

  private show(state: PdfState): void {
    const { button } = this;
    const title = $("book-title");
    const focused = document.activeElement === button;
    button.disabled = state !== null;
    button.textContent = t(state === "draws" ? "books.pdf.drawing" : state === "writes" ? "books.pdf.saving" : "books.pdf");
    if (state === "draws" || state === "writes") this.clear();
    // Greyed out it loses the focus, and gets it back afterwards.
    if (focused) title.focus({ preventScroll: true });
    if (state === null && document.activeElement === title) button.focus({ preventScroll: true });
  }

  private told({ id, title }: PdfBook, { pages, coarse }: SavedPdf, print: boolean): void {
    if (this.host.book()?.id !== id) {
      this.host.showMessage(t("books.pdf.saved.named", { title: title || t("books.untitled"), n: pages }));
      return;
    }
    const said: HTMLElement[] = [make("p", "", t("books.pdf.saved", { n: pages }))];
    if (print && coarse.length > 0) {
      const list = make("ul");
      list.append(...coarseLines(coarse).map((line) => make("li", "", line)));
      said.push(make("p", "", t("books.pdf.coarse")), list);
    }
    $("book-saved").replaceChildren(...said);
  }
}
