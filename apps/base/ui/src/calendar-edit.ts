/**
 * Changing a finished calendar: what `page-edit.ts` needs of it. The page itself is
 * `calendar-pages.ts`, what is only reckoned is in `calendar-edit-logic.ts`.
 */
import { calendarPhotoUrl, calendars, type CalendarEdit, type MadeCalendar, type OpenCalendar } from "./api";
import { CalendarButtons } from "./calendar-buttons";
import { calendarKind, listsOf, type TitleField } from "./calendar-edit-logic";
import { MOST_TEXT } from "./calendar-logic";
import { t } from "./i18n";
import { PageEditor } from "./page-edit";
import type { PageEditHost } from "./page-kind";

export class CalendarEditor extends PageEditor<OpenCalendar, MadeCalendar, CalendarEdit, TitleField> {
  constructor(host: PageEditHost<OpenCalendar>) {
    super(host, {
      one: "calendar",
      kind: calendarKind,
      fields: [
        { key: "title", label: t("calendars.new.title"), most: MOST_TEXT },
        { key: "below", label: t("calendars.new.below"), most: MOST_TEXT },
      ],
      tools: (boxes, { change }) => new CalendarButtons([boxes.title, boxes.below], change),
      // Not the functions themselves: the self-test puts others in their place.
      edit: (id, edit) => calendars.edit(id, edit),
      undo: (id) => calendars.undo(id),
      offer: async (id, _made, at) => {
        const offer = await calendars.candidates(id, at === 0 ? null : at - 1);
        return { ...offer, lists: listsOf(offer, at) };
      },
      photoUrl: calendarPhotoUrl,
    });
  }
}
