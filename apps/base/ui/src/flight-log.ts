/**
 * The flight log: the questions whether two recordings are one flight (above
 * the list in "Touren") and the flights before the log (below the total).
 * A new list never takes the focus, nor what is being typed.
 */
import { api, isCommandError, type FlightQuestion, type ToursOverview } from "./api";
import { hours, parseHours } from "./format";
import { t, type MessageKey } from "./i18n";
import { clock, day, type ToursPanel } from "./tours";

/** What the flight log needs from the page around it. */
export interface FlightLogHost {
  showMessage(text: string, kind?: "info" | "error"): void;
  showError(e: unknown): void;
  /** Logs an error and returns its text for the user. */
  describeError(e: unknown): string;
}

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** A question on the page. */
interface Entry {
  item: HTMLLIElement;
  text: HTMLSpanElement;
  buttons: HTMLButtonElement[];
}

/** A question about another flight is another question. */
const keyOf = (question: FlightQuestion) => `${question.recording} ${question.flight}`;

export class FlightLog {
  private readonly entries = new Map<string, Entry>();

  constructor(
    private readonly tours: ToursPanel,
    private readonly host: FlightLogHost,
  ) {
    tours.onOverview((overview) => this.showQuestions(overview));
    $<HTMLInputElement>("flight-start-time").placeholder = t("flights.start.time_hint");
    $("flight-start-edit").addEventListener("click", () => this.toggleStart($("flight-start").hidden === true));
    $("flight-start").addEventListener("submit", (e) => {
      e.preventDefault();
      void this.saveStart();
    });
  }

  // --- questions -------------------------------------------------------------

  /**
   * Updates the list in place: a question that stays keeps its line, its
   * buttons and the focus. Lists read before an answer was stored never come
   * here, see `ToursPanel.answered`.
   */
  private showQuestions({ questions }: ToursOverview): void {
    const list = $("flight-questions");
    const shown = questions.filter((question) => this.tours.knows(question.flight));
    const wanted = new Set(shown.map(keyOf));
    for (const [key, entry] of [...this.entries]) {
      if (!wanted.has(key)) this.remove(key, entry);
    }
    shown.forEach((question, i) => {
      const entry = this.entries.get(keyOf(question)) ?? this.add(question);
      const text = t("flights.question", {
        label: question.label,
        date: day(question.start_ms),
        start: clock(question.start_ms),
        end: clock(question.end_ms),
        name: this.tours.titleOf(question.flight) ?? "",
      });
      if (entry.text.textContent !== text) entry.text.textContent = text;
      if (list.children[i] !== entry.item) list.insertBefore(entry.item, list.children[i] ?? null);
    });
    list.hidden = this.entries.size === 0;
  }

  private add(question: FlightQuestion): Entry {
    const text = document.createElement("span");
    text.className = "text";
    const buttons = [true, false].map((same) => {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = t(same ? "flights.question.yes" : "flights.question.no");
      button.addEventListener("click", () => void this.answer(question, same));
      return button;
    });
    const row = document.createElement("div");
    row.className = "row";
    row.append(...buttons);
    const item = document.createElement("li");
    item.append(text, row);
    const entry = { item, text, buttons };
    this.entries.set(keyOf(question), entry);
    return entry;
  }

  private remove(key: string, entry: Entry): void {
    entry.item.remove();
    this.entries.delete(key);
    $("flight-questions").hidden = this.entries.size === 0;
  }

  /** Sends an answer. Until it has come to something, nothing else can be answered for this question. */
  private async answer(question: FlightQuestion, same: boolean): Promise<void> {
    const key = keyOf(question);
    const entry = this.entries.get(key);
    if (!entry || entry.buttons.some((button) => button.disabled)) return;
    const lock = (locked: boolean) => {
      for (const button of entry.buttons) button.disabled = locked;
    };
    lock(true);
    this.host.showMessage("");
    const unconfirmed = this.tours.unconfirmed();
    let flight: string;
    try {
      flight = await api.flightAnswer(question.recording, question.flight, same);
    } catch (e) {
      if (isCommandError(e) && e.code === "flight_question_changed") {
        this.host.showMessage(t("error.flight_question_changed"), "error");
      } else {
        this.host.showError(e);
      }
      // Shows the question as it is now. If that fails, it is only logged: the first error stays.
      await this.tours.refresh().catch((again) => this.host.describeError(again));
      lock(false);
      return;
    }
    // Stored: if a list read from now on has it, it is asked anew.
    if (this.entries.get(key) === entry) this.remove(key, entry);
    await this.tours.answered(flight, unconfirmed).catch((e) => this.host.showError(e));
  }

  // --- flights before the log ------------------------------------------------

  private toggleStart(open: boolean): void {
    $("flight-start").hidden = !open;
    $("flight-start-edit").setAttribute("aria-expanded", String(open));
    if (!open) return;
    const { flights, minutes } = this.tours.startValue();
    const [count, time] = this.startFields();
    count.value = String(flights);
    time.value = minutes === null ? "" : hours(minutes * 60).replace(" h", "");
    for (const field of [count, time]) field.removeAttribute("aria-invalid");
  }

  private startFields(): [HTMLInputElement, HTMLInputElement] {
    return [$("flight-start-count"), $("flight-start-time")];
  }

  /** Saves the two fields. Whatever is wrong, they stay as they are. */
  private async saveStart(): Promise<void> {
    const button = $<HTMLButtonElement>("flight-start-save");
    if (button.disabled) return;
    this.host.showMessage("");
    const [count, time] = this.startFields();
    const flights = /^\d{1,6}$/.test(count.value.trim()) ? Number(count.value) : null;
    const minutes = parseHours(time.value);
    const checks: [HTMLInputElement, boolean, MessageKey][] = [
      [count, flights !== null, "flights.start.count_invalid"],
      [time, minutes !== null || time.value.trim() === "", "flights.start.time_invalid"],
    ];
    for (const [field, valid] of checks) field.setAttribute("aria-invalid", String(!valid));
    const wrong = checks.find(([, valid]) => !valid);
    if (wrong || flights === null) {
      if (wrong) this.host.showMessage(t(wrong[2]), "error");
      return;
    }
    const controls = [button, count, time, $<HTMLButtonElement>("flight-start-edit")];
    for (const control of controls) control.disabled = true;
    const value = { flights, minutes };
    try {
      await api.flightSetStartValue(value);
      this.toggleStart(false);
    } catch (e) {
      this.host.showError(e);
      return;
    } finally {
      for (const control of controls) control.disabled = false;
    }
    await this.tours.startValueStored(value).catch((e) => this.host.showError(e));
  }
}
