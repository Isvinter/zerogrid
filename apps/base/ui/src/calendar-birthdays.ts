/**
 * The list of birthdays and own days: a line with their number wherever it is of use,
 * and the dialog behind "Bearbeiten …". What is entered there is stored at once.
 */
import type { NewDay, OwnDay } from "./api";
import { countText, dateText, dayOf, draftOf, kindText, sortedDays, type DayField, type DayList, type DayDraft, type KindChoice } from "./calendar-days";
import { MOST_TEXT, monthName } from "./calendar-logic";
import { button, make, textInput } from "./gear-form";
import { t, type MessageKey } from "./i18n";
import { NameField } from "./name-field";
import { pressOnce } from "./people-cards";
import type { Known } from "./people-logic";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** What was entered: the fields as they were, and the day they make. */
interface Entered {
  draft: DayDraft;
  /** The entry that was changed; `null`: a new one. */
  editing: OwnDay | null;
  day: NewDay;
}

/** "12. März · Emma". */
const named = (day: NewDay): string => `${dateText(day)} · ${day.text}`;

function options(select: HTMLSelectElement, first: string, values: [value: string, label: string][]): void {
  select.append(new Option(first, ""), ...values.map(([value, label]) => new Option(label, value)));
}

export interface BirthdaysHost {
  /** Whose names are suggested. */
  persons(): Promise<readonly Known[]>;
  /** The list is another one. */
  stored(): void;
  describeError(e: unknown): string;
  showError(e: unknown): void;
}

export class Birthdays {
  private readonly dialog = $<HTMLDialogElement>("days-dialog");
  private readonly name: NameField;
  private readonly day = make("select");
  private readonly month = make("select");
  private readonly kind = make("select");
  private readonly year = textInput("days-year", "gear-number");
  private readonly add = button("days-add", t("calendars.days.add"), "", "submit");
  private readonly stop = button("days-stop", t("calendars.days.cancel"));
  private readonly wrong = $("days-wrong");
  private readonly said = $("days-said");
  /** What could not be stored while something else was typed already. */
  private readonly unstored = make("div");
  private readonly rows = $("days-rows");
  private readonly lines: { text: HTMLElement; problem: HTMLElement }[] = [];
  private persons: readonly Known[] = [];
  /** The entry whose fields are filled in, to be changed. */
  private editing: OwnDay | null = null;
  /** Counts how often the dialog was opened or closed: what comes late for the last time is dropped. */
  private round = 0;
  /** What is being stored, each with whether it was. */
  private readonly storing = new Set<Promise<boolean>>();
  private failures: Entered[] = [];
  /** Something is being removed or brought back. */
  private busy = false;

  constructor(
    private readonly list: DayList,
    private readonly host: BirthdaysHost,
  ) {
    this.name = new NameField({
      persons: () => (this.kindNow() === "birthday" ? this.persons : []),
      problem: () => null,
      // On to what is missing.
      confirm: () => (this.day.value === "" ? this.day.focus() : void this.submit()),
      changed: () => this.hideWrong(),
    });
    this.name.go.hidden = true;
    this.name.input.id = "days-text";
    options(this.day, t("calendars.days.day"), Array.from({ length: 31 }, (_, i) => [String(i + 1), `${i + 1}.`]));
    options(this.month, t("calendars.days.month"), Array.from({ length: 12 }, (_, i) => [String(i + 1), monthName(i + 1)]));
    for (const kind of ["birthday", "yearly", "once"] as const) this.kind.append(new Option(t(`calendars.days.kind.${kind}`), kind));
    for (const [select, id, label] of [
      [this.day, "days-day", "calendars.days.day"],
      [this.month, "days-month", "calendars.days.month"],
      [this.kind, "days-kind", "calendars.days.kind"],
    ] as const) {
      select.id = id;
      select.setAttribute("aria-label", t(label));
      select.addEventListener("change", () => this.hideWrong());
    }
    this.kind.addEventListener("change", () => this.renderKind());
    this.unstored.id = "days-unstored";
    this.unstored.setAttribute("role", "status");
    this.said.after(this.unstored);
    this.year.inputMode = "numeric";
    this.year.maxLength = 4;
    this.year.addEventListener("input", () => this.hideWrong());
    const line = make("div", "days-line");
    line.append(this.kind, this.day, this.month, this.year, this.add, this.stop);
    $("days-fields").append(this.name.el, line);
    $("days-form").addEventListener("submit", (e) => {
      e.preventDefault();
      void this.submit();
    });
    // The fields are empty after the first of two clicks: the second one would ask for a name.
    this.add.addEventListener("click", (e) => e.detail > 1 && e.preventDefault());
    $("days-form").addEventListener("keydown", (e) => e.repeat && e.key === "Enter" && e.preventDefault());
    this.stop.addEventListener("click", () => {
      this.fill(null);
      this.name.focus();
    });
    $("days-done").addEventListener("click", () => void this.done());
    this.dialog.addEventListener("close", () => this.clear());
    pressOnce(this.dialog);
    this.clear();
  }

  /** "Geburtstage: 6 eingetragen · Bearbeiten …"; `id` is that of the button. */
  line(id: string): HTMLElement {
    const box = make("div", "gear-field");
    const label = make("span", "gear-field-label", t("calendars.days"));
    label.id = `${id}-label`;
    const text = make("span");
    const open = button(id, t("calendars.days.open"));
    open.setAttribute("aria-describedby", label.id);
    open.addEventListener("click", () => {
      // A click alone does not give it the focus here, and the dialog gives it back.
      open.focus({ preventScroll: true });
      void this.open();
    });
    const beside = make("div", "gear-field-line");
    beside.append(text, open);
    const problem = make("p", "calendar-warning");
    box.append(label, beside, problem);
    this.lines.push({ text, problem });
    this.render();
    return box;
  }

  /** The list was read or stored, or is that of another account. */
  render(): void {
    const { own, unread, leftUnread } = this.list;
    const problem = unread !== null ? t(`calendars.days.unread.${unread}`) : leftUnread ? t("calendars.days.left") : "";
    for (const line of this.lines) {
      line.text.textContent = own === null ? "" : countText(own.length);
      line.text.hidden = own === null;
      line.problem.textContent = problem;
      line.problem.hidden = problem === "";
    }
    $("days-problem").textContent = problem;
    $("days-problem").hidden = problem === "";
    $("days-form").hidden = own === null;
    $("days-empty").hidden = own === null || own.length > 0;
    $("days-table").hidden = own === null || own.length === 0;
    this.rows.replaceChildren(...sortedDays(own ?? []).map((day) => this.row(day)));
  }

  /** Something went wrong with the list; what is behind the open dialog is not seen. */
  failed(e: unknown): void {
    if (!this.dialog.open) {
      this.host.showError(e);
      return;
    }
    this.wrong.textContent = this.host.describeError(e);
    this.wrong.hidden = false;
  }

  /** Another account is open, or none. */
  reset(): void {
    this.dialog.close();
    // "close" is told later.
    this.clear();
    this.persons = [];
  }

  private async open(): Promise<void> {
    this.clear();
    const { round } = this;
    this.dialog.showModal();
    this.name.focus();
    void this.list.refresh();
    const persons = await this.host.persons().catch(() => []);
    if (round !== this.round) return;
    const isFirst = this.persons.length === 0;
    this.persons = persons;
    // Known ones were offered from the first letter on.
    if (isFirst) this.name.personsCame();
  }

  private clear(): void {
    this.round++;
    this.storing.clear();
    this.busy = false;
    this.failures = [];
    this.renderFailures();
    this.said.replaceChildren();
    this.kind.value = "birthday";
    this.fill(null);
  }

  // --- the fields -------------------------------------------------------------------

  private kindNow(): KindChoice {
    return this.kind.value as KindChoice;
  }

  /** The fields of `day`, or empty ones for a new one. The kind stays: often several of one kind are entered. */
  private fill(day: OwnDay | null): void {
    this.put(day === null ? { text: "", day: "", month: "", kind: this.kindNow(), year: "" } : draftOf(day), day);
    this.hideWrong();
  }

  private put(draft: DayDraft, day: OwnDay | null): void {
    this.editing = day;
    this.name.value = draft.text;
    this.day.value = draft.day;
    this.month.value = draft.month;
    this.kind.value = draft.kind;
    this.year.value = draft.year;
    this.add.textContent = t(day === null ? "calendars.days.add" : "calendars.days.save");
    this.stop.hidden = day === null;
    this.renderKind();
    for (const row of this.rows.children) row.toggleAttribute("data-open", day !== null && (row as HTMLElement).dataset.id === day.id);
  }

  private renderKind(): void {
    const kind = this.kindNow();
    this.name.label = t(kind === "birthday" ? "calendars.days.name" : "calendars.days.text");
    this.year.hidden = kind === "yearly";
    this.year.placeholder = t(kind === "birthday" ? "calendars.days.year.born" : "calendars.days.year");
    this.year.setAttribute("aria-label", t(kind === "birthday" ? "calendars.days.year.maybe" : "calendars.days.year"));
  }

  /** The fields as they are. */
  private draft(): DayDraft {
    return { text: this.name.value, day: this.day.value, month: this.month.value, kind: this.kindNow(), year: this.year.value };
  }

  /** Nothing is typed or chosen, and no entry is being changed. */
  private isEmpty(): boolean {
    const { text, day, month, year } = this.draft();
    return this.editing === null && text + day + month + year === "";
  }

  private hideWrong(): void {
    this.wrong.textContent = "";
    this.wrong.hidden = true;
    this.name.tell("");
    for (const el of [this.day, this.month, this.year]) el.removeAttribute("aria-invalid");
  }

  private showWrong(problem: MessageKey, field: DayField): void {
    this.hideWrong();
    if (field === "text") {
      this.name.tell(t(problem));
      this.name.focus();
      return;
    }
    this.wrong.textContent = t(problem);
    this.wrong.hidden = false;
    this[field].setAttribute("aria-invalid", "true");
    this[field].focus();
  }

  /** Whether what was typed is in the list now. The next one can be typed at once, however long that takes. */
  private submit(): Promise<boolean> {
    this.said.replaceChildren();
    const draft = this.draft();
    const typed = dayOf(draft, MOST_TEXT);
    if ("problem" in typed) {
      this.showWrong(typed.problem, typed.field);
      return Promise.resolve(false);
    }
    const { editing } = this;
    const day = editing === null ? typed.day : { ...typed.day, id: editing.id };
    this.fill(null);
    this.name.focus();
    return this.enter({ draft, editing, day });
  }

  private async enter(entered: Entered): Promise<boolean> {
    const { day, editing } = entered;
    const { round } = this;
    let before = "";
    const stored = await this.store((own) => {
      before = JSON.stringify(own);
      return [...own.filter(({ id }) => id === undefined || id !== editing?.id), day];
    });
    if (round !== this.round) return false;
    if (stored) {
      if (JSON.stringify(this.list.own) === before) this.say(t("calendars.days.there"));
      else this.say(t(editing === null ? "calendars.days.added" : "calendars.days.changed", { what: named(day) }));
    } else if (this.isEmpty()) this.put(entered.draft, editing);
    else {
      this.failures.push(entered);
      this.renderFailures();
    }
    return stored;
  }

  /** What is not in the fields any more and not in the list either, with a way to store it. */
  private renderFailures(): void {
    const { failures } = this;
    if (failures.length === 0) {
      this.unstored.replaceChildren();
      return;
    }
    const again = button("days-again", t("calendars.days.again"));
    again.addEventListener("click", () => {
      // The button goes, and with it the focus.
      this.name.focus();
      this.tryAgain();
    });
    this.unstored.replaceChildren(make("p", "", t("calendars.days.unstored", { what: failures.map(({ day }) => named(day)).join(", ") })), again);
  }

  private tryAgain(): void {
    const { failures } = this;
    this.failures = [];
    this.renderFailures();
    this.hideWrong();
    for (const entered of failures) void this.enter(entered);
  }

  /** Removing and bringing back: one at a time. */
  private async once(run: () => Promise<boolean>): Promise<void> {
    if (this.busy) return;
    const { round } = this;
    this.busy = true;
    try {
      await run();
    } finally {
      if (round === this.round) this.busy = false;
    }
  }

  /** Whether it is stored, and the dialog still the one it was done in. */
  private async store(edit: (own: NewDay[]) => NewDay[]): Promise<boolean> {
    const { round } = this;
    const storing = this.list.change(edit);
    this.storing.add(storing);
    const stored = await storing;
    this.storing.delete(storing);
    if (stored) this.host.stored();
    return stored && round === this.round;
  }

  /** "Fertig": what is typed is not lost, and what did not get stored is seen. */
  private async done(): Promise<void> {
    const { round } = this;
    const isTyped = () => this.name.value.trim() !== "" && this.list.own !== null;
    this.tryAgain();
    if (isTyped()) void this.submit();
    // What is wrong with it is told.
    if (isTyped()) return;
    const stored = await Promise.all(this.storing);
    if (round === this.round && stored.every(Boolean) && !isTyped()) this.dialog.close();
  }

  // --- the table ----------------------------------------------------------------------

  private row(day: OwnDay): HTMLElement {
    const row = make("tr");
    row.dataset.id = day.id;
    row.toggleAttribute("data-open", this.editing?.id === day.id);
    const edit = button(`days-edit-${day.id}`, t("calendars.days.edit"));
    edit.setAttribute("aria-label", t("calendars.days.edit.named", { what: named(day) }));
    edit.addEventListener("click", (e) => {
      if (e.detail > 1) return;
      this.fill(day);
      this.name.focus();
    });
    const remove = button(`days-remove-${day.id}`, "×");
    remove.className = "icon";
    remove.title = t("calendars.days.remove.named", { what: named(day) });
    remove.setAttribute("aria-label", remove.title);
    remove.addEventListener("click", (e) => {
      // Not the second click of a double click: another row may have this place by then.
      if (e.detail <= 1) void this.once(() => this.remove(day));
    });
    const actions = make("td", "days-actions");
    actions.append(edit, remove);
    row.append(make("td", "days-date", dateText(day)), make("td", "days-text", day.text), make("td", "days-kind", kindText(day)), actions);
    return row;
  }

  private async remove(day: OwnDay): Promise<boolean> {
    if (!(await this.store((own) => own.filter(({ id }) => id !== day.id)))) return false;
    if (this.editing?.id === day.id) this.fill(null);
    const undo = button("days-undo", t("calendars.days.undo"));
    undo.addEventListener("click", () => void this.once(() => this.bringBack(day)));
    this.say(t("calendars.days.removed", { what: named(day) }), undo);
    undo.focus();
    return true;
  }

  private async bringBack(day: OwnDay): Promise<boolean> {
    if (!(await this.store((own) => [...own, day]))) return false;
    this.say(t("calendars.days.added", { what: named(day) }));
    $(`days-edit-${this.list.own?.find(({ text, month, day: d }) => text === day.text && month === day.month && d === day.day)?.id ?? ""}`)?.focus();
    return true;
  }

  private say(text: string, action?: HTMLElement): void {
    this.said.replaceChildren(make("p", "", text), ...(action ? [action] : []));
  }
}
