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

/**
 * How long no question takes an answer after one was given or the questions
 * changed: longer than a double click (400 ms in GTK), whose second click
 * could meet another question than the pilot saw.
 */
const PAUSE_MS = 700;

/** A click comes at once after the event that makes it; one that comes later has no press. */
const CLICK_MS = 50;

/** A question about another flight is another question. */
const keyOf = (question: FlightQuestion) => `${question.recording} ${question.flight}`;

export class FlightLog {
  private readonly entries = new Map<string, Entry>();
  /** Whether an answer is being stored. */
  private answering = false;
  /** Only what was pressed since then answers; none does during a pause. */
  private openSince = Infinity;
  private pauseTimer: number | undefined;
  /**
   * Since when each mouse button and key is down. Repeats of a key are no new
   * presses. Alone, this decides nothing, as a press need not become a click.
   */
  private readonly down = new Map<string, number>();
  /** When the press began whose click should come right now. */
  private clicking: number | null = null;
  private clickingTimer: number | undefined;
  /** When the press of the click being handled began; without a press, the time of the click. */
  private clickBegan = 0;

  constructor(
    private readonly tours: ToursPanel,
    private readonly host: FlightLogHost,
  ) {
    tours.onOverview((overview) => this.showQuestions(overview));
    this.watchPresses();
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
    let changed = false;
    for (const [key, entry] of [...this.entries]) {
      if (wanted.has(key)) continue;
      this.remove(key, entry);
      changed = true;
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
      if (entry.text.textContent !== text) {
        entry.text.textContent = text;
        changed = true;
      }
      if (list.children[i] !== entry.item) {
        list.insertBefore(entry.item, list.children[i] ?? null);
        changed = true;
      }
    });
    if (changed) this.pause();
    list.hidden = this.entries.size === 0;
  }

  private add(question: FlightQuestion): Entry {
    const text = document.createElement("span");
    text.className = "text";
    const buttons = [true, false].map((same) => {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = t(same ? "flights.question.yes" : "flights.question.no");
      button.addEventListener("click", () => {
        if (this.takesClick()) void this.answer(question, same);
      });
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

  /**
   * Starts the pause anew. The other buttons are not disabled, as that could
   * take the focus away; they only look like it.
   */
  private pause(): void {
    const list = $("flight-questions");
    this.openSince = Infinity;
    list.setAttribute("aria-busy", "true");
    clearTimeout(this.pauseTimer);
    this.pauseTimer = window.setTimeout(() => {
      // Its end starts another pause.
      if (this.answering) return;
      this.openSince = performance.now();
      list.removeAttribute("aria-busy");
    }, PAUSE_MS);
  }

  /**
   * Notes when the press of each click began. A press is joined with a click
   * only by the event that makes the click: letting go of the mouse or Space,
   * or pressing Enter. A click without one, e.g. from a screen reader, has no
   * press. Where it was pressed does not matter, as questions can move.
   */
  private watchPresses(): void {
    const capture = { capture: true };
    const mouse = ({ button }: MouseEvent) => `mouse ${button}`;
    window.addEventListener("mousedown", (e) => this.down.set(mouse(e), performance.now()), capture);
    window.addEventListener("mouseup", (e) => this.expectClick(mouse(e), true), capture);
    window.addEventListener(
      "keydown",
      ({ key, repeat }) => {
        if (key !== "Enter" && key !== " ") return;
        if (!this.down.has(key)) this.down.set(key, repeat ? 0 : performance.now());
        if (key === "Enter") this.expectClick(key, false);
      },
      capture,
    );
    window.addEventListener(
      "keyup",
      ({ key }) => {
        if (key === " ") this.expectClick(key, true);
        else this.down.delete(key);
      },
      capture,
    );
    window.addEventListener("blur", () => {
      for (const key of ["Enter", " "]) this.down.delete(key);
    });
    window.addEventListener(
      "click",
      () => {
        this.clickBegan = this.clicking ?? performance.now();
        this.clicking = null;
      },
      capture,
    );
  }

  /** The click of this press comes now, if at all. A press whose begin was missed counts as old. */
  private expectClick(input: string, ended: boolean): void {
    this.clicking = this.down.get(input) ?? 0;
    if (ended) this.down.delete(input);
    clearTimeout(this.clickingTimer);
    this.clickingTimer = window.setTimeout(() => (this.clicking = null), CLICK_MS);
  }

  /** Whether a click counts: if its press, not only its end, came after the pause. */
  private takesClick(): boolean {
    return this.clickBegan >= this.openSince;
  }

  /** Sends an answer. Until it has come to something, and in the pause after it, no question can be answered. */
  private async answer(question: FlightQuestion, same: boolean): Promise<void> {
    const key = keyOf(question);
    const entry = this.entries.get(key);
    if (!entry || entry.buttons.some((button) => button.disabled)) return;
    const lock = (locked: boolean) => {
      for (const button of entry.buttons) button.disabled = locked;
    };
    lock(true);
    this.answering = true;
    this.pause();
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
      this.answering = false;
      this.pause();
      return;
    }
    // Stored: if a list read from now on has it, it is asked anew.
    if (this.entries.get(key) === entry) this.remove(key, entry);
    this.answering = false;
    this.pause();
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
