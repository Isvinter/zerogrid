/** The PDF of a calendar: it has everything that was typed and changed, or it is not saved. */
import { calendars as core } from "./api";
import type { TitleField } from "./calendar-edit-logic";
import { make } from "./gear-form";
import { t } from "./i18n";
import { PdfButton, type PdfButtonHost } from "./pdf-button";

export interface CalendarPdfHost extends PdfButtonHost {
  /** Stores what is typed and waits for all changes: a text that is not stored then, `change` for anything else, `null` for nothing. */
  unstored(calendar: string): Promise<{ key: TitleField } | "change" | null>;
}

export class CalendarPdf extends PdfButton {
  /** The calendar of which it is said why there is no PDF. */
  private refused: string | null = null;

  constructor(private readonly calendars: CalendarPdfHost) {
    const steps = {
      drawing: () => false,
      ready: () => Promise.resolve(),
      // Something may have been changed while the file was chosen.
      write: async ({ id }: { id: string }, print: boolean, path: string) => ((await this.isStored(id)) ? core.pdf(id, print, path) : null),
    };
    const home = t("calendars.pdf.home");
    const notes = { before: () => home, after: (print: boolean) => (print ? "" : home) };
    super("calendars", calendars, steps, (title) => t("calendars.file", { title: title || t("calendars.no_title") }), notes);
  }

  override clear(): void {
    super.clear();
    this.refused = null;
  }

  /** What held a PDF up may be stored now. */
  override changed(calendar: string): void {
    super.changed(calendar);
    if (this.refused === calendar) this.clear();
  }

  protected override async begin(print: boolean): Promise<void> {
    const id = this.calendars.work()?.id;
    // The file is named by the title, so that is stored first.
    if (id !== undefined && (await this.isStored(id)) && this.calendars.work()?.id === id) await super.begin(print);
  }

  /** Whether the calendar is as the user left it; if not, that is told. */
  private async isStored(id: string): Promise<boolean> {
    const what = await this.calendars.unstored(id);
    if (what === null) return true;
    const said = what === "change" ? t("calendars.pdf.unstored") : t("books.pdf.unstored", { what: t(`calendars.changed.${what.key}`) });
    if (this.calendars.work()?.id !== id) {
      this.calendars.showMessage(said);
      return false;
    }
    this.clear();
    this.said.replaceChildren(make("p", "", said));
    this.refused = id;
    return false;
  }
}
