/**
 * Changing a finished review: what `page-edit.ts` needs of it. What stands beside the page
 * is `review-parts.ts`, what is only reckoned is in `review-edit-logic.ts`.
 */
import { reviewPhotoUrl, reviews, type MadeReview, type OpenReview, type ReviewChange } from "./api";
import { MOST_TEXT } from "./calendar-logic";
import { make } from "./gear-form";
import { t } from "./i18n";
import { PageEditor } from "./page-edit";
import type { PageEditHost } from "./page-kind";
import { say } from "./people-cards";
import { listsOf, reviewKind, type TextKey } from "./review-edit-logic";
import { sentences } from "./review-logic";
import { ReviewParts } from "./review-parts";
import { ReviewWriter, type ReviewWriterHost } from "./review-texts";

/** As many characters the text of a chapter can have (`reviews/change.rs`). */
const MOST_OF_TEXT = 600;
/** So long a change may take without a word: most are made at once, but the first ones of an older book take seconds. */
const WORKS_MS = 400;

export interface ReviewEditHost extends PageEditHost<OpenReview>, Omit<ReviewWriterHost, "settled"> {}

export class ReviewEditor extends PageEditor<OpenReview, MadeReview, ReviewChange, TextKey> {
  private readonly writer: ReviewWriter;
  /** That something is under way, where afterwards is told what came of it: so nothing moves. */
  private readonly works = make("span", "gear-note review-works");
  private wait: number | undefined;
  /** What came of a change, or of the last one, stands there. */
  private tells = false;

  constructor(host: ReviewEditHost) {
    const writer = new ReviewWriter({
      settled: (id) => host.edits.settled(id),
      describeError: (e) => host.describeError(e),
      showError: (e) => host.showError(e),
      tell: (text, id, chapter) => host.tell(text, id, chapter),
    });
    super(host, {
      one: "review",
      kind: reviewKind,
      fields: [
        { key: "title", label: t("reviews.edit.title"), most: MOST_TEXT },
        { key: "below", label: t("reviews.edit.below"), most: MOST_TEXT },
        { key: "text", label: t("reviews.edit.text"), most: MOST_OF_TEXT, lines: 6 },
        { key: "place", label: t("reviews.edit.place"), most: MOST_TEXT },
      ],
      tools: (boxes, acts) => new ReviewParts(boxes, acts, writer),
      // Not the functions themselves: the self-test puts others in their place.
      edit: async (id, edit) => sentences(await reviews.change(id, edit)),
      undo: async (id) => sentences(await reviews.undo(id)),
      offer: async (id, made, at) => {
        const offer = await reviews.candidates(id, made.pages[at]!.page);
        return { ...offer, lists: listsOf(offer, made, at) };
      },
      photoUrl: reviewPhotoUrl,
    });
    this.writer = writer;
    this.works.setAttribute("role", "status");
    host.el.querySelector(".page-undo")!.append(this.works);
  }

  /** Something is being made, or no longer. */
  setMaking(on: boolean): void {
    this.writer.setMaking(on);
  }

  /** Goes to the text a model wrote for the chapter in sight. */
  showWriting(): void {
    this.writer.show();
  }

  override forget(): void {
    super.forget();
    this.writer.forget();
  }

  protected override say(text: string, isError: boolean): void {
    super.say(text, isError);
    this.tells = text !== "";
    this.showWorks();
  }

  protected override render(): void {
    super.render();
    this.showWorks();
  }

  private showWorks(): void {
    const busy = !this.tells && this.open && this.work !== null && this.host.edits.busy(this.work.entry.id);
    if (busy) this.wait ??= window.setTimeout(() => say(this.works, t("reviews.edit.works")), WORKS_MS);
    else {
      window.clearTimeout(this.wait);
      this.wait = undefined;
      say(this.works, "");
    }
  }
}
