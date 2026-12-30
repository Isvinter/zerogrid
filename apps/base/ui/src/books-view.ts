/**
 * The photo books of the area "Kreativ": what a book has beyond `creative-work.ts`.
 * The way to a new one is `book-new.ts`; a finished one lies open in place of the
 * map (`book-pages.ts`), can be changed (`book-edit.ts`) and saved (`book-pdf.ts`).
 */
import { save } from "@tauri-apps/plugin-dialog";
import type { BarAction } from "./action-bar";
import { api, bookPartUrl, books, isCommandError, type BookEntry, type BookOrder, type OpenBook, type RegionsOverview, type RunningBook } from "./api";
import { drawBookMap } from "./book-map";
import { BookEditor } from "./book-edit";
import { speakWith as speakOfEdits } from "./book-edit-logic";
import { BookNew } from "./book-new";
import { BookPages } from "./book-pages";
import { BookPdf } from "./book-pdf";
import { BookMaps } from "./book-work";
import { bookTitle, isGone, progressText, speakWith } from "./books-logic";
import type { CreativeList } from "./creative-list";
import { WorkView, type WorkHost } from "./creative-work";
import { t } from "./i18n";
import type { Choice } from "./message-choose";
import type { FlushResult } from "./notes";
import type { LabelRun } from "./photo-run";
import { day } from "./tours";

export interface BooksHost extends WorkHost {
  /** The tours a book can have, newest first. */
  choices(): Promise<Choice[]>;
  /** Its text for the user, to be shown elsewhere. */
  describeError(e: unknown): string;
  regions(): Promise<RegionsOverview>;
  /** The run that labels photos. */
  labels: LabelRun;
}

/** Pixels of a cover in the list: twice its size, for dense screens. */
const COVER_PX = 160;

speakWith(t);
speakOfEdits(t);

/** The books of the core. */
const core = {
  overview: async () => {
    const { books: entries, running } = await books.overview();
    return { entries, running };
  },
  remarks: async (id: string) => (await books.open(id)).remarks,
  cancel: books.cancel,
  resume: books.resume,
  delete: books.delete,
};

export class BooksView extends WorkView<BookEntry, RunningBook, OpenBook> {
  /** For the self-test only: where to save a file of this name, instead of the dialog. */
  autoSave: ((name: string) => string | null) | null = null;

  private readonly newBook: BookNew;
  private readonly editor: BookEditor;
  private readonly pages: BookPages;
  private readonly maps: BookMaps;
  private readonly pdf: BookPdf;

  constructor(
    private readonly works: CreativeList,
    host: BooksHost,
  ) {
    super("book", "creative-book", "creative-new", core, works, host);
    const editor = new BookEditor({
      describeError: (e) => host.describeError(e),
      showFailure: (text) => host.showMessage(text, "error"),
      goTo: (at) => this.pages.goTo(at),
      changed: (book) => this.bookChanged(book),
      labels: host.labels,
      openSettings: () => host.show("creative-models"),
    });
    this.editor = editor;
    this.pages = new BookPages({
      overlay: editor.spots.el,
      turned: (book, at) => editor.show(book, at),
      seen: (book, at) => editor.seen(book, at),
      mayTurn: () => editor.mayTurn(),
      closed: () => editor.close(),
    });
    this.maps = new BookMaps({
      open: books.open,
      draw: async (line, place, signal) => drawBookMap(line, await host.regions(), place, signal),
      store: books.setMap,
      drawn: (id) => void this.mapDrawn(id),
      gone: isGone,
      failed: (e) => api.log("info", `map of a book: ${isCommandError(e) ? e.code : e instanceof Error ? e.message : "failed"}`),
    });
    this.pdf = new BookPdf({
      work: () => (this.hasPages() ? (this.shown?.entry ?? null) : null),
      maps: this.maps,
      stored: (id) => editor.stored(id),
      unstored: (id) => editor.unstored(id),
      choose: async (name) =>
        this.autoSave ? this.autoSave(name) : save({ defaultPath: name, filters: [{ name: t("dialog.pdf"), extensions: ["pdf"] }] }),
      showMessage: (text) => host.showMessage(text),
      showError: (e) => host.showError(e),
    });
    this.newBook = new BookNew({
      choices: () => host.choices(),
      showError: (e) => host.showError(e),
      created: (id) => void this.created(id),
    });
    document.getElementById("books-new")!.addEventListener("click", () => this.openNew([]));
  }

  /** "Neues Buch" with these tours ticked. */
  openNew(tours: string[]): void {
    this.begin({ tours });
  }

  private begin(order: Partial<BookOrder>): void {
    const why = this.works.whyBusy();
    if (why !== "") {
      this.host.show("creative");
      this.host.showMessage(why);
      return;
    }
    this.host.show("creative-new");
    void this.newBook.open(order);
  }

  arrange(): void {
    if (this.hasPages() && this.shown) this.pages.show(this.shown);
    else this.pages.close();
  }

  /** A book or a calendar is being made, or no longer: the models are busy. */
  setMaking(on: boolean): void {
    this.editor.setMaking(on);
  }

  /** The page with the new map takes the place of the one before. */
  private async mapDrawn(id: string): Promise<void> {
    const opened = this.opens;
    if (this.shown?.entry.id !== id) return;
    const book = await this.editor.read(id).catch(() => null);
    // Without the book there is nothing to show anew.
    if (book === null || opened !== this.opens || this.shown?.entry.id !== id) return;
    this.shown = book;
    this.arrange();
  }

  private bookChanged(book: OpenBook): void {
    this.changed(book);
    if (this.shown?.entry.id === book.entry.id) this.pdf.changed(book.entry.id);
  }

  /** Stores what was typed into a book. */
  flush(timeoutMs: number): Promise<FlushResult> {
    return this.editor.flush(timeoutMs);
  }

  /** Counts the texts typed into books, but not further tries to store one. */
  newEdits(): number {
    return this.editor.newEdits();
  }

  override reset(): void {
    super.reset();
    this.newBook.reset();
  }

  protected read(id: string): Promise<OpenBook> {
    return this.editor.read(id);
  }

  protected progressOf({ stage, done, total }: RunningBook): string {
    return progressText(stage, done, total);
  }

  protected titleOf(entry: BookEntry): string {
    return bookTitle(entry);
  }

  protected orderedTitle({ order }: OpenBook): string {
    return order.title ?? "";
  }

  protected factsOf(entry: BookEntry): string {
    // Without a period and a title, the day it was begun tells one from the other.
    const when = entry.period === "" && entry.created_ms !== null ? t("books.begun", { day: day(entry.created_ms) }) : entry.period;
    return [when, entry.pages > 0 ? t("books.pages", { n: entry.pages }) : ""].filter((fact) => fact !== "").join(" · ");
  }

  protected coverUrl(id: string, key: string): string {
    return bookPartUrl(id, 0, key, COVER_PX);
  }

  protected actions({ order }: OpenBook): BarAction[] {
    return [{ id: "again", label: t("books.again"), run: () => this.begin(order) }];
  }

  protected opened(book: OpenBook, other: boolean): void {
    if (other) this.pdf.clear();
    if (book.maps.length > 0) this.maps.draw(book.entry.id);
  }

  protected override finished(id: string): void {
    this.maps.draw(id);
  }

  protected forget(id?: string): void {
    // The maps of one that is deleted end by themselves: it is gone.
    if (id === undefined) this.maps.stop();
    this.pdf.stop(id);
    this.editor.forget(id);
    // The picture of a page would stay, out of sight.
    if (id === undefined) this.pages.forget();
  }
}
