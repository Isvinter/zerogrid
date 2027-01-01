/**
 * What stands above the chapters in the list of a review: words that found no place, that
 * tours or photos changed, that tours stand out, and the hints of the core.
 */
import type { OpenReview } from "./api";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import type { LostWords } from "./review-edits";
import { suspectsText } from "./review-list-logic";
import { sentence } from "./review-logic";

export interface NoticesHost {
  renew(): void;
  check(): void;
  /** The lost words have been read. */
  dismiss(): void;
}

function notice(id: string, does: string, label: string, run: () => void): HTMLElement {
  const box = make("div", "book-said review-notice");
  box.id = id;
  box.hidden = true;
  const act = button(does, label);
  act.addEventListener("click", run);
  box.append(make("div"), act);
  return box;
}

/** Other words replace what stood there. The same ones stay: they may be marked to be copied, or being read out. */
function fill(el: Element, lines: HTMLElement[]): void {
  const words = (all: Iterable<Element>) => JSON.stringify([...all].map((line) => line.textContent));
  if (words(el.children) !== words(lines)) el.replaceChildren(...lines);
}

/** What is told in a notice; without anything it goes. */
function tell(box: HTMLElement, told: HTMLElement[]): void {
  box.hidden = told.length === 0;
  fill(box.firstElementChild!, told);
}

/** The words by themselves, so that a click marks them to be copied. */
function lostLine({ title, text }: LostWords): HTMLElement {
  const line = make("p", "", `${t("reviews.list.lost", { title })} `);
  line.append(make("span", "review-lost-words", text));
  return line;
}

const some = (told: string): HTMLElement[] => (told === "" ? [] : [make("span", "", told)]);

export class ReviewListNotices {
  /** Belongs to the head: also who scrolled far down has to see it. */
  readonly lost: HTMLElement;
  /** What scrolls with the chapters. */
  readonly above: readonly HTMLElement[];
  private readonly outdated: HTMLElement;
  private readonly suspects: HTMLElement;
  private readonly hints = make("div", "book-hints");

  constructor(host: NoticesHost) {
    this.lost = notice("review-lost", "review-lost-hide", t("reviews.list.lost.hide"), () => host.dismiss());
    this.lost.setAttribute("role", "status");
    this.outdated = notice("review-outdated", "review-renew", t("reviews.list.renew"), () => host.renew());
    this.suspects = notice("review-suspects", "review-check", t("reviews.list.check"), () => host.check());
    this.above = [this.outdated, this.suspects, this.hints];
  }

  show({ entry, remarks, list }: OpenReview, lost: readonly LostWords[]): void {
    if (list === null) return;
    tell(this.lost, lost.map(lostLine));
    tell(this.outdated, some(list.outdated ? t("reviews.list.outdated") : ""));
    tell(this.suspects, some(suspectsText(list.suspects)));
    // Of one that was begun the side bar tells why it waits.
    const told = [...(entry.stage === "draft" ? remarks : []), ...list.hints].map(sentence);
    fill(this.hints, told.map((hint) => make("p", "", hint)));
  }

  /** Whether another new list can be asked for. */
  rest(rests: boolean): void {
    this.outdated.inert = rests;
  }

  clear(): void {
    this.hints.replaceChildren();
    tell(this.lost, []);
  }
}
