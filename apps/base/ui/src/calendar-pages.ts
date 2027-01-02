/** Leafing through a finished photo calendar: the cover and twelve sheets, one at a time. */
import { calendarPageUrl, type MadeCalendar } from "./api";
import type { PageWork } from "./page-kind";
import { PageTurner, type TurnerHost } from "./page-turner";

/** A calendar that is finished. */
export type MadeWork = PageWork<MadeCalendar>;

export class CalendarPages extends PageTurner<MadeWork> {
  constructor(host: TurnerHost<MadeWork>) {
    const leaves = {
      id: ({ entry }: MadeWork) => entry.id,
      parts: ({ made }: MadeWork) => made.pages,
      url: ({ entry, made }: MadeWork, at: number, width: number) => calendarPageUrl(entry.id, at, made.pages[at]!.key, width),
      label: ({ made }: MadeWork, at: number) => made.pages[at]?.name ?? "",
      single: () => true,
      leftOut: () => false,
    };
    super("calendar", leaves, host);
  }
}
