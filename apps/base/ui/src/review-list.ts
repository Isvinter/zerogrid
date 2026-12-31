/**
 * The list of a review in place of the map, as long as there is no book: its
 * chapters, and at the end the way to the book. It is only shown here, nothing in
 * it can be changed yet.
 */
import type { OpenReview, ReviewList as List } from "./api";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import { say } from "./people-cards";
import { listFacts, photosText, sentence } from "./review-logic";

export interface ReviewListHost {
  /** Makes the book of the review `id`; resolves once it began or could not. */
  make(id: string): Promise<void>;
}

/** What has pages or bars in the book. */
interface Row {
  title: string;
  ticked: boolean;
  facts: string[];
}

export class ReviewList {
  private shown: OpenReview | null = null;
  /** Why no book can be made now; empty: it can. */
  private busy = "";
  /** The button was pressed, and it did not begin yet. */
  private beginning = false;
  private readonly pane = document.getElementById("review-list")!;
  private readonly hints = make("div", "book-hints");
  private readonly rows = make("ul", "review-chapters");
  private readonly count = make("p", "review-count");
  private readonly why = make("p", "gear-note");
  private readonly go = button("review-make", t("reviews.list.make"), "primary");

  constructor(private readonly host: ReviewListHost) {
    this.pane.setAttribute("aria-label", t("reviews.list"));
    this.why.id = "review-make-why";
    this.why.setAttribute("role", "status");
    this.go.setAttribute("aria-describedby", this.why.id);
    this.go.addEventListener("click", () => void this.begin());
    const foot = make("div", "review-foot");
    foot.append(this.count, this.go);
    this.pane.append(this.hints, this.rows, foot, this.why);
  }

  show(review: OpenReview): void {
    const other = this.shown?.entry.id !== review.entry.id;
    this.shown = review;
    this.pane.hidden = false;
    this.render();
    if (other) this.pane.scrollTop = 0;
  }

  close(): void {
    this.pane.hidden = true;
  }

  /** Another account is open, or none: nothing stays, also not out of sight. */
  forget(): void {
    this.close();
    this.shown = null;
    this.hints.replaceChildren();
    this.rows.replaceChildren();
    this.count.textContent = "";
  }

  /** Something is being made, and `why` tells so; empty: nothing any more. */
  setBusy(why: string): void {
    this.busy = why;
    this.renderFoot();
  }

  private async begin(): Promise<void> {
    if (this.shown === null || this.beginning || this.busy !== "") return;
    this.beginning = true;
    this.renderFoot();
    try {
      await this.host.make(this.shown.entry.id);
    } finally {
      this.beginning = false;
      this.renderFoot();
    }
  }

  private render(): void {
    const list = this.shown?.list;
    if (!list) return;
    this.hints.replaceChildren(...list.hints.map((hint) => make("p", "", sentence(hint))));
    this.rows.replaceChildren(...rowsOf(list).map(draw));
    this.count.textContent = listFacts(list);
    this.renderFoot();
  }

  private renderFoot(): void {
    // One that was begun goes on with "Fortsetzen" beside the reason why it waits.
    this.go.hidden = this.shown?.entry.stage !== "draft";
    this.go.disabled = this.beginning || this.busy !== "";
    say(this.why, this.go.hidden ? "" : this.busy);
  }
}

function rowsOf({ chapters, between }: List): Row[] {
  const rows: Row[] = chapters.map(({ title, ticked, when, values, photos }) => ({ title, ticked, facts: [when, values, photosText(photos)] }));
  if (between !== null) rows.push({ title: t("reviews.list.between"), ticked: between.ticked, facts: [between.values] });
  return rows;
}

function draw({ title, ticked, facts }: Row): HTMLLIElement {
  const row = make("li", "zg-list-row");
  row.toggleAttribute("data-dimmed", !ticked);
  const head = make("div", "review-chapter");
  const said = ticked ? facts : [t("reviews.list.unticked"), ...facts];
  head.append(make("span", "zg-list-title", title), make("span", "zg-list-facts", said.filter((fact) => fact !== "").join(" · ")));
  row.append(head);
  return row;
}
