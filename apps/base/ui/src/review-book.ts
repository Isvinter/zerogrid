/**
 * A finished review in place of the map: its pages (`review-pages.ts`), what can be
 * changed beside them (`review-edit.ts`), its PDF and its copies.
 */
import { save } from "@tauri-apps/plugin-dialog";
import { reviews, type OpenReview, type ReviewEntry } from "./api";
import { CopyDialog } from "./calendar-copy";
import { t } from "./i18n";
import type { FlushResult } from "./notes";
import { codeOf, PageEdits } from "./page-edits";
import { ReviewEditor } from "./review-edit";
import { openerOf, reviewKind, textName, type TextKey } from "./review-edit-logic";
import { printNotes, reviewTitle } from "./review-logic";
import { ReviewPages, ReviewPanel, type MadeWork } from "./review-pages";
import { StoredPdf } from "./stored-pdf";

export interface ReviewBookHost {
  /** The review of the page, whatever is in sight. */
  shown(): OpenReview | null;
  /** Its pages are in sight. */
  hasPages(): boolean;
  /** Reads one after the changes of its list. */
  read(id: string): Promise<OpenReview>;
  /** Shows one. */
  open(id: string): Promise<void>;
  /** Shows one as it is after a change. */
  changed(review: OpenReview): void;
  /** For the self-test: where to save a file of this name; `undefined`: the dialog is to ask. */
  autoSave(name: string): string | null | undefined;
  gone(e: unknown): boolean;
  describeError(e: unknown): string;
  showError(e: unknown): void;
  showMessage(text: string): void;
  /** Says what did not work, to someone who is elsewhere. */
  tellElsewhere(entry: ReviewEntry, text: string): void;
  /** Says what came by itself, with a button; what it returns takes the text back. */
  tell(text: string, action: { label: string; run: () => Promise<void> }): () => void;
}

/** The review with its pages, or `null` while it is not finished. */
const madeOf = (review: OpenReview | null): MadeWork | null =>
  review === null || review.made === null ? null : { entry: review.entry, undo: review.undo, made: review.made };

export class ReviewBook {
  /** All that answers with a finished review goes through it, one after the other. */
  private readonly edits: PageEdits<OpenReview>;
  private readonly panel = new ReviewPanel();
  private readonly editor: ReviewEditor;
  private readonly pages: ReviewPages;
  private readonly pdf: StoredPdf<{ at: number; key: TextKey }>;
  private readonly dialog: CopyDialog;

  constructor(private readonly host: ReviewBookHost) {
    // Not that a review is gone or its account closed: the page shows that already, or is about to.
    const showError = (e: unknown): void => {
      if (!host.gone(e)) host.showError(e);
    };
    this.edits = new PageEdits<OpenReview>({
      open: (id) => host.read(id),
      changed: (review) => this.changed(review),
      reread: (changed) => this.editor.follow(changed),
      failed: (e, review, reopened) => this.notChanged(e, review, reopened),
      gone: (e) => host.gone(e),
      outdated: reviewKind.outdated,
    });
    this.editor = new ReviewEditor({
      edits: this.edits,
      el: this.panel.edit,
      title: this.panel.title,
      chosen: (name) => this.panel.choose(name),
      goTo: (at) => this.pages.goTo(at),
      moved: (at) => this.pages.moved(at),
      showError,
      describeError: (e) => host.describeError(e),
      tell: (text, id, chapter) => host.tell(text, { label: t("books.write.show"), run: () => this.showText(id, chapter) }),
    });
    this.pages = new ReviewPages({
      overlay: this.editor.spots.el,
      turned: (work, at) => {
        this.panel.show(work, at);
        this.editor.show(work, at);
      },
      seen: (work, at) => this.editor.seen(work, at),
      mayTurn: () => this.editor.mayTurn(),
      closed: () => this.editor.close(),
    });
    this.dialog = new CopyDialog("review", {
      copy: async (id, title) => {
        await this.edits.settled(id);
        const { entry } = await reviews.copy(id, title);
        return { id: entry.id, title: reviewTitle(entry) };
      },
      open: (id) => host.open(id),
      tell: (text, isError) => this.editor.tell(text, isError),
      describeError: (e) => host.describeError(e),
    });
    this.pdf = this.pdfButton();
  }

  private pdfButton(): StoredPdf<{ at: number; key: TextKey }> {
    const { host } = this;
    const made = () => madeOf(host.shown())?.made;
    const notes = () => {
      const now = made();
      return now ? printNotes(now) : { blank: "", coarse: "" };
    };
    const name = t("dialog.pdf");
    return new StoredPdf(
      {
        work: () => (host.hasPages() ? (host.shown()?.entry ?? null) : null),
        unstored: (id) => this.editor.unstored(id),
        choose: async (file) => {
          const chosen = host.autoSave(file);
          return chosen !== undefined ? chosen : save({ defaultPath: file, filters: [{ name, extensions: ["pdf"] }] });
        },
        showMessage: (text) => host.showMessage(text),
        showError: (e) => host.showError(e),
      },
      {
        many: "reviews",
        write: (id, print, path) => reviews.pdf(id, print, path),
        fileName: (title) => t("reviews.file", { title }).trim(),
        notes: {
          before: () => [notes().blank, notes().coarse].filter((note) => note !== "").join(" "),
          // The photos that are too coarse are named one by one then.
          after: (print) => (print ? notes().blank : ""),
        },
        textName: (text) => {
          const now = made();
          return now ? textName(now, text) : "";
        },
      },
    );
  }

  /** The pages come into sight, or go. */
  arrange(): void {
    const work = this.host.hasPages() ? madeOf(this.host.shown()) : null;
    if (work !== null) this.pages.show(work);
    else this.pages.close();
  }

  /** The review after the changes asked for so far. */
  read(id: string): Promise<OpenReview> {
    return this.edits.read(id);
  }

  /** Another one is opened: what was said of the PDF of the last one goes. */
  opened(): void {
    this.pdf.clear();
  }

  /** Something is being made, or no longer. */
  setMaking(on: boolean): void {
    this.editor.setMaking(on);
  }

  /** "Kopieren …" */
  askCopy(): void {
    const shown = this.host.shown();
    if (shown === null) return;
    this.editor.commit();
    this.dialog.open(shown.entry.id, shown.entry.title);
  }

  private changed(review: OpenReview): void {
    const shown = this.host.shown();
    this.host.changed(review);
    // Only another look makes a PDF out of date, not that there is nothing to take back any more.
    const looks = (of: OpenReview | null) => of?.made?.pages.map(({ key }) => key).join();
    if (shown?.entry.id === review.entry.id && looks(shown) !== looks(review)) this.pdf.changed(review.entry.id);
  }

  private notChanged(e: unknown, { entry }: OpenReview, reopened: boolean): void {
    const text = this.host.describeError(e);
    if (!this.host.hasPages() || this.host.shown()?.entry.id !== entry.id) this.host.tellElsewhere(entry, text);
    else this.editor.tell(reopened && codeOf(e) === reviewKind.outdated ? `${text} ${t("reviews.edit.reopened")}` : text, true);
  }

  /** Leafs to the beginning of a chapter, from wherever one is. */
  private async showText(id: string, chapter: number): Promise<void> {
    await this.host.open(id);
    const work = this.host.hasPages() ? madeOf(this.host.shown()) : null;
    const at = work?.entry.id === id ? openerOf(work.made, chapter) : null;
    if (at === null) return;
    this.editor.choose(null);
    this.pages.goTo(at);
    this.editor.showWriting();
  }

  /** Like `CalendarView.flush`: the changes on their way, and what is being typed. */
  flush(timeoutMs: number): Promise<FlushResult> {
    this.editor.commit();
    return this.edits.flush(timeoutMs);
  }

  newEdits(): number {
    return this.editor.newEdits();
  }

  /** `id` is deleted; without one, the account changes. */
  forget(id?: string): void {
    this.pdf.stop(id);
    this.edits.forget(id);
    if (id === undefined || this.host.shown()?.entry.id === id) this.editor.forget();
    if (id !== undefined) return;
    this.pages.forget();
    this.panel.reset();
    this.dialog.reset();
  }
}
