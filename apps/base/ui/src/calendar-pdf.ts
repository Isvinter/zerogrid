/** The PDF of a calendar. */
import { calendars } from "./api";
import type { TitleField } from "./calendar-edit-logic";
import { t } from "./i18n";
import { StoredPdf, type StoredPdfHost } from "./stored-pdf";

type Title = { key: TitleField };

export class CalendarPdf extends StoredPdf<Title> {
  constructor(host: StoredPdfHost<Title>) {
    const home = t("calendars.pdf.home");
    super(host, {
      many: "calendars",
      // Not the function itself: the self-test puts another in its place.
      write: (id, print, path) => calendars.pdf(id, print, path),
      fileName: (title) => t("calendars.file", { title: title || t("calendars.no_title") }),
      notes: { before: () => home, after: (print) => (print ? "" : home) },
      textName: ({ key }) => t(`calendars.changed.${key}`),
    });
  }
}
