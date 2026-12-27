/**
 * "Neues Buch": the tours to tick, what a book of them would have, how long it
 * gets and its title. A book of all that was chosen by itself needs no typing.
 */
import { books, type BookAmount, type BookCheck, type BookOrder } from "./api";
import { modelsLine, startState, titleHint } from "./books-logic";
import { check, make } from "./gear-form";
import { t, type MessageKey } from "./i18n";
import type { Choice } from "./message-choose";
import { found } from "./messages-logic";

export interface BookNewHost {
  /** The tours a book can have, newest first. */
  choices(): Promise<Choice[]>;
  /** The book `id` is being made. */
  created(id: string): void;
  showError(e: unknown): void;
}

/** So long the ticks rest before the core reads the tours. */
const CHECK_PAUSE_MS = 200;

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** "15 Fotos", "1 Foto", or nothing for 0. */
function count(n: number, one: MessageKey, many: MessageKey): string[] {
  if (n === 0) return [];
  return [n === 1 ? t(one) : t(many, { n })];
}

export class BookNew {
  private choices: Choice[] = [];
  private readonly ticked = new Set<string>();
  private amount: BookAmount = "normal";
  /** What the core says of the ticked tours; `null` while it is asked, or without any. */
  private checked: BookCheck | null = null;
  /** Counts what makes an answer under way obsolete. */
  private asked = 0;
  /** Counts the forms: an order of an earlier one leads nowhere. */
  private forms = 0;
  private pause: number | undefined;
  private creating = false;

  constructor(private readonly host: BookNewHost) {
    const search = $<HTMLInputElement>("book-new-search");
    search.placeholder = t("books.new.search");
    search.setAttribute("aria-label", t("books.new.search"));
    search.addEventListener("input", () => this.renderTours());
    search.addEventListener("keydown", (e) => {
      // Not the form: nothing is made by looking for a tour.
      if (e.key === "Enter") e.preventDefault();
    });
    $("book-new-other-days").addEventListener("change", () => this.renderCheck());
    for (const button of this.amounts()) {
      button.addEventListener("click", () => {
        this.amount = button.dataset.amount as BookAmount;
        this.renderAmount();
      });
    }
    // Whoever read that something is missing may have started it in another window.
    window.addEventListener("focus", () => {
      if (this.checked !== null && this.lacks(this.checked) && $("book-new-form").offsetParent !== null) this.askCore(0);
    });
    $("book-new-form").addEventListener("submit", (e) => {
      e.preventDefault();
      void this.create();
    });
  }

  /** Begins anew with what `order` has; its tours count as far as there still are any. */
  async open(order: Partial<BookOrder>): Promise<void> {
    this.reset();
    this.amount = order.amount ?? "normal";
    $<HTMLInputElement>("book-new-title").value = order.title ?? "";
    $<HTMLInputElement>("book-new-other-days").checked = order.other_days ?? false;
    this.renderAmount();
    const opened = this.asked;
    let choices: Choice[];
    try {
      choices = await this.host.choices();
    } catch (e) {
      if (opened === this.asked) this.host.showError(e);
      return;
    }
    if (opened !== this.asked) return;
    this.choices = choices;
    for (const id of order.tours ?? []) if (choices.some((choice) => choice.id === id)) this.ticked.add(id);
    $("book-new-none").hidden = choices.length > 0;
    $("book-new-form").hidden = choices.length === 0;
    this.renderTours();
    // Not `scrollIntoView`: the list alone is scrolled.
    const list = $("book-new-tours");
    const first = list.querySelector<HTMLElement>("li:has(input:checked)");
    if (first) list.scrollTop = first.offsetTop - list.offsetTop;
    this.ask();
    $("book-new-search").focus({ preventScroll: true });
  }

  /** Forgets everything shown and every answer under way. */
  reset(): void {
    this.asked++;
    this.forms++;
    window.clearTimeout(this.pause);
    this.choices = [];
    this.ticked.clear();
    this.checked = null;
    $<HTMLInputElement>("book-new-search").value = "";
    $<HTMLInputElement>("book-new-title").value = "";
    $("book-new-none").hidden = true;
    $("book-new-form").hidden = true;
    $("book-new-tours").replaceChildren();
    this.renderCheck();
  }

  private amounts(): NodeListOf<HTMLButtonElement> {
    return $("book-new-amount").querySelectorAll<HTMLButtonElement>("button[data-amount]");
  }

  private renderAmount(): void {
    for (const button of this.amounts()) button.setAttribute("aria-pressed", String(button.dataset.amount === this.amount));
  }

  private renderTours(): void {
    const query = $<HTMLInputElement>("book-new-search").value;
    const rows = this.choices
      .filter(({ title, facts }) => found(`${title} ${facts}`, query))
      .map((choice) => {
        const { box, input } = check(`book-tour-${choice.id}`, "");
        input.checked = this.ticked.has(choice.id);
        input.autocomplete = "off";
        input.addEventListener("change", () => {
          if (input.checked) this.ticked.add(choice.id);
          else this.ticked.delete(choice.id);
          this.ask();
        });
        const text = box.querySelector("span")!;
        text.className = "zg-list-text";
        text.append(make("span", "book-tour-title", choice.title), make("span", "book-tour-facts", choice.facts));
        const row = make("li");
        row.append(box);
        return row;
      });
    $("book-new-tours").replaceChildren(...(rows.length > 0 ? rows : [make("li", "gear-note", t("books.new.no_hits"))]));
  }

  /** Asks the core what the ticked tours have, once the ticks rest. */
  private ask(): void {
    this.checked = null;
    this.askCore(CHECK_PAUSE_MS);
    this.renderCheck();
  }

  /** What is known stays usable until the answer is there. */
  private askCore(pauseMs: number): void {
    const asked = ++this.asked;
    window.clearTimeout(this.pause);
    if (this.ticked.size === 0) return;
    this.pause = window.setTimeout(async () => {
      try {
        const checked = await books.check([...this.ticked]);
        if (asked !== this.asked) return;
        this.checked = checked;
        this.renderCheck();
      } catch (e) {
        if (asked !== this.asked) return;
        $("book-new-found").textContent = "";
        this.host.showError(e);
      }
    }, pauseMs);
  }

  /** Whether something is missing that the user can set up. */
  private lacks({ models, untranscribed, speech_ready }: BookCheck): boolean {
    return models.problem !== null || (untranscribed > 0 && !speech_ready);
  }

  /** What was found, with the photos of other days if they come along. */
  private state(checked: BookCheck): ReturnType<typeof startState> {
    const others = $<HTMLInputElement>("book-new-other-days").checked ? checked.other_days : 0;
    return startState({ ...checked, photos: checked.photos + others });
  }

  private renderCheck(): void {
    const { checked } = this;
    const state = checked === null ? null : this.state(checked);
    const hints = $("book-new-hints");
    const create = $<HTMLButtonElement>("book-new-create");
    // While the core is asked again the button keeps its name.
    if (state !== null || this.ticked.size === 0) {
      create.textContent = t(state?.offerPlain ? "books.new.create.plain" : "books.new.create");
    }
    create.disabled = state === null || !state.can || this.creating;
    const title = $<HTMLInputElement>("book-new-title");
    if (checked === null || state === null) {
      $("book-new-found").textContent = t(this.ticked.size === 0 ? "books.new.pick" : "books.new.checking");
      // What the last answer brought stays until the next one, so that nothing jumps with every tick.
      if (this.ticked.size > 0) return;
      $("book-new-other").hidden = true;
      title.placeholder = "";
      $("book-new-title-hint").textContent = "";
      hints.replaceChildren();
      return;
    }
    const heard = checked.speech_ready ? checked.untranscribed : 0;
    $("book-new-found").textContent = [
      ...count(this.ticked.size, "books.new.tour", "books.new.tours.count"),
      ...count(checked.photos, "books.new.photo", "books.new.photos"),
      ...count(checked.notes + heard, "books.new.note", "books.new.notes"),
    ].join(" · ");
    $("book-new-other").hidden = checked.other_days === 0;
    $("book-new-other-text").textContent =
      checked.other_days === 1 ? t("books.new.other_days.one") : t("books.new.other_days", { n: checked.other_days });
    title.placeholder = checked.title;
    const names = this.choices.filter(({ id }) => this.ticked.has(id)).map((choice) => choice.title);
    $("book-new-title-hint").textContent = titleHint(checked, names);
    const models = modelsLine(checked.models).text;
    // The line of the models says what they lack, too.
    const lines = [...state.hints.filter((hint) => !models.includes(hint)), ...(state.can ? [models] : [])];
    hints.replaceChildren(...lines.map((line) => make("p", "", line)));
  }

  private async create(): Promise<void> {
    const { checked } = this;
    if (checked === null || this.creating) return;
    const { can, offerPlain } = this.state(checked);
    if (!can) return;
    const title = $<HTMLInputElement>("book-new-title").value.trim();
    const order: BookOrder = {
      tours: [...this.ticked],
      // Out of sight, the tick is not the user's.
      other_days: checked.other_days > 0 && $<HTMLInputElement>("book-new-other-days").checked,
      amount: this.amount,
      title: title === "" ? null : title,
    };
    const { forms } = this;
    this.creating = true;
    this.renderCheck();
    try {
      const id = await books.create(order, offerPlain);
      if (forms === this.forms) this.host.created(id);
    } catch (e) {
      if (forms === this.forms) this.host.showError(e);
    } finally {
      this.creating = false;
      this.renderCheck();
    }
  }
}
