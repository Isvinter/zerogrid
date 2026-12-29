/**
 * "Neuer Kalender": all has a preset, so that a calendar needs little more than a
 * click. The line at the bottom says what there is for it, after every change anew.
 */
import { calendars, isCommandError, people, photoFolders, type CalendarAsked, type CalendarCheck, type CalendarPeriod, type CalendarSources, type YearMonth } from "./api";
import type { Birthdays } from "./calendar-birthdays";
import type { DayList } from "./calendar-days";
import { HolidayFields } from "./calendar-land";
import { checkLines, choiceOf, firstOfNew, monthName, periodOf, textProblem, titleFor, yearChoices, type PeriodChoice } from "./calendar-logic";
import { folderName } from "./folders-logic";
import { button, check, FormError, make } from "./gear-form";
import { t } from "./i18n";
import { say } from "./people-cards";

export interface CalendarNewHost {
  /** The calendar `id` is being made. */
  created(id: string): void;
  showError(e: unknown): void;
}

/** So long the form rests before the core counts the photos. */
const CHECK_PAUSE_MS = 300;
/** The value of the tick of the tours; the others have the id of their folder. */
const TOURS = "tours";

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
  /** The names of the folders, by id. */
  private folders = new Map<string, string>();
  private readonly persons = new Set<string>();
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
      this.typed = this.title.value.trim() !== "";
      this.error.hide();
    });
    this.below.addEventListener("input", () => this.error.hide());
    // Whoever read that something is missing may have done something about it in another window.
    window.addEventListener("focus", () => {
      const lacks = this.checked !== null && checkLines(this.checked, this.folders).hints.length > 0;
      if (lacks && this.month.offsetParent !== null) this.askCore(0);
    });
    $("calendar-new-form").addEventListener("submit", (e) => {
      e.preventDefault();
      void this.create();
    });
  }

  /** Begins anew, with what `asked` has: its persons and folders count as far as there still are any. */
  async open(asked: CalendarAsked | null): Promise<void> {
    this.reset();
    const { forms } = this;
    const today = new Date();
    this.setFirst(asked?.order.first ?? firstOfNew(today), today);
    const { choice, years } = choiceOf(asked?.period ?? { months: 12 });
    this.choose(choice);
    this.from.value = String(years?.[0] ?? today.getFullYear() - 2);
    this.to.value = String(years?.[1] ?? today.getFullYear());
    this.typed = asked !== null && asked.order.title !== titleFor(asked.order.first);
    if (asked !== null && this.typed) this.title.value = asked.order.title;
    this.followTitle();
    this.below.value = asked?.order.below ?? t("calendars.new.below.first");
    this.landChosen = asked !== null;
    this.land.value = asked?.order.holidays ?? this.days.holidays;
    this.month.focus({ preventScroll: true });
    void this.days.refresh();
    const [folders, known] = await Promise.all([this.heard(photoFolders.list(), []), this.heard(people.overview(), null)]);
    if (forms !== this.forms) return;
    this.folders = new Map(folders.map(({ id, path }) => [id, folderName(path)]));
    this.renderSources(asked?.sources ?? null);
    for (const { id } of known?.persons ?? []) if (asked?.order.persons.includes(id)) this.persons.add(id);
    this.renderPersons(known?.persons ?? []);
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
    this.folders.clear();
    this.persons.clear();
    this.checked = null;
    this.fresh = false;
    this.creating = false;
    this.landChosen = false;
    this.land.value = null;
    this.title.value = "";
    this.below.value = "";
    this.error.hide();
    $("calendar-new-sources").replaceChildren();
    this.renderPersons([]);
    this.renderCheck();
  }

  /** What `asked` answers, or `other` if it fails: the rest of the form works without it. */
  private async heard<T>(asked: Promise<T>, other: T): Promise<T> {
    const { forms } = this;
    try {
      return await asked;
    } catch (e) {
      if (forms === this.forms) this.host.showError(e);
      return other;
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
    this.title.placeholder = title;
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

  private ticks(): HTMLInputElement[] {
    return [...$("calendar-new-sources").querySelectorAll("input")];
  }

  /** All folders are told as `null`, so that one that is added later counts too when it is made again. */
  private sources(): CalendarSources {
    const [tours, ...folders] = this.ticks();
    const ticked = folders.filter((tick) => tick.checked);
    return { tours: tours?.checked ?? true, folders: ticked.length === folders.length ? null : ticked.map((tick) => tick.value) };
  }

  private hasSources(): boolean {
    const ticks = this.ticks();
    return ticks.length === 0 || ticks.some((tick) => tick.checked);
  }

  private renderSources(chosen: CalendarSources | null): void {
    const row = (value: string, name: string, on: boolean) => {
      const { box, input: tick } = check(`calendar-source-${value}`, name);
      tick.value = value;
      tick.checked = on;
      tick.autocomplete = "off";
      tick.addEventListener("change", () => this.ask());
      return box;
    };
    const folders = chosen?.folders ?? null;
    $("calendar-new-sources").replaceChildren(
      row(TOURS, t("calendars.new.sources.tours"), chosen?.tours ?? true),
      ...[...this.folders].map(([id, name]) => row(id, name, folders === null || folders.includes(id))),
    );
  }

  private renderPersons(persons: { id: string; name: string }[]): void {
    $("calendar-new-who").hidden = persons.length === 0;
    $("calendar-new-persons").replaceChildren(
      ...persons.map(({ id, name }) => {
        const toggle = button(`calendar-person-${id}`, name);
        toggle.setAttribute("aria-pressed", String(this.persons.has(id)));
        toggle.addEventListener("click", () => {
          if (!this.persons.delete(id)) this.persons.add(id);
          toggle.setAttribute("aria-pressed", String(this.persons.has(id)));
        });
        return toggle;
      }),
    );
  }

  // --- what there is ---------------------------------------------------------------------

  private order(period: CalendarPeriod): CalendarAsked {
    const holidays = this.land.value ?? { land: null, regional: [] };
    const title = this.title.value.trim() || titleFor(this.first());
    return {
      order: { first: this.first(), title, below: this.below.value.trim(), persons: [...this.persons], holidays },
      period,
      sources: this.sources(),
    };
  }

  /** Asks the core what there is, once the form rests. */
  private ask(): void {
    this.fresh = false;
    this.askCore(CHECK_PAUSE_MS);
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
    const none = !this.hasSources();
    const lines = this.checked === null ? null : checkLines(this.checked, this.folders);
    // What the last answer brought stays until the next one, so that nothing jumps; it blocks nothing any more.
    $<HTMLButtonElement>("calendar-new-create").disabled = this.creating || none || (this.fresh && lines?.can === false);
    const found = $("calendar-new-found");
    if (none) say(found, t("calendars.new.wrong.sources"));
    else if (lines === null || !this.fresh) say(found, t("calendars.new.checking"));
    else say(found, lines.line);
    $("calendar-new-hints").replaceChildren(...(none ? [] : (lines?.hints ?? [])).map((hint) => make("p", "", hint)));
  }

  private async create(): Promise<void> {
    if (this.creating || !this.hasSources()) return;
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
      this.error.show("calendars.new.wrong.long", this[long]);
      this[long].focus();
      return;
    }
    const { forms, plain } = this;
    this.creating = true;
    this.renderCheck();
    try {
      const id = await calendars.create(asked, plain);
      if (forms !== this.forms) return;
      void this.days.remember({ holidays: asked.order.holidays, period, sources: asked.sources });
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
