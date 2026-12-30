/**
 * "Neuer Kalender": all has a preset, so that a calendar needs little more than a
 * click. The line at the bottom says what there is for it, after every change anew.
 */
import { calendars, isCommandError, people, photoFolders, type CalendarAsked, type CalendarCheck, type CalendarPeriod, type YearMonth } from "./api";
import type { Birthdays } from "./calendar-birthdays";
import type { DayList } from "./calendar-days";
import { HolidayFields } from "./calendar-land";
import {
  checkLines,
  hasSources,
  isUntitled,
  missingLines,
  monthName,
  orderOf,
  periodOf,
  presetsOf,
  textProblem,
  tickedOf,
  titleFor,
  yearChoices,
  type Offer,
  type PeriodChoice,
  type Ticked,
} from "./calendar-logic";
import { folderName } from "./folders-logic";
import { button, check, FormError, make } from "./gear-form";
import { t } from "./i18n";
import { say } from "./people-cards";

export interface CalendarNewHost {
  /** The calendar `id` is being made. */
  created(id: string): void;
  showError(e: unknown): void;
  /** Only for the log. */
  log(e: unknown): void;
}

/** So long the form rests before the core counts the photos. */
const CHECK_PAUSE_MS = 300;
/** Nothing to choose from is known yet. */
const NOTHING: Offer = { folders: null, persons: null };

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;
const input = (id: string) => $<HTMLInputElement>(id);

export class CalendarNew {
  private readonly month = $<HTMLSelectElement>("calendar-new-month");
  private readonly year = $<HTMLSelectElement>("calendar-new-year");
  private readonly from = input("calendar-new-from");
  private readonly to = input("calendar-new-to");
  private readonly title = input("calendar-new-title");
  private readonly below = input("calendar-new-below");
  private readonly land: HolidayFields;
  private readonly error = new FormError(document.createElement("p"));
  /** The calendar that is made again. */
  private again: CalendarAsked | null = null;
  private offer = NOTHING;
  private ticked: Ticked = tickedOf(null, NOTHING);
  /** The folders and persons were read, or could not be: before that nothing is ordered. */
  private stands = false;
  /** The title is the user's, and does not follow the start any more. */
  private typed = false;
  /** The Land was chosen by the user, or comes from the calendar that is made again. */
  private landChosen = false;
  /** What the core says of the choice; the last one stays until the next is there. */
  private checked: CalendarCheck | null = null;
  /** It is of what is chosen now. */
  private fresh = false;
  /** Counts what makes an answer under way obsolete. */
  private asked = 0;
  /** Counts the forms: an order of an earlier one leads nowhere. */
  private forms = 0;
  private pause: number | undefined;
  private creating = false;
  /** Nothing can judge the photos, as far as was heard; that belongs to no account. */
  private plain = false;

  constructor(
    private readonly days: DayList,
    birthdays: Birthdays,
    private readonly host: CalendarNewHost,
  ) {
    this.month.append(...Array.from({ length: 12 }, (_, i) => new Option(monthName(i + 1), String(i + 1))));
    for (const select of [this.month, this.year]) {
      select.addEventListener("change", () => {
        this.followTitle();
        this.ask();
      });
    }
    this.month.setAttribute("aria-label", t("calendars.new.first.month"));
    this.year.setAttribute("aria-label", t("calendars.new.first.year"));
    this.from.setAttribute("aria-label", t("calendars.new.period.from"));
    this.to.setAttribute("aria-label", t("calendars.new.period.to"));
    for (const radio of this.periods()) {
      radio.addEventListener("change", () => {
        this.error.hide();
        this.renderYears();
        this.ask();
      });
    }
    for (const field of [this.from, this.to]) {
      field.addEventListener("input", () => {
        this.error.hide();
        this.ask();
      });
      field.addEventListener("change", () => this.checkYears(false));
    }
    this.land = new HolidayFields("calendar-new-land", () => {
      this.landChosen = true;
      this.error.hide();
    });
    $("calendar-new-lands").append(this.land.el);
    $("calendar-new-days").append(birthdays.line("calendar-new-days-open"));
    this.title.addEventListener("input", () => {
      this.typed = this.title.value.trim() !== "" || isUntitled(this.again);
      this.error.hide();
    });
    this.below.addEventListener("input", () => this.error.hide());
    // Whoever read that something is missing may have done something about it in another window.
    window.addEventListener("focus", () => {
      const lacks = this.checked !== null && checkLines(this.checked, this.names()).hints.length > 0;
      if (lacks && this.month.offsetParent !== null) this.askCore(0);
    });
    $("calendar-new-form").addEventListener("submit", (e) => {
      e.preventDefault();
      void this.create();
    });
  }

  /** Begins anew, with what `asked` has. */
  async open(asked: CalendarAsked | null): Promise<void> {
    this.reset();
    const { forms } = this;
    this.again = asked;
    const today = new Date();
    const { first, choice, years, title, typed, below } = presetsOf(asked, today);
    this.setFirst(first, today);
    this.choose(choice);
    [this.from.value, this.to.value] = years.map(String) as [string, string];
    this.typed = typed;
    this.title.value = title;
    this.followTitle();
    this.below.value = below ?? t("calendars.new.below.first");
    this.landChosen = asked !== null;
    this.land.value = asked?.order.holidays ?? this.days.holidays;
    this.month.focus({ preventScroll: true });
    void this.days.refresh();
    const [folders, known] = await Promise.all([this.heard(photoFolders.list()), this.heard(people.overview())]);
    if (forms !== this.forms) return;
    this.offer = {
      folders: folders && new Map(folders.map(({ id, path }) => [id, folderName(path)])),
      persons: known && known.persons,
    };
    this.ticked = tickedOf(asked, this.offer);
    this.stands = true;
    this.renderSources();
    this.renderPersons();
    this.ask();
  }

  /** The list with the Land that was chosen last was read. */
  daysRead(): void {
    if (!this.landChosen && this.days.holidays !== null) this.land.value = this.days.holidays;
  }

  /** Forgets everything shown and every answer under way. */
  reset(): void {
    this.asked++;
    this.forms++;
    window.clearTimeout(this.pause);
    this.again = null;
    this.offer = NOTHING;
    this.ticked = tickedOf(null, NOTHING);
    this.stands = false;
    this.checked = null;
    this.fresh = false;
    this.creating = false;
    this.landChosen = false;
    this.land.value = null;
    this.title.value = "";
    this.below.value = "";
    this.error.hide();
    $("calendar-new-sources").replaceChildren();
    this.renderPersons();
    this.renderCheck();
  }

  /** What `asked` answers, or `null` if it fails: the form works without it, and says so. */
  private async heard<T>(asked: Promise<T>): Promise<T | null> {
    const { forms } = this;
    try {
      return await asked;
    } catch (e) {
      if (forms === this.forms) this.host.log(e);
      return null;
    }
  }

  // --- the fields ---------------------------------------------------------------------

  private setFirst([year, month]: YearMonth, today: Date): void {
    this.year.replaceChildren(...yearChoices(today, year).map((choice) => new Option(String(choice), String(choice))));
    this.year.value = String(year);
    this.month.value = String(month);
  }

  private first(): YearMonth {
    return [Number(this.year.value), Number(this.month.value)];
  }

  private followTitle(): void {
    const title = titleFor(this.first());
    this.title.placeholder = isUntitled(this.again) ? "" : title;
    if (!this.typed) this.title.value = title;
  }

  private periods(): NodeListOf<HTMLInputElement> {
    return $("calendar-new-period").querySelectorAll<HTMLInputElement>('input[type="radio"]');
  }

  private choice(): PeriodChoice {
    return ([...this.periods()].find((radio) => radio.checked)?.value ?? "year") as PeriodChoice;
  }

  private choose(choice: PeriodChoice): void {
    for (const radio of this.periods()) radio.checked = radio.value === choice;
    this.renderYears();
  }

  private renderYears(): void {
    $("calendar-new-years").hidden = this.choice() !== "years";
  }

  /** The period that was chosen, or `null` if one of the years is none; it is told. `go`: the focus goes there. */
  private checkYears(go: boolean): CalendarPeriod | null {
    const chosen = periodOf(this.choice(), this.from.value, this.to.value);
    if ("period" in chosen) return chosen.period;
    const field = this[chosen.problem];
    this.error.show("calendars.new.wrong.year", $("calendar-new-years"), field);
    if (go) field.focus();
    return null;
  }

  private names(): ReadonlyMap<string, string> {
    return this.offer.folders ?? new Map();
  }

  private renderSources(): void {
    const row = (value: string, name: string, on: boolean, choose: (on: boolean) => void) => {
      const { box, input: tick } = check(`calendar-source-${value}`, name);
      tick.checked = on;
      tick.autocomplete = "off";
      tick.addEventListener("change", () => {
        choose(tick.checked);
        this.ask();
      });
      return box;
    };
    const { tours, folders } = this.ticked;
    $("calendar-new-sources").replaceChildren(
      row("tours", t("calendars.new.sources.tours"), tours, (on) => (this.ticked.tours = on)),
      ...[...this.names()].map(([id, name]) => row(id, name, folders.has(id), (on) => (on ? folders.add(id) : folders.delete(id)))),
    );
  }

  private renderPersons(): void {
    const persons = this.offer.persons ?? [];
    const chosen = this.ticked.persons;
    $("calendar-new-who").hidden = persons.length === 0;
    $("calendar-new-persons").replaceChildren(
      ...persons.map(({ id, name }) => {
        const toggle = button(`calendar-person-${id}`, name);
        toggle.setAttribute("aria-pressed", String(chosen.has(id)));
        toggle.addEventListener("click", () => {
          if (!chosen.delete(id)) chosen.add(id);
          toggle.setAttribute("aria-pressed", String(chosen.has(id)));
        });
        return toggle;
      }),
    );
  }

  // --- what there is ---------------------------------------------------------------------

  private order(period: CalendarPeriod): CalendarAsked {
    const holidays = this.land.value ?? { land: null, regional: [] };
    const fields = { first: this.first(), title: this.title.value, below: this.below.value, holidays, period };
    return orderOf(fields, this.ticked, this.offer, this.again);
  }

  private hasSources(): boolean {
    return hasSources(this.order("all").sources, this.offer);
  }

  /** Asks the core what there is, once the form rests. */
  private ask(): void {
    this.fresh = false;
    if (this.stands) this.askCore(CHECK_PAUSE_MS);
    this.renderCheck();
  }

  /** What is known stays usable until the answer is there. */
  private askCore(pauseMs: number): void {
    const asked = ++this.asked;
    window.clearTimeout(this.pause);
    this.pause = window.setTimeout(async () => {
      const chosen = periodOf(this.choice(), this.from.value, this.to.value);
      if (!this.hasSources()) return;
      if (!("period" in chosen)) {
        // A year is only half typed, or wrong: that is told where it stands.
        say($("calendar-new-found"), "");
        return;
      }
      try {
        const checked = await calendars.check(this.order(chosen.period));
        this.plain = checked.models.used.judge === null;
        if (asked !== this.asked) return;
        this.checked = checked;
        this.fresh = true;
        this.renderCheck();
      } catch (e) {
        if (asked !== this.asked) return;
        // The account changed under it.
        if (isCommandError(e) && e.code === "busy") {
          this.askCore(CHECK_PAUSE_MS);
          return;
        }
        this.checked = null;
        say($("calendar-new-found"), "");
        this.host.showError(e);
      }
    }, pauseMs);
  }

  private renderCheck(): void {
    const none = this.stands && !this.hasSources();
    const lines = this.checked === null ? null : checkLines(this.checked, this.names());
    // What the last answer brought stays until the next one, so that nothing jumps; it blocks nothing any more.
    $<HTMLButtonElement>("calendar-new-create").disabled = !this.stands || this.creating || none || (this.fresh && lines?.can === false);
    const found = $("calendar-new-found");
    if (!this.stands) say(found, t("calendars.new.reading"));
    else if (none) say(found, t("calendars.new.wrong.sources"));
    else if (lines === null || !this.fresh) say(found, t("calendars.new.checking"));
    else say(found, lines.line);
    const hints = [...(this.stands ? missingLines(this.again, this.offer) : []), ...(none ? [] : (lines?.hints ?? []))];
    $("calendar-new-hints").replaceChildren(...hints.map((hint) => make("p", "", hint)));
  }

  private async create(): Promise<void> {
    if (!this.stands || this.creating || !this.hasSources()) return;
    this.error.hide();
    const period = this.checkYears(true);
    if (period === null) return;
    if (this.land.value === null) {
      this.error.show("calendars.new.wrong.land", this.land.select);
      this.land.select.focus();
      return;
    }
    const asked = this.order(period);
    const long = textProblem(asked.order.title, asked.order.below);
    if (long !== null) {
      this.error.show("calendars.wrong.long", this[long]);
      this[long].focus();
      return;
    }
    const { forms, plain } = this;
    this.creating = true;
    this.renderCheck();
    try {
      const id = await calendars.create(asked, plain);
      if (forms !== this.forms) return;
      // The core remembers the Land; a change of the list must not store the last one again.
      void this.days.refresh();
      this.host.created(id);
    } catch (e) {
      if (forms === this.forms) this.host.showError(e);
    } finally {
      if (forms === this.forms) {
        this.creating = false;
        this.renderCheck();
      }
    }
  }
}
