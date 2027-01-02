/** The PDF of a calendar or a review: it has everything that was typed and changed, or it is not saved. */
import type { SavedPdf } from "./api";
import { make } from "./gear-form";
import { t } from "./i18n";
import { PdfButton, type PdfButtonHost, type PdfNotes } from "./pdf-button";

/** `U`: a text that is not stored. */
export interface StoredPdfHost<U> extends PdfButtonHost {
  /** Stores what is typed and waits for all changes: a text that is not stored then, `change` for anything else, `null` for nothing. */
  unstored(id: string): Promise<U | "change" | null>;
}

/** What the two differ in. */
export interface StoredPdfOwn<U> {
  many: "calendars" | "reviews";
  write(id: string, print: boolean, path: string): Promise<SavedPdf>;
  fileName(title: string): string;
  notes: PdfNotes;
  /** What a text is called that holds the PDF up. */
  textName(text: U): string;
}

export class StoredPdf<U extends object> extends PdfButton {
  /** The one of which it is said why there is no PDF. */
  private refused: string | null = null;

  constructor(
    private readonly works: StoredPdfHost<U>,
    private readonly own: StoredPdfOwn<U>,
  ) {
    const steps = {
      drawing: () => false,
      ready: () => Promise.resolve(),
      // Something may have been changed while the file was chosen.
      write: async ({ id }: { id: string }, print: boolean, path: string) => ((await this.isStored(id)) ? own.write(id, print, path) : null),
    };
    super(own.many, works, steps, own.fileName, own.notes);
  }

  override clear(): void {
    super.clear();
    this.refused = null;
  }

  /** What held a PDF up may be stored now. */
  override changed(id: string): void {
    super.changed(id);
    if (this.refused === id) this.clear();
  }

  protected override async begin(print: boolean): Promise<void> {
    const id = this.works.work()?.id;
    // The file is named by the title, so that is stored first.
    if (id !== undefined && (await this.isStored(id)) && this.works.work()?.id === id) await super.begin(print);
  }

  /** Whether it is as the user left it; if not, that is told. */
  private async isStored(id: string): Promise<boolean> {
    const what = await this.works.unstored(id);
    if (what === null) return true;
    const said = what === "change" ? t(`${this.own.many}.pdf.unstored`) : t("books.pdf.unstored", { what: this.own.textName(what) });
    if (this.works.work()?.id !== id) {
      this.works.showMessage(said);
      return false;
    }
    this.clear();
    this.said.replaceChildren(make("p", "", said));
    this.refused = id;
    return false;
  }
}
