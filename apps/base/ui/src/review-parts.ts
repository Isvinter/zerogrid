/**
 * What stands beside an open review for the whole page: the buttons with the changes they
 * stand for, its texts (`review-texts.ts`), and the pages the book can do without.
 */
import type { MadeReview, OptionalReviewPage, ReviewChange } from "./api";
import { button, check, make } from "./gear-form";
import { t } from "./i18n";
import { CountButtons } from "./page-buttons";
import type { PageTools, PageWork } from "./page-kind";
import { say } from "./people-cards";
import {
  asProposed, countTo, hidePage, insertPage, MOST_PHOTOS, nextColour, nextCut, pageActions, pagesText, removePage, type TextKey,
} from "./review-edit-logic";
import { ReviewTexts, type ReviewActs, type ReviewWriter } from "./review-texts";

type Edit = (now: MadeReview, at: number) => ReviewChange | null;

export class ReviewParts implements PageTools<MadeReview> {
  private readonly hint = make("p", "gear-note");
  private readonly counts = make("div", "review-count");
  private readonly count: CountButtons;
  private readonly layout = make("div", "gear-actions");
  private readonly cut = button("review-cut", t("reviews.edit.cut"));
  private readonly texts: ReviewTexts;
  private readonly page = make("div", "gear-actions");
  private readonly photo = button("review-photo", "");
  private readonly insert = button("review-insert", t("reviews.edit.insert"));
  private readonly remove = button("review-remove", t("reviews.edit.remove"));
  private readonly hide = button("review-hide", t("reviews.edit.hide"));
  /** On a page for photos beside the cut, else beside the button for the photo. */
  private readonly colours = [button("review-colour", t("reviews.edit.colour")), button("review-colour-chapter", t("reviews.edit.colour"))] as const;
  private readonly optional: OptionalPages;
  readonly beside = button("review-proposed", t("reviews.edit.proposed"));
  readonly parts: readonly HTMLElement[];
  private work: PageWork<MadeReview> | null = null;

  constructor(
    boxes: Readonly<Record<TextKey, HTMLElement>>,
    private readonly acts: ReviewActs,
    writer: ReviewWriter,
  ) {
    this.texts = new ReviewTexts(boxes, acts, writer);
    this.count = new CountButtons("review", t("reviews.edit.count.long"), MOST_PHOTOS, (n) => void acts.change((now, at) => countTo(now, at, n)));
    this.optional = new OptionalPages((page, hidden) => this.turn((now) => hidePage(now, page, hidden)));
    this.beside.setAttribute("aria-label", t("reviews.edit.proposed.page"));
    const pressed: [HTMLButtonElement, Edit][] = [
      [this.cut, nextCut], [this.colours[0], nextColour], [this.colours[1], nextColour], [this.beside, asProposed],
    ];
    for (const [one, edit] of pressed) one.addEventListener("click", () => void acts.change(edit));
    this.photo.addEventListener("click", () => acts.pick());
    // After these another page is in sight, with the same buttons: a double click is meant once.
    const turned: [HTMLButtonElement, Edit, boolean][] = [
      [this.insert, insertPage, true], [this.remove, removePage, false],
      [this.hide, (now, at) => { const { hide } = pageActions(now, at); return hide && hidePage(now, hide, true); }, false],
    ];
    for (const [one, edit, next] of turned) one.addEventListener("click", (e) => e.detail <= 1 && void this.turn(edit, next));
    const label = make("span", "gear-field-label", t("reviews.edit.count"));
    // The group has the longer name.
    label.setAttribute("aria-hidden", "true");
    this.counts.append(label, this.count.el);
    this.layout.append(this.cut, this.colours[0]);
    this.page.append(this.photo, this.colours[1], this.insert, this.remove, this.hide);
    this.parts = [this.hint, this.counts, this.layout, this.texts.el, this.page, this.optional.el];
  }

  /** Everything is changed in place: a button replaced between press and release would lose its click. */
  render(work: PageWork<MadeReview>, at: number, photo: boolean): void {
    this.work = work;
    const can = pageActions(work.made, at);
    say(this.hint, photo ? "" : can.hint);
    this.count.render(can.count);
    this.counts.hidden = photo || can.count === null;
    this.layout.hidden = photo || can.count === null || !(can.cut || can.colour);
    this.cut.hidden = !can.cut;
    const [onPhotos, onChapter] = this.colours;
    onPhotos.hidden = onChapter.hidden = !can.colour;
    onChapter.hidden ||= can.count !== null;
    const ofChapter = can.ticks || at === 0 ? "" : t("reviews.edit.colour.chapter");
    for (const one of this.colours) one.title = ofChapter;
    this.photo.hidden = can.photo === null;
    if (can.photo !== null) say(this.photo, t(`reviews.edit.photo.${can.photo}`));
    this.insert.hidden = !can.insert;
    this.remove.hidden = !can.remove;
    this.hide.hidden = can.hide === null;
    this.page.hidden = photo || [...this.page.children].every((one) => (one as HTMLElement).hidden);
    this.beside.hidden = photo || !can.proposed;
    this.texts.render(work, at, photo);
    this.optional.render(work, can.ticks && !photo);
  }

  /** A change that puts a page in or takes one out, which is told. `next`: the page behind is the new one, for who waits for it. */
  private async turn(edit: Edit, next = false): Promise<void> {
    const id = this.work?.entry.id;
    const asked: { of?: MadeReview; at: number } = { at: 0 };
    const at = await this.acts.change((now, on) => {
      const change = edit(now, on);
      if (change !== null) Object.assign(asked, { of: now, at: on });
      return change;
    });
    if (asked.of === undefined || this.work === null || this.work.entry.id !== id) return;
    if (next && at !== null) this.acts.goTo(at + 1);
    const text = pagesText(asked.of, this.work.made, asked.at);
    if (text !== "") this.acts.tell(text);
  }
}

/** "Seiten im Buch": a tick for each page the book has something for. */
class OptionalPages {
  readonly el = make("div", "calendar-entries");
  private work: PageWork<MadeReview> | null = null;
  /** What was clicked, until the book is so or that could not be stored. */
  private readonly clicked = new Map<OptionalReviewPage, { id: string; shown: boolean }>();

  constructor(private readonly hide: (page: OptionalReviewPage, hidden: boolean) => Promise<void>) {
    const label = make("span", "gear-field-label", t("reviews.edit.optional"));
    label.id = "review-optional-label";
    this.el.id = "review-optional";
    this.el.setAttribute("role", "group");
    this.el.setAttribute("aria-labelledby", label.id);
    this.el.append(label);
  }

  render(work: PageWork<MadeReview>, isSeen: boolean): void {
    this.work = work;
    this.el.hidden = !isSeen;
    const { optional } = work.made;
    const ticks = [...this.el.querySelectorAll("input")];
    // The same ones stay: one of them may have the focus.
    if (ticks.map(({ value }) => value).join() !== optional.map(({ page }) => page).join()) {
      for (const tick of ticks) tick.closest("label")!.remove();
      this.el.append(...optional.map(({ page, name }) => this.tick(page, name)));
    }
    for (const tick of this.el.querySelectorAll("input")) {
      const { page, hidden } = optional.find((one) => one.page === tick.value)!;
      const clicked = this.clicked.get(page);
      tick.checked = clicked?.id === work.entry.id ? clicked.shown : !hidden;
    }
  }

  private tick(page: OptionalReviewPage, name: string): HTMLElement {
    const { box, input } = check(`review-optional-${page}`, name);
    input.value = page;
    input.autocomplete = "off";
    input.addEventListener("change", () => void this.store(page, input.checked));
    return box;
  }

  private async store(page: OptionalReviewPage, shown: boolean): Promise<void> {
    if (this.work === null) return;
    const mine = { id: this.work.entry.id, shown };
    this.clicked.set(page, mine);
    await this.hide(page, !shown);
    if (this.clicked.get(page) !== mine) return;
    this.clicked.delete(page);
    this.render(this.work, !this.el.hidden);
  }
}
