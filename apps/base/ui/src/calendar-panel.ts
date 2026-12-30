/**
 * Beside an open calendar: what to know of the sheet in sight, which birthdays it
 * shows, and the holidays of the whole calendar. Every change is stored at once.
 */
import { calendars, type Holidays, type OpenCalendar } from "./api";
import type { Birthdays } from "./calendar-birthdays";
import { daysOfMonth } from "./calendar-days";
import { HolidayFields } from "./calendar-land";
import { ChangeQueue, sheetHints } from "./calendar-logic";
import type { MadeWork } from "./calendar-pages";
import { button, check, make } from "./gear-form";
import { t } from "./i18n";
import { say } from "./people-cards";

export interface CalendarPanelHost {
  /** Stores a change of the calendar `id` after those that were asked for before. */
  run(id: string, change: () => Promise<OpenCalendar>): Promise<OpenCalendar>;
  /** A change is stored, and this is what came of it. */
  changed(calendar: OpenCalendar): void;
  showError(e: unknown): void;
}

/** All that can be changed here, or taking over what is new in the list. */
type Change = { holidays: Holidays; hidden: string[] } | "take";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

export class CalendarPanel {
  private shown: { work: MadeWork; at: number } | null = null;
  /** The entries this calendar does not show, as the ticks say. */
  private hidden = new Set<string>();
  private readonly land: HolidayFields;
  /** The page in sight, or what is chosen on it. */
  readonly title = make("h3", "book-edit-title");
  /** What can be changed on the page (`calendar-edit.ts`). */
  readonly edit = make("div", "book-panel");
  private readonly whole = $("calendar-whole");
  private readonly hints = make("ul", "calendar-hints");
  private readonly entries = make("div", "calendar-entries");
  private readonly news = $("calendar-news");
  private queue: ChangeQueue<Change, OpenCalendar>;
  /** Waits until what was ticked before is stored. */
  private takes = false;
  private locked = false;
  /** What is chosen on the page; `null`: nothing, and then all of the page is in sight. */
  private chosen: string | null = null;
  /** Counts the accounts: what fails for the last one is not told. */
  private account = 0;

  constructor(
    birthdays: Birthdays,
    private readonly host: CalendarPanelHost,
  ) {
    this.title.tabIndex = -1;
    this.title.id = "calendar-sheet-title";
    this.hints.id = "calendar-hints";
    this.entries.id = "calendar-entries";
    this.entries.setAttribute("role", "group");
    this.entries.setAttribute("aria-label", t("calendars.entries"));
    this.land = new HolidayFields("calendar-land", () => this.store());
    $("calendar-sheet").append(this.title, this.edit, this.hints, this.entries);
    this.whole.append(this.land.el, birthdays.line("calendar-days-open"));
    this.queue = this.queueOf("");
  }

  /** Changes are being stored: what was read meanwhile is older. */
  get busy(): boolean {
    return this.queue.busy;
  }

  show(work: MadeWork, at: number): void {
    const other = this.shown?.work.entry.id !== work.entry.id;
    // What waits of the one before is still stored, but not shown any more.
    if (other) {
      this.queue = this.queueOf(work.entry.id);
      this.takes = false;
    }
    this.shown = { work, at };
    if (!this.busy) this.asMade();
    this.render();
  }

  /** Something is chosen on the page, or nothing any more. */
  choose(label: string | null): void {
    if (label === this.chosen) return;
    this.chosen = label;
    this.render();
  }

  /** Another account is open, or none. */
  reset(): void {
    this.account++;
    this.queue.drop();
    this.takes = false;
    this.shown = this.chosen = null;
    say(this.title, "");
    for (const el of [this.hints, this.entries, this.news]) el.replaceChildren();
  }

  private queueOf(id: string): ChangeQueue<Change, OpenCalendar> {
    const { account } = this;
    const queue: ChangeQueue<Change, OpenCalendar> = new ChangeQueue({
      send: (change) => this.host.run(id, () => (change === "take" ? calendars.takeDays(id) : calendars.setDays(id, change.holidays, change.hidden))),
      done: (calendar) => {
        if (account !== this.account) return;
        // An answer for the calendar before does not end the waiting in this one.
        const takes = this.takes && queue === this.queue;
        if (takes) this.takes = false;
        this.host.changed(calendar);
        if (takes) this.take();
      },
      failed: (e) => {
        if (account !== this.account) return;
        this.host.showError(e);
        if (queue !== this.queue) return;
        this.takes = false;
        this.asMade();
        this.render();
      },
    });
    return queue;
  }

  /** The ticks as the calendar is. */
  private asMade(): void {
    if (this.shown === null) return;
    const { holidays, hidden } = this.shown.work.made;
    this.hidden = new Set(hidden);
    const { value } = this.land;
    // The same ones stay, and what is ticked keeps the focus.
    if (JSON.stringify(value) !== JSON.stringify(holidays)) this.land.value = holidays;
  }

  private store(): void {
    const holidays = this.land.value;
    if (holidays !== null) this.push({ holidays, hidden: [...this.hidden] });
  }

  private push(change: Change): void {
    this.queue.push(change);
    this.lock(change === "take");
  }

  /** While the list is taken over nothing else is ticked: it would be of the days before. */
  private lock(on: boolean): void {
    this.locked = on;
    for (const tick of this.entries.querySelectorAll("input")) tick.disabled = on;
    this.land.disabled = on;
  }

  private take(): void {
    // The button goes, and with it the focus.
    this.title.focus({ preventScroll: true });
    this.news.replaceChildren();
    if (this.busy) {
      this.takes = true;
      this.lock(true);
    } else this.push("take");
  }

  // --- what is shown ------------------------------------------------------------------

  private render(): void {
    if (this.shown === null) return;
    const { work, at } = this.shown;
    const page = work.made.pages[at];
    if (page === undefined) return;
    this.renderNews(work);
    const { chosen } = this;
    say(this.title, chosen === null || at === 0 ? (chosen ?? page.name) : `${chosen} · ${page.name}`);
    this.whole.hidden = chosen !== null;
    const hints = sheetHints(work.made, page);
    this.hints.hidden = hints.length === 0 || chosen !== null;
    this.hints.replaceChildren(...hints.map((hint) => make("li", "", hint)));
    const days = page.month === null ? [] : daysOfMonth(work.made.own, page.month);
    const ticks = [...this.entries.querySelectorAll("input")];
    // The same ones stay: one of them may have the focus.
    if (ticks.map(({ value }) => value).join() !== days.map(({ id }) => id).join()) {
      // The arrows turn from a tick, too: it goes, and the focus with it.
      if (this.entries.contains(document.activeElement)) this.title.focus({ preventScroll: true });
      this.entries.replaceChildren(make("span", "gear-field-label", t("calendars.entries")), ...days.map((day) => this.tick(day.id)));
    }
    this.entries.hidden = days.length === 0 || chosen !== null;
    for (const tick of this.entries.querySelectorAll("input")) {
      const day = days.find(({ id }) => id === tick.value);
      tick.checked = !this.hidden.has(tick.value);
      say(tick.nextElementSibling as HTMLElement, `${day?.day}. ${day?.text}`);
    }
    // Those of another sheet too.
    this.lock(this.locked && this.busy);
  }

  private tick(id: string): HTMLElement {
    const { box, input } = check(`calendar-entry-${id}`, "");
    input.value = id;
    input.autocomplete = "off";
    input.addEventListener("change", () => {
      if (input.checked) this.hidden.delete(id);
      else this.hidden.add(id);
      this.store();
    });
    return box;
  }

  /** Whether something is new in the list of birthdays. That it cannot be read says its line. */
  private renderNews({ made }: MadeWork): void {
    if (!made.days_changed || this.takes || this.busy) {
      this.news.replaceChildren();
      return;
    }
    // It stays while pages are turned: it may have the focus, and is not to be read out again.
    if (this.news.hasChildNodes()) return;
    const take = button("calendar-take", t("calendars.changed.take"));
    take.addEventListener("click", () => this.take());
    this.news.replaceChildren(make("p", "", t("calendars.changed")), take);
  }
}
