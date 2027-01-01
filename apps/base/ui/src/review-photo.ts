/** A photo of an unfolded day in large, over the list of the review. The arrows leaf through that day. */
import type { DayPhoto } from "./api";
import { make } from "./gear-form";
import { t } from "./i18n";
import { LargePhoto, say } from "./large-photo";
import { dateLine, neighbour } from "./library-logic";
import type { Unfolded } from "./review-day-photos";
import { pictureAt, pictureName } from "./review-pictures";

export class ReviewPhoto extends LargePhoto<DayPhoto> {
  private day: Unfolded | null = null;
  /** Said with each photo, as several can be of the same minute, or have no time. */
  private readonly at = make("span", "unseen");
  private readonly note = make("p", "zg-status");

  /** `back`: the view over this day closed; `focus`: it is to go to the small picture of `photo`. */
  constructor(
    private readonly pane: HTMLElement,
    below: readonly HTMLElement[],
    private readonly back: (day: Unfolded, photo: DayPhoto, focus: boolean) => void,
  ) {
    super("review", below);
    this.date.before(this.at);
    this.note.setAttribute("role", "status");
    this.note.dataset.state = "error";
    this.note.hidden = true;
    this.el.append(this.note);
  }

  show(day: Unfolded, photo: DayPhoto): void {
    this.day = day;
    // In the page only meanwhile: that of "Fotos" is the one to be found there.
    this.pane.append(this.el);
    this.open(photo);
  }

  /** The list is another one; `isThere`: the day is still unfolded. */
  follow(isThere: (day: Unfolded) => boolean): void {
    const { day, hit } = this;
    if (day === null || hit === null) return;
    const now = isThere(day) ? day.photos?.find(({ id, tour }) => id === hit.id && tour === hit.tour) : undefined;
    if (now === undefined) this.close(true);
    else {
      this.sayAt(now);
      this.drawArrows(now);
    }
  }

  protected neighbour(hit: DayPhoto, by: 1 | -1): DayPhoto | null {
    return neighbour(this.day?.photos ?? [], hit, by);
  }

  protected nameOf(hit: DayPhoto): string {
    return pictureName(hit, this.day?.photos ?? []);
  }

  private sayAt(hit: DayPhoto): void {
    say(this.at, pictureAt(hit, this.day?.photos ?? []));
  }

  protected turned(hit: DayPhoto): void {
    this.sayAt(hit);
    say(this.date, dateLine(hit));
    say(this.note, "");
  }

  protected pictureTold(): void {
    say(this.note, this.picture.state === "failed" ? t("library.large.failed") : "");
  }

  protected closed(hit: DayPhoto, focus: boolean): void {
    const day = this.day!;
    this.day = null;
    this.el.remove();
    this.back(day, hit, focus);
  }
}
