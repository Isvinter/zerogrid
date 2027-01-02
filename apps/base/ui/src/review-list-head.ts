/**
 * The head of the list of a review: what it is, "Buch erstellen", and what there is to
 * say of it. It stays while the chapters below scroll.
 */
import { visible } from "./action-bar";
import type { OpenReview } from "./api";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import { say } from "./people-cards";
import { listFacts, reviewTitle } from "./review-logic";

/** Why no book can be made now. */
export interface Held {
  /** Something else is being made, and this tells so; empty: nothing. */
  busy: string;
  /** The button was pressed, and it did not begin yet. */
  beginning: boolean;
  /** The list is being put together anew. */
  renewing: boolean;
}

const text = (tag: "p" | "span", id: string, className = ""): HTMLElement => Object.assign(make(tag, className), { id });

export class ReviewListHead {
  readonly el = make("header", "review-list-head");
  /** What was said last is an error. */
  saysError = false;
  private readonly title = text("span", "review-list-title", "zg-list-title");
  private readonly count = text("span", "review-list-count");
  private readonly why = text("p", "review-make-why", "gear-note");
  private readonly plain = text("p", "review-plain", "gear-note");
  private readonly said = text("p", "review-list-said");
  private readonly go = button("review-make", t("reviews.list.make"), "primary");

  constructor(begin: () => void) {
    for (const line of [this.why, this.said]) line.setAttribute("role", "status");
    this.go.setAttribute("aria-describedby", `${this.why.id} ${this.plain.id}`);
    this.go.addEventListener("click", begin);
    const names = make("div", "zg-list-text");
    names.append(this.title, this.count);
    const line = make("div", "review-list-line");
    line.append(names, this.go);
    this.el.append(line, this.why, this.plain, this.said);
  }

  show({ entry, asked, list }: OpenReview, { busy, beginning, renewing }: Held): void {
    const title = entry.title || asked.order.title;
    this.title.textContent = `${title === "" ? reviewTitle(entry) : t("reviews.file", { title })} · ${t(`reviews.kind.${asked.order.kind}`)}`;
    if (list) this.count.textContent = listFacts(list);
    // One that was begun goes on with "Fortsetzen" beside the reason why it waits.
    const isDraft = entry.stage === "draft";
    this.go.hidden = !isDraft;
    this.go.disabled = beginning || renewing || busy !== "";
    say(this.why, renewing ? t("reviews.list.renewing") : !isDraft ? "" : busy || (beginning ? t("reviews.list.begins") : ""));
    this.plain.hidden = !isDraft || this.plain.textContent === "";
  }

  /** Says what came of a change. */
  tell(told: string, isError: boolean): void {
    this.saysError = isError && told !== "";
    this.said.className = isError ? "book-said" : "gear-note";
    say(this.said, told);
  }

  /** What stays plain in the book; shown with `show`. */
  setPlain(told: string): void {
    this.plain.textContent = told;
  }

  /** Gives the button the focus, if it can have it. */
  focus(): boolean {
    if (!visible(this.go) || this.go.disabled) return false;
    this.go.focus({ preventScroll: true });
    return true;
  }

  clear(): void {
    for (const el of [this.title, this.count]) el.textContent = "";
  }
}
