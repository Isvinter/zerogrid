/**
 * A photo of an unfolded day in large, over the list of the review. The arrows leaf through
 * that day, and the button below it takes it out of the book, or in again.
 */
import type { DayPhoto } from "./api";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import { LargePhoto, say } from "./large-photo";
import { dateLine, neighbour } from "./library-logic";
import { pressOnce } from "./people-cards";
import type { Unfolded } from "./review-day-photos";
import { typing } from "./photos";
import { isTakeKey, pictureAt, pictureName, takeText } from "./review-pictures";

export interface ReviewPhotoHost {
  /** Those of this day that may not be in the book; `null`: it is not unfolded any more. */
  without(day: Unfolded): readonly string[] | null;
  /** `on`: it may be in the book from now on. */
  take(day: Unfolded, photo: DayPhoto, on: boolean): void;
  /** The view over this day closed; `focus`: it is to go to the small picture of `photo`. */
  back(day: Unfolded, photo: DayPhoto, focus: boolean): void;
}

export class ReviewPhoto extends LargePhoto<DayPhoto> {
  private day: Unfolded | null = null;
  /** Said with each photo, as several can be of the same minute, or have no time. */
  private readonly at = make("span", "unseen");
  private readonly note = make("p", "zg-status");
  /** Why a change was not made; the line that says it in the list is below this view. */
  private fault = "";
  /** "Nicht im Buch" */
  private readonly state = make("span");
  private readonly taker = button("review-photo-take", "");

  constructor(
    private readonly pane: HTMLElement,
    below: readonly HTMLElement[],
    private readonly host: ReviewPhotoHost,
  ) {
    super("review", below);
    this.date.before(this.at);
    this.note.setAttribute("role", "status");
    this.note.dataset.state = "error";
    this.note.hidden = true;
    this.taker.setAttribute("aria-keyshortcuts", "Delete");
    this.taker.addEventListener("click", () => this.take());
    const foot = make("footer");
    foot.append(this.state, this.taker);
    pressOnce(foot);
    this.el.append(this.note, foot);
    document.addEventListener("keydown", (e) => {
      if (!this.isOpen || !isTakeKey(e) || e.defaultPrevented || typing(e.target) || document.querySelector("dialog[open]")) return;
      e.preventDefault();
      this.take();
    });
  }

  show(day: Unfolded, photo: DayPhoto): void {
    this.day = day;
    // In the page only meanwhile: that of "Fotos" is the one to be found there.
    this.pane.append(this.el);
    this.open(photo);
  }

  /** The list is another one. */
  follow(): void {
    const { day, hit } = this;
    if (day === null || hit === null) return;
    const now = this.host.without(day) === null ? undefined : day.photos?.find(({ id, tour }) => id === hit.id && tour === hit.tour);
    if (now === undefined) this.close(true);
    else {
      this.sayAt(now);
      this.drawArrows(now);
    }
  }

  /** What came of a change, as the list says it. */
  tell(told: string, isError: boolean): void {
    this.fault = isError ? told : "";
    this.sayNote();
  }

  private isOut(hit: DayPhoto): boolean {
    return this.day !== null && this.host.without(this.day)?.includes(hit.id) === true;
  }

  private take(): void {
    if (this.day !== null && this.hit !== null) this.host.take(this.day, this.hit, this.isOut(this.hit));
  }

  protected neighbour(hit: DayPhoto, by: 1 | -1): DayPhoto | null {
    return neighbour(this.day?.photos ?? [], hit, by);
  }

  protected nameOf(hit: DayPhoto): string {
    return pictureName(hit, this.day?.photos ?? []);
  }

  private sayAt(hit: DayPhoto): void {
    const [at, isOut] = [pictureAt(hit, this.day?.photos ?? []), this.isOut(hit)];
    // The head is read out whenever it changes, what stands below is not. That a photo is in
    // again it does not tell, so the list says that.
    say(this.at, isOut ? t("reviews.list.photo.named_out", { photo: at }) : at);
    this.state.textContent = isOut ? t("reviews.list.photo.is_out") : "";
    this.taker.textContent = takeText(isOut);
    this.taker.title = t("reviews.list.photo.hint", { what: takeText(isOut) });
  }

  protected turned(hit: DayPhoto): void {
    this.sayAt(hit);
    say(this.date, dateLine(hit));
    this.tell("", false);
  }

  protected pictureTold(): void {
    this.sayNote();
  }

  private sayNote(): void {
    say(this.note, this.fault || (this.picture.state === "failed" ? t("library.large.failed") : ""));
  }

  protected closed(hit: DayPhoto, focus: boolean): void {
    const day = this.day!;
    this.day = null;
    this.el.remove();
    this.host.back(day, hit, focus);
  }
}
