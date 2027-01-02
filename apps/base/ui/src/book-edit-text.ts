/** A chosen text of a book in the side bar: its field, "Leeren", what the user wants of a new one, and what the model proposes. */
import type { BookEdit, BookModels, BookText, OpenBook } from "./api";
import { counter, hasEmoji, isLine, lacksPlace, setText, shown, textOf, typedText, typedWish, wishStays, WISH_CHARS, writeError, writeLock } from "./book-edit-logic";
import type { BookEdits, Rewrites } from "./book-edits";
import { button, make } from "./gear-form";
import { t } from "./i18n";

export interface BookTextHost {
  edits: BookEdits;
  rewrites: Rewrites;
  describeError(e: unknown): string;
  /** Resolves to whether it was stored. An edit of a text takes the place of what was typed for it. */
  send(edit: BookEdit): Promise<boolean>;
  /** Something about the chosen text is new. */
  changed(): void;
}

/** The text in the field; `base`: what the field had when it was last filled or stored. */
interface Filled {
  book: string;
  key: string;
  which: BookText;
  base: string;
}

/** What the user wants of a text that is written anew, also for the chapters of a review. `ask`: Enter was pressed there. */
export function wishField(id: string, label: string, ask: () => void): { el: HTMLElement; input: HTMLTextAreaElement } {
  const input = make("textarea", "book-wish");
  input.id = id;
  input.rows = 2;
  input.maxLength = WISH_CHARS;
  input.placeholder = t("books.write.wish.example");
  input.addEventListener("keydown", (e) => {
    if (e.key !== "Enter" || e.isComposing) return;
    e.preventDefault();
    // Held down, it comes from the button that led here.
    if (!e.repeat) ask();
  });
  const name = make("label", "gear-field-label", label);
  name.htmlFor = id;
  const el = make("div", "gear-field");
  el.append(name, input);
  return { el, input };
}

export class BookTextPanel {
  readonly el = make("div", "book-panel");
  private readonly field = make("textarea");
  private readonly count = make("p", "book-count");
  private readonly noPlace = make("p", "gear-note", t("books.text.no_place"));
  private readonly emoji = make("p", "gear-note", t("books.text.emoji"));
  private readonly clear = button("book-text-clear", t("books.text.clear"));
  private readonly wish: HTMLTextAreaElement;
  private readonly write = button("book-text-write", t("books.write"));
  private readonly status = make("p", "gear-note");
  private readonly proposal = make("div", "book-proposal");
  private readonly proposed = make("p");
  private filled: Filled | null = null;
  /** The text the wish is for. Unlike `filled` it outlasts Escape and a click beside the page. */
  private wishOf: { book: string; key: string } | null = null;
  private book: OpenBook | null = null;

  constructor(private readonly host: BookTextHost) {
    this.field.id = "book-text";
    this.field.setAttribute("aria-labelledby", "book-edit-title");
    this.count.id = "book-text-count";
    this.emoji.id = "book-text-emoji";
    this.field.addEventListener("input", () => this.renderCount());
    // Like the name of a tour: stored with Enter and when the field is left.
    this.field.addEventListener("change", () => this.commit());
    this.field.addEventListener("keydown", (e) => {
      if (e.key !== "Enter" || e.isComposing || this.filled === null || !isLine(this.filled.which)) return;
      e.preventDefault();
      this.commit();
    });
    this.clear.addEventListener("click", () => {
      this.field.value = "";
      this.commit();
      this.renderCount();
      this.focus();
    });
    const wish = wishField("book-text-wish", t("books.write.wish"), () => {
      if (!this.write.disabled) this.ask();
    });
    this.wish = wish.input;
    this.status.id = "book-text-status";
    this.status.setAttribute("role", "status");
    this.write.setAttribute("aria-describedby", this.status.id);
    this.write.addEventListener("click", () => this.ask());

    this.proposed.id = "book-text-proposed";
    const take = button("book-text-take", t("books.write.take"));
    take.addEventListener("click", () => void this.take());
    const keep = button("book-text-keep", t("books.write.keep"));
    keep.addEventListener("click", () => this.keep());
    const answers = make("div", "gear-actions");
    answers.append(take, keep);
    this.proposal.append(make("p", "gear-field-label", t("books.write.proposal")), this.proposed, answers);
    // Each below its own field: "Leeren" is not for the wish.
    const [clear, write] = [make("div", "gear-actions"), make("div", "gear-actions")];
    clear.append(this.clear);
    write.append(this.write);
    this.el.append(this.field, this.count, this.emoji, this.noPlace, clear, wish.el, write, this.status, this.proposal);
  }

  /** Shows a text of the book as it is now; what is being typed stays, with its cursor. */
  show(book: OpenBook, at: number, key: string, which: BookText, making: boolean, models: BookModels | null): void {
    this.book = book;
    this.el.hidden = false;
    const { id } = book.entry;
    const text = this.host.edits.draft(id, key) ?? shown(textOf(book, which));
    const { filled, field } = this;
    if (filled === null || filled.book !== id || filled.key !== key) {
      field.value = text;
      field.rows = isLine(which) ? 2 : 8;
      this.filled = { book: id, key, which, base: field.value };
    } else if (field.value === filled.base && typedText(which, field.value) !== text) {
      field.value = text;
      filled.base = field.value;
    }
    if (!wishStays(this.wishOf, id, key)) {
      this.wish.value = "";
      this.wishOf = { book: id, key };
    }
    this.renderCount();
    this.noPlace.hidden = !lacksPlace(book, at, which);
    this.renderWriting(key, making, models);
  }

  hide(): void {
    this.commit();
    this.filled = null;
    this.el.hidden = true;
  }

  focus(): void {
    this.field.focus({ preventScroll: true });
    this.field.setSelectionRange(this.field.value.length, this.field.value.length);
  }

  /** Stores what was typed, also what could not be stored before. */
  commit(): void {
    this.commitNew();
    if (this.filled !== null) this.host.edits.retry(this.filled.book, this.filled.key);
  }

  /** Stores what was typed since the last time. */
  commitNew(): void {
    const { filled, book } = this;
    if (filled === null || book === null || this.field.value === filled.base) return;
    filled.base = this.field.value;
    const text = typedText(filled.which, this.field.value);
    const { edits } = this.host;
    const draft = edits.draft(filled.book, filled.key);
    // Typed and taken back again.
    if (text === (draft ?? shown(textOf(book, filled.which)))) return;
    edits.write(filled.book, filled.key, text, setText(filled.which, text));
  }

  /** The book is gone, or its account closed: nothing more is stored for it. */
  forget(): void {
    this.filled = null;
    this.book = null;
    this.forgetWish();
  }

  /** The wish for a text of `book`, which is deleted; without one, whatever it is for. */
  forgetWish(book?: string): void {
    if (book !== undefined && this.wishOf?.book !== book) return;
    this.wish.value = "";
    this.wishOf = null;
  }

  private renderCount(): void {
    if (this.filled === null || this.book === null) return;
    const { text, over } = counter(this.book, this.filled.which, this.field.value);
    this.count.textContent = text;
    this.count.classList.toggle("over", over);
    this.field.setAttribute("aria-invalid", String(over));
    const emoji = hasEmoji(this.field.value);
    this.emoji.hidden = !emoji;
    // A hidden note would be read out all the same.
    this.field.setAttribute("aria-describedby", emoji ? `${this.count.id} ${this.emoji.id}` : this.count.id);
    this.clear.disabled = this.field.value === "";
  }

  private renderWriting(key: string, making: boolean, models: BookModels | null): void {
    const { rewrites } = this.host;
    const rewrite = rewrites.at(key);
    const writes = rewrite?.state === "writes";
    const lock = writeLock(making, models, rewrites.busy() && !writes);
    this.write.disabled = writes || lock !== "";
    this.write.classList.toggle("book-writes", writes);
    // Not `disabled`: that would take the cursor away after Enter.
    this.wish.readOnly = writes;
    let status = lock;
    if (writes) status = t("books.write.running");
    else if (lock === "" && rewrite?.state === "nothing") status = t("books.write.nothing");
    else if (lock === "" && rewrite?.state === "failed") status = this.reason(rewrite.error);
    // Said again each time it is set.
    if (this.status.textContent !== status) this.status.textContent = status;
    this.proposal.hidden = rewrite?.state !== "proposal";
    if (rewrite?.state === "proposal") this.proposed.textContent = rewrite.text;
  }

  private reason(error: unknown): string {
    const { code } = error as { code?: unknown };
    return (typeof code === "string" ? writeError(code) : null) ?? this.host.describeError(error);
  }

  private ask(): void {
    if (this.filled === null) return;
    this.commit();
    this.host.rewrites.ask(this.filled.key, this.filled.which, typedWish(this.wish.value));
  }

  private async take(): Promise<void> {
    const { filled } = this;
    const rewrite = filled && this.host.rewrites.at(filled.key);
    if (!filled || rewrite?.state !== "proposal") return;
    this.commitNew();
    const done = await this.host.send({ Take: { which: filled.which, text: rewrite.text } });
    if (!done || this.host.rewrites.at(filled.key) !== rewrite) return;
    this.answered(filled);
  }

  private keep(): void {
    if (this.filled !== null) this.answered(this.filled);
  }

  /** The proposal goes, and with it the buttons that had the focus. */
  private answered({ key }: Filled): void {
    const focused = this.proposal.contains(document.activeElement);
    this.host.rewrites.drop(key);
    this.host.changed();
    if (focused && this.filled?.key === key) this.focus();
  }
}
