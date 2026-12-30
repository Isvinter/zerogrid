/** The PDF of a book: it waits for the maps, and for what is typed to be stored. */
import { books as core } from "./api";
import type { BookMaps } from "./book-work";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import { PdfButton, type PdfButtonHost } from "./pdf-button";

/** How long a PDF waits for the maps of its book, all together; then it has the plain lines. */
const MAPS_MS = 30_000;

export interface BookPdfHost extends PdfButtonHost {
  maps: BookMaps;
  /** Stores what is typed in the book and waits for it; whether all of it is stored. */
  stored(book: string): Promise<boolean>;
  /** The name of a text of the book that is not stored, and the way to it. */
  unstored(book: string): { what: string; show(): void } | null;
}

export class BookPdf extends PdfButton {
  /** The text the last PDF was not saved for, as it is said. */
  private missing: { book: string; what: string } | null = null;

  constructor(private readonly books: BookPdfHost) {
    const steps = {
      drawing: ({ id }: { id: string }) => books.maps.busy(id),
      ready: ({ id }: { id: string }) => books.maps.ready(id, MAPS_MS),
      write: async ({ id }: { id: string }, print: boolean, path: string) => {
        // Something may have been typed while the file was chosen or the maps were drawn.
        if (await books.stored(id)) return core.pdf(id, print, path);
        this.toldUnstored(id);
        return null;
      },
    };
    super("books", books, steps, (title) => title);
  }

  override clear(): void {
    super.clear();
    this.missing = null;
  }

  /** The text that held a PDF up may be stored now, too, or have no place any more. */
  override changed(book: string): void {
    super.changed(book);
    if (this.missing?.book !== book) return;
    const text = this.books.unstored(book);
    if (text === null) this.clear();
    else if (text.what !== this.missing.what) this.toldUnstored(book);
  }

  protected override async begin(print: boolean): Promise<void> {
    const id = this.books.work()?.id;
    if (id === undefined) return;
    if (!(await this.books.stored(id))) {
      this.toldUnstored(id);
      return;
    }
    // Its title may just have been stored.
    if (this.books.work()?.id === id) await super.begin(print);
  }

  private toldUnstored(id: string): void {
    const text = this.books.unstored(id);
    if (text === null) return;
    const said = t("books.pdf.unstored", { what: text.what });
    if (this.books.work()?.id !== id) {
      this.books.showMessage(said);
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
    this.said.replaceChildren(line);
    this.missing = { book: id, what: text.what };
  }
}
