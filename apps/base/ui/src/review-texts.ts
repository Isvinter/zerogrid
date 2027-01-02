/**
 * The texts beside a page of a review: "Wie vorgeschlagen" at each field that has one's
 * own, and "Neu schreiben lassen …" for that of a chapter: what the user wants of it, and
 * the proposal of the model below the text of now, until it is taken or not.
 */
import { books, reviews, type BookModels, type MadeReview, type ReviewChange } from "./api";
import { heldUp, typedWish, WISH_CHARS, writeFault } from "./book-edit-logic";
import { wishField } from "./book-edit-text";
import { Rewrites } from "./book-edits";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import type { PageActs, PageWork } from "./page-kind";
import { chapterName, pageActions, proposedText, writing, type TextKey } from "./review-edit-logic";

export type ReviewActs = PageActs<MadeReview, ReviewChange, TextKey>;

/** What "Wie vorgeschlagen" brings back. */
const PROPOSED = {
  title: "reviews.edit.proposed.made", below: "reviews.edit.proposed.made", text: "reviews.edit.proposed.text", place: "reviews.edit.proposed.place",
} as const;
const LABELS = { title: "reviews.edit.title", below: "reviews.edit.below", text: "reviews.edit.text", place: "reviews.edit.place" } as const;

/** Something the user can see. */
const isSeen = (el: HTMLElement): boolean => el.getClientRects().length > 0;

export class ReviewTexts {
  readonly el = make("div", "book-panel");
  private readonly rows: { key: TextKey; box: HTMLElement; row: HTMLElement; back: HTMLButtonElement }[];
  private shown: { made: MadeReview; at: number } | null = null;

  /** `boxes`: the fields with their labels, each hidden by itself where a page has no such text. */
  constructor(
    boxes: Readonly<Record<TextKey, HTMLElement>>,
    acts: ReviewActs,
    private readonly writer: ReviewWriter,
  ) {
    this.rows = (["title", "below", "text", "place"] as const).map((key) => {
      const back = button(`review-proposed-${key}`, t("reviews.edit.proposed"));
      back.setAttribute("aria-label", t("reviews.edit.proposed.named", { what: t(LABELS[key]) }));
      back.title = t(PROPOSED[key]);
      back.addEventListener("click", () => {
        const text = this.shown && proposedText(this.shown.made, this.shown.at, key);
        if (text !== null) acts.write(key, text);
      });
      const row = make("div", "review-text");
      row.append(boxes[key], back);
      return { key, box: boxes[key], row, back };
    });
    this.el.append(...this.rows.map(({ row }) => row), writer.el);
    writer.take = (text) => acts.write("text", text);
  }

  render(work: PageWork<MadeReview>, at: number, photo: boolean): void {
    const { made } = work;
    this.shown = { made, at };
    for (const { key, box, row, back } of this.rows) {
      row.hidden = box.hidden;
      back.hidden = proposedText(made, at, key) === null;
    }
    this.el.hidden = this.rows.every(({ row }) => row.hidden);
    // Now it is known whether that is seen which the writer shows.
    this.writer.render(work, photo ? null : pageActions(made, at).rewrite);
  }
}

export interface ReviewWriterHost {
  /** Resolves when nothing typed or changed is on its way any more: the model is told the text of now. */
  settled(id: string): Promise<unknown>;
  describeError(e: unknown): string;
  showError(e: unknown): void;
  /** Says of a text that came while its chapter is out of sight, with the way there; what it returns takes that back. */
  tell(text: string, id: string, chapter: number): () => void;
}

/** What is typed and waits for the chapters of one review. */
interface Waiting {
  /** What the user wants of a new text. */
  wishes: Map<number, string>;
  /** The wish is in sight, or what came of it. */
  opened: Set<number>;
  /** Nobody knows whether their proposals name a place near home. */
  unchecked: Set<number>;
  /** What an error says: asked for once, as that is logged. */
  reasons: Map<unknown, string>;
}
const nothing = (): Waiting => ({ wishes: new Map(), opened: new Set(), unchecked: new Set(), reasons: new Map() });

/** One text at a time. The others of the review wait at their chapters, until it is left. */
export class ReviewWriter {
  readonly el = make("div", "book-panel");
  /** Takes the proposal over. */
  take: (text: string) => void = () => undefined;
  private readonly rewrites: Rewrites<number>;
  private work: PageWork<MadeReview> | null = null;
  /** That of the page in sight; `null`: it has no text that can be written. */
  private chapter: number | null = null;
  private waiting = nothing();
  /** The chapter whose text was asked for last. */
  private asked: number | null = null;
  /** What was told of a text that came. */
  private told: { chapter: number; takeBack(): void } | null = null;
  private making = false;
  private models: BookModels | null = null;

  private readonly open = button("review-write", t("reviews.write"));
  private readonly area = make("div", "book-panel review-write-area");
  private readonly wish: HTMLTextAreaElement;
  private readonly status = make("p", "gear-note");
  private readonly room = make("div", "book-proposal");
  private readonly proposed = make("p");
  private readonly ask = button("review-write-ask", t("reviews.write.ask"));
  private readonly shut = button("review-write-close", t("reviews.write.close"));
  private readonly stop = button("review-write-stop", t("reviews.write.stop"));
  private readonly takes = button("review-write-take", t("books.write.take"), "primary");
  private readonly keep = button("review-write-keep", t("reviews.write.keep"));

  constructor(private readonly host: ReviewWriterHost) {
    this.rewrites = new Rewrites<number>(
      async (id, chapter, wish) => {
        const { waiting } = this;
        const { text, home_unchecked } = await reviews.rewrite(id, chapter, wish);
        if (home_unchecked) waiting.unchecked.add(chapter);
        else waiting.unchecked.delete(chapter);
        return text;
      },
      () => this.changed(),
      () => reviews.stopRewriting(),
      (id) => host.settled(id),
    );
    const wish = wishField("review-write-wish", t("reviews.write.wish"), () => this.write());
    this.wish = wish.input;
    this.wish.addEventListener("input", () => this.chapter !== null && this.waiting.wishes.set(this.chapter, this.wish.value));
    this.status.id = "review-write-status";
    this.status.setAttribute("role", "status");
    this.room.id = "review-write-room";
    this.proposed.id = "review-write-proposed";
    // It can be longer than its room: then the keys move it.
    this.proposed.tabIndex = 0;
    this.proposed.setAttribute("aria-label", t("books.write.proposal"));
    this.proposed.setAttribute("role", "group");
    this.room.append(make("span", "gear-field-label", t("books.write.proposal")), this.proposed);
    this.ask.setAttribute("aria-describedby", this.status.id);
    const answers = make("div", "gear-actions review-write-answers");
    // At the end stands what does no harm: it takes the place of "Abbrechen" by itself when the text comes.
    answers.append(this.ask, this.takes, this.stop, this.keep, this.shut);
    const places = make("p", "gear-note", t("reviews.write.places"));
    places.id = "review-write-places";
    this.wish.setAttribute("aria-describedby", places.id);
    wish.el.append(places);
    this.area.append(wish.el, this.status, this.room, answers);
    this.el.append(this.open, this.area);
    this.open.addEventListener("click", () => this.unfold());
    this.shut.addEventListener("click", () => this.fold());
    this.ask.addEventListener("click", () => this.write());
    this.stop.addEventListener("click", () => this.halt());
    this.takes.addEventListener("click", () => this.answer(true));
    this.keep.addEventListener("click", () => this.answer(false));
    this.area.addEventListener("keydown", (e) => {
      if (e.key !== "Escape" || this.shut.hidden) return;
      e.preventDefault();
      this.fold();
    });
  }

  /** `chapter`: the one whose text stands on the page in sight; `null`: none does, or a photo is chosen. */
  render(work: PageWork<MadeReview>, chapter: number | null): void {
    if (this.work?.entry.id !== work.entry.id) {
      this.forget();
      this.loadModels();
    }
    this.work = work;
    this.chapter = chapter;
    this.rewrites.open(work.entry.id);
    this.draw();
    if (this.told?.chapter === chapter && isSeen(this.el)) this.takeBack();
  }

  /** Something is being made, or no longer: meanwhile the model has no time. */
  setMaking(on: boolean): void {
    if (on === this.making) return;
    this.making = on;
    this.draw();
  }

  /** Goes to the proposal, or to the wish if there is none. */
  show(): void {
    (this.takes.hidden ? this.wish : this.proposed).focus({ preventScroll: true });
    this.reveal();
  }

  /** Scrolls to the proposal, or to what stands where it comes. */
  private reveal(): void {
    this.area.scrollIntoView({ block: "nearest" });
  }

  /** The review is gone, or its account closed. */
  forget(): void {
    this.rewrites.open(null);
    this.waiting = nothing();
    this.work = this.chapter = this.asked = null;
    this.takeBack();
    // Also out of sight nothing of it stays.
    this.wish.value = "";
    for (const one of [this.status, this.proposed]) one.textContent = "";
    this.el.hidden = true;
  }

  private takeBack(): void {
    this.told?.takeBack();
    this.told = null;
  }

  private loadModels(): void {
    books.models().then(
      (models) => {
        this.models = models;
        this.draw();
      },
      // The core says it when a text is asked for.
      () => undefined,
    );
  }

  // --- what is pressed --------------------------------------------------------------------

  private unfold(): void {
    if (this.chapter === null) return;
    this.waiting.opened.add(this.chapter);
    // One may have been installed meanwhile.
    if (this.models?.used.writer == null) this.loadModels();
    this.draw();
    this.wish.focus({ preventScroll: true });
    this.reveal();
  }

  private fold(): void {
    if (this.chapter === null) return;
    this.waiting.opened.delete(this.chapter);
    this.rewrites.drop(String(this.chapter));
    this.draw();
    this.open.focus({ preventScroll: true });
  }

  private write(): void {
    const { chapter } = this;
    if (chapter === null || !this.shown(chapter).can || this.ask.hidden) return;
    this.asked = chapter;
    this.rewrites.ask(String(chapter), chapter, typedWish(this.wish.value));
    this.wish.focus({ preventScroll: true });
    // The room for the proposal came just now, and "Abbrechen" is below it.
    this.reveal();
  }

  private halt(): void {
    if (this.chapter !== null) this.rewrites.stop(String(this.chapter)).catch((e) => this.host.showError(e));
  }

  /** Takes the proposal over, or not: then another one can be asked for. In the field of the text Strg+Z would be for what is typed there. */
  private answer(takes: boolean): void {
    const { chapter } = this;
    const rewrite = chapter === null ? undefined : this.rewrites.at(String(chapter));
    if (chapter === null || rewrite?.state !== "proposal") return;
    this.rewrites.drop(String(chapter));
    if (takes) {
      this.waiting.opened.delete(chapter);
      this.take(rewrite.text);
    }
    this.draw();
    (takes ? this.open : this.wish).focus({ preventScroll: true });
  }

  /** The model began, was told to stop, or is done. */
  private changed(): void {
    this.draw();
    const { asked, work } = this;
    if (this.rewrites.busy() || asked === null || work === null) return;
    const rewrite = this.rewrites.at(String(asked));
    const isThere = this.chapter === asked && isSeen(this.el);
    if (rewrite === undefined || rewrite.state === "stopped" || isThere) return;
    this.takeBack();
    const text = t(rewrite.state === "proposal" ? "reviews.write.news.ready" : "reviews.write.news.none", { what: chapterName(work.made, asked) });
    this.told = { chapter: asked, takeBack: this.host.tell(text, work.entry.id, asked) };
  }

  // --- what is shown ------------------------------------------------------------------------

  private shown(chapter: number) {
    const rewrite = this.rewrites.at(String(chapter));
    const held = heldUp(this.making, this.models, this.rewrites.busy());
    return writing(rewrite, {
      lock: held === null ? "" : t(`reviews.write.${held}`),
      why: rewrite?.state === "failed" ? this.reason(rewrite.error) : "",
      unchecked: this.waiting.unchecked.has(chapter),
    });
  }

  /** Everything is changed in place, as in all of the side bar. */
  private draw(): void {
    const { chapter } = this;
    this.el.hidden = chapter === null;
    if (chapter === null) return;
    const focused = document.activeElement;
    const { says, buttons, can, room, text } = this.shown(chapter);
    const isOpen = room !== null || this.waiting.opened.has(chapter);
    this.open.hidden = isOpen;
    this.area.hidden = !isOpen;
    const wish = this.waiting.wishes.get(chapter) ?? "";
    if (this.wish.value !== wish) this.wish.value = wish;
    // Not `disabled`: that would take the cursor away after Enter.
    this.wish.readOnly = buttons !== "ask";
    if (this.status.textContent !== says) this.status.textContent = says;
    this.room.hidden = room === null;
    this.proposed.classList.toggle("gear-note", text === null);
    if (this.proposed.textContent !== (text ?? room)) this.proposed.textContent = text ?? room;
    this.ask.hidden = this.shut.hidden = buttons !== "ask";
    this.takes.hidden = this.keep.hidden = buttons !== "take";
    this.stop.hidden = buttons !== "stop";
    // Greyed out it would lose the focus.
    for (const [one, is] of [[this.ask, buttons === "ask"], [this.stop, buttons === "stop"]] as const) one.setAttribute("aria-disabled", String(is && !can));
    const lost = focused !== null && this.area.contains(focused) && focused.closest("[hidden]") !== null;
    // An Enter meant for "Abbrechen" a moment ago must not ask once more, as it does in the wish.
    if (lost && isOpen) (buttons === "ask" ? this.shut : this.wish).focus({ preventScroll: true });
  }

  private reason(error: unknown): string {
    const { reasons } = this.waiting;
    const known = reasons.get(error);
    if (known !== undefined) return known;
    const { code } = error as { code?: unknown };
    const fault = typeof code === "string" ? writeFault(code) : null;
    const reason = fault === null ? this.host.describeError(error) : t(`reviews.write.${fault}`, { most: WISH_CHARS });
    reasons.set(error, reason);
    return reason;
  }
}
