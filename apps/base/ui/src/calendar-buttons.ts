/** What stands beside an open calendar for the whole sheet: a hint, the texts of the cover, and the buttons with the changes they stand for. */
import type { CalendarEdit, MadeCalendar } from "./api";
import { countTo, MOST_PHOTOS, pageName, sheetActions } from "./calendar-edit-logic";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import { CountButtons } from "./page-buttons";
import type { ChangePage, PageTools, PageWork } from "./page-kind";

export class CalendarButtons implements PageTools<MadeCalendar> {
  private readonly hint = make("p", "gear-note");
  private readonly titles = make("div", "book-panel");
  private readonly sheet = make("div", "gear-actions");
  private readonly cut = button("calendar-cut", t("calendars.edit.cut"));
  private readonly count: CountButtons;
  private readonly colour = button("calendar-colour", t("calendars.edit.colour"));
  private readonly proposed = button("calendar-proposed", t("calendars.edit.proposed"));
  readonly parts: readonly HTMLElement[] = [this.hint, this.titles, this.sheet];

  /** `titles`: the fields for the title and the line below it. */
  constructor(titles: readonly HTMLElement[], change: ChangePage<MadeCalendar, CalendarEdit>) {
    this.count = new CountButtons("calendar", t("calendars.edit.count"), MOST_PHOTOS, (n) => void change((now, at) => countTo(now, at, n)));
    const pressed: [HTMLButtonElement, Parameters<typeof change>[0]][] = [
      [this.cut, (_, at) => ({ next_cut: { sheet: at - 1 } })],
      [this.colour, (_, at) => ({ next_colour: { page: pageName(at) } })],
      [this.proposed, (now, at) => (now.pages[at]?.as_proposed === false ? { as_proposed: { page: pageName(at) } } : null)],
    ];
    for (const [one, edit] of pressed) one.addEventListener("click", () => void change(edit));
    this.titles.append(...titles);
    this.sheet.append(this.cut, this.count.el, this.colour, this.proposed);
  }

  /** Everything is changed in place: a button replaced between press and release would lose its click. */
  render({ made }: PageWork<MadeCalendar>, at: number, photo: boolean): void {
    const can = sheetActions({ made }, at);
    this.titles.hidden = photo || at !== 0;
    this.hint.hidden = this.sheet.hidden = photo;
    this.hint.textContent = t(at === 0 ? "calendars.edit.hint.cover" : "calendars.edit.hint");
    this.cut.hidden = !can.cut;
    this.colour.hidden = !can.colour;
    this.proposed.hidden = !can.proposed;
    this.count.render(can.count);
  }
}
