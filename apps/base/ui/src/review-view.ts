/**
 * The reviews of the area "Kreativ": what a review has beyond `creative-work.ts`.
 * The way to a new one is `review-new.ts`. As long as there is no book its list lies
 * in place of the map (`review-list.ts`), a finished one is leafed through there
 * (`review-pages.ts`).
 */
import { save } from "@tauri-apps/plugin-dialog";
import type { BarAction } from "./action-bar";
import { books, reviewPageUrl, reviews, type Activity, type OpenReview, type ReviewEntry, type RunningReview } from "./api";
import { isGone, type BookKind } from "./books-logic";
import type { CreativeList } from "./creative-list";
import { WorkView, type WorkHost } from "./creative-work";
import { currentLocale, t } from "./i18n";
import type { FlushResult } from "./notes";
import { PdfButton } from "./pdf-button";
import { ReviewEdits, type LostWords } from "./review-edits";
import { ReviewList } from "./review-list";
import { sportQuestion } from "./review-list-logic";
import { printNotes, progressText, reviewFacts, reviewTitle, sentence, speakWith } from "./review-logic";
import { ReviewNew } from "./review-new";
import { ReviewPages, showHints, type MadeWork } from "./review-pages";
import type { Section } from "./shell";
import { hasMoved } from "./tour-sports";

export interface ReviewHost extends WorkHost {
  /** Its text for the user, to be shown elsewhere. */
  describeError(e: unknown): string;
  /** The sport of a tour; `null` if the list of the tours does not have it. */
  sportOf(tour: string): Activity | null;
  /** The title of a tour; `null` if the list of the tours does not have it. */
  titleOf(tour: string): string | null;
  /** Changes the tours themselves and says what came of it; resolves to whether any was changed. */
  changeSports(tours: string[], sport: Activity): Promise<boolean>;
  /** Shows "Touren prüfen"; "‹" of it calls `back`. */
  checkTours(back: () => void): void;
}

/** Pixels of a cover in the list: the least the core draws (`review://`). */
const COVER_PX = 200;
/** So long a list may take to open without a word: names from the maps and what changed take some seconds. */
const GATHER_MS = 300;

speakWith(t, currentLocale);

/** The reviews of the core. */
const core = {
  overview: async () => {
    const { reviews: entries, running } = await reviews.overview();
    return { entries, running };
  },
  remarks: async (id: string) => (await reviews.remarks(id)).map(sentence),
  cancel: reviews.cancel,
  resume: reviews.resume,
  delete: reviews.delete,
};

const told = (open: OpenReview): OpenReview => ({ ...open, remarks: open.remarks.map(sentence) });

/** The review with its pages, or `null` while it is not finished. */
const madeOf = ({ entry, made }: OpenReview): MadeWork | null => (made === null ? null : { entry, made });

export class ReviewView extends WorkView<ReviewEntry, RunningReview, OpenReview> {
  /** For the self-test only: where to save a file of this name, instead of the dialog. */
  autoSave: ((name: string) => string | null) | null = null;

  override readonly beginsAnytime = true;
  /** For what nobody waits for any more. */
  private readonly log: (e: unknown) => void;
  private readonly newReview: ReviewNew;
  private readonly chapters: ReviewList;
  /** All that answers with a list goes through it, one after the other. */
  private readonly edits: ReviewEdits;
  private readonly pages: ReviewPages;
  private readonly pdf: PdfButton;
  /** Counts the accounts. */
  private accounts = 0;
  /** A draft with the list of a finished one is on its way. */
  private changing = false;
  /** What was said of a change to who had left its list. */
  private elsewhere = "";
  /** Counts what was told of words and changes that are not stored. */
  private faults = 0;

  constructor(
    works: CreativeList,
    private readonly page: ReviewHost,
  ) {
    super("review", "creative-review", "creative-review-new", core, works, page);
    const host = page;
    this.log = (e) => void host.describeError(e);
    this.newReview = new ReviewNew({
      composed: (id) => {
        // What was wrong before is not any more.
        host.showMessage("");
        return this.act(() => this.open(id));
      },
      showError: (e) => host.showError(e),
      log: this.log,
    });
    this.edits = new ReviewEdits({
      open: async (id) => told(await reviews.open(id)),
      edit: async (id, edit) => told(await reviews.edit(id, edit)),
      renew: async (id) => told(await reviews.renew(id)),
      changed: (review) => this.changed(review),
      failed: (e, review) => this.notChanged(e, review),
      gone: (e) => isGone(e) || hasMoved(e),
      renewing: (id) => this.shownId() === id && this.chapters.follow(),
      titleField: (id, chapter) => this.chapters.titleField(id, chapter),
      lost: (review, words) => this.hasLost(review, words),
    });
    this.chapters = new ReviewList({
      edits: this.edits,
      make: (id) => this.makeBook(id),
      models: () => books.models(),
      photos: (id, at) => reviews.dayPhotos(id, at),
      photosFailed: (e) => {
        const text = host.describeError(e);
        // The page hears of the other account, or that the review is gone, by itself.
        if (!isGone(e) && !hasMoved(e)) this.chapters.tell(text, true);
      },
      sportOf: (tour) => host.sportOf(tour),
      changeSport: (id, tours, sport) => this.changeSport(id, tours, sport),
      check: () => {
        const id = this.shownId();
        if (id !== null) host.checkTours(() => void this.act(() => this.open(id)));
      },
    });
    this.pages = new ReviewPages({
      turned: (work, at) => showHints({ work, at }),
      seen: () => undefined,
      mayTurn: () => true,
      closed: () => undefined,
    });
    const notes = () => {
      const work = this.shown && madeOf(this.shown);
      return work ? printNotes(work.made) : { blank: "", coarse: "" };
    };
    const steps = {
      drawing: () => false,
      ready: () => Promise.resolve(),
      write: ({ id }: { id: string }, print: boolean, path: string) => reviews.pdf(id, print, path),
    };
    this.pdf = new PdfButton(
      "reviews",
      {
        work: () => (this.hasPages() ? (this.shown?.entry ?? null) : null),
        choose: async (name) =>
          this.autoSave ? this.autoSave(name) : save({ defaultPath: name, filters: [{ name: t("dialog.pdf"), extensions: ["pdf"] }] }),
        showMessage: (text) => host.showMessage(text),
        showError: (e) => host.showError(e),
      },
      steps,
      (title) => t("reviews.file", { title }).trim(),
      {
        before: () => [notes().blank, notes().coarse].filter((note) => note !== "").join(" "),
        // The photos that are too coarse are named one by one then.
        after: (print) => (print ? notes().blank : ""),
      },
    );
    document.getElementById("reviews-new")!.addEventListener("click", () => {
      host.show("creative-review-new");
      void this.newReview.open();
    });
  }

  /** The list of one without a book is in sight, in place of the map. */
  private hasList(): boolean {
    const kind = this.host.current() === "creative-review" ? this.shownKind() : null;
    return (kind === "draft" || kind === "halted") && this.shown?.list != null;
  }

  /** The list or the pages are in sight, in place of the map. */
  covers(): boolean {
    return this.hasPages() || this.hasList();
  }

  arrange(): void {
    const work = this.hasPages() && this.shown ? madeOf(this.shown) : null;
    if (work !== null) this.pages.show(work);
    else this.pages.close();
    if (this.hasList() && this.shown) this.chapters.show(this.shown);
    else this.chapters.close();
  }

  /** The first time, or if something changed, a list takes some seconds: that is told as in the form. */
  override async open(id: string): Promise<void> {
    const opened = this.opens + 1;
    const wait = window.setTimeout(() => {
      // The form tells it itself.
      if (opened === this.opens && this.host.current() !== "creative-review-new") this.host.showMessage(t("reviews.gathering"));
    }, GATHER_MS);
    try {
      await super.open(id);
    } catch (e) {
      // Another one is opened, or the account is gone: nobody waits for this one.
      if (opened === this.opens) throw e;
      this.log(e);
    } finally {
      window.clearTimeout(wait);
      // Else the words are those of the one opened after it.
      if (opened === this.opens) this.gathered();
    }
  }

  /** Nothing is put together any more that the user waits for. */
  private gathered(): void {
    if (document.getElementById("message")!.textContent === t("reviews.gathering")) this.host.showMessage("");
  }

  override setActive(section: Section): void {
    const { opens } = this;
    super.setActive(section);
    // One still being opened was given up.
    if (opens !== this.opens) this.gathered();
    if (section !== "creative-review-new") this.newReview.leave();
  }

  override reset(): void {
    super.reset();
    this.gathered();
    this.newReview.reset();
  }

  /** Something is being made, and `why` tells so; empty: nothing any more. */
  setBusy(why: string): void {
    this.chapters.setBusy(why);
  }

  /** Not before the list is stored as it is shown: the book is made from that, and nothing more comes into it. */
  protected override async resume(id: string, plain: boolean): Promise<void> {
    const { accounts, faults } = this;
    const goesOn = this.chapters.starts(id);
    try {
      const isStored = await this.edits.stored(id);
      if (accounts !== this.accounts) return;
      if (isStored) await super.resume(id, plain);
      // What went wrong is told already, unless nobody knows more.
      else if (faults === this.faults) this.chapters.tell(t("reviews.list.unstored"), true);
    } finally {
      goesOn();
    }
  }

  /** The tours themselves are changed, so it is asked before; then the list is another one. */
  private async changeSport(id: string, tours: string[], sport: Activity): Promise<void> {
    const names = tours.map((tour) => this.page.titleOf(tour) ?? "");
    const question = sportQuestion(tours.length, sport, names);
    if (!(this.autoConfirm ? this.autoConfirm(question) : await this.host.confirm(question))) return;
    const { accounts } = this;
    const isChanged = await this.page.changeSports(tours, sport);
    if (isChanged && accounts === this.accounts) await this.edits.renew(id);
  }

  /** That list is in sight. */
  private isListed(id: string): boolean {
    return this.hasList() && this.shownId() === id;
  }

  private notChanged(e: unknown, { entry }: OpenReview): void {
    this.faults++;
    const text = this.page.describeError(e);
    if (this.isListed(entry.id)) this.chapters.tell(text, true);
    else this.tellElsewhere(entry, text);
  }

  private tellElsewhere(entry: ReviewEntry, text: string): void {
    this.elsewhere = t("reviews.list.elsewhere", { title: reviewTitle(entry), text });
    this.host.showMessage(this.elsewhere, "error");
  }

  /** The list itself shows them, as long as there is one. */
  private hasLost({ entry, list }: OpenReview, words: LostWords[]): void {
    this.faults++;
    if (list !== null && this.isListed(entry.id)) return;
    this.tellElsewhere(entry, words.map(({ title, text }) => `${t("reviews.list.lost", { title })} ${text}`).join(" · "));
    // Who opens it finds them nowhere else: they stay until something else is said.
    if (list === null) this.elsewhere = "";
  }

  /** Like `CalendarView.flush`: the changes of lists on their way, and what is being typed. */
  flush(timeoutMs: number): Promise<FlushResult> {
    this.chapters.commit();
    return this.edits.flush(timeoutMs);
  }

  newEdits(): number {
    return this.edits.newEdits();
  }

  /** Without a model that judges photos none is asked. */
  private async makeBook(id: string): Promise<void> {
    const { accounts } = this;
    // If nobody knows, the run finds out.
    const plain = await books.models().then(
      ({ used }) => used.judge === null,
      () => false,
    );
    if (accounts === this.accounts) await this.resume(id, plain);
  }

  protected read(id: string): Promise<OpenReview> {
    return this.edits.read(id);
  }

  protected progressOf({ stage, done, total }: RunningReview): string {
    return progressText(stage, done, total);
  }

  protected titleOf(entry: ReviewEntry): string {
    return reviewTitle(entry);
  }

  protected orderedTitle({ asked }: OpenReview): string {
    return asked.order.title;
  }

  protected factsOf(entry: ReviewEntry, kind: BookKind): string {
    return reviewFacts(entry, kind);
  }

  protected coverUrl(id: string, key: string): string {
    return reviewPageUrl(id, 0, key, COVER_PX);
  }

  protected actions({ entry, made }: OpenReview): BarAction[] {
    if (made === null) return [];
    return [{ id: "list", label: t("reviews.list.change"), run: () => void this.act(() => this.changeList(entry.id)) }];
  }

  /** A new draft with the list of this one, which stays as it is. */
  private async changeList(id: string): Promise<void> {
    if (this.changing) return;
    this.changing = true;
    const { opens } = this;
    try {
      const draft = await reviews.changeList(id).catch((e: unknown) => {
        if (opens === this.opens) throw e;
        this.log(e);
        return null;
      });
      // Who went elsewhere meanwhile finds it in the list.
      if (draft !== null && opens === this.opens) await this.open(draft);
    } finally {
      this.changing = false;
    }
  }

  protected opened(_review: OpenReview, other: boolean): void {
    // Who is back has seen it.
    if (this.elsewhere !== "" && document.getElementById("message")!.textContent === this.elsewhere) this.host.showMessage("");
    this.elsewhere = "";
    if (other) this.pdf.clear();
  }

  protected forget(id?: string): void {
    this.pdf.stop(id);
    this.edits.forget(id);
    if (id !== undefined) return;
    this.accounts++;
    this.pages.forget();
    this.chapters.forget();
    showHints(null);
  }
}
