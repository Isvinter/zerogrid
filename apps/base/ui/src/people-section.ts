/** One kind of cards under "Personen": those with "Wer ist das?", or those with "Ist das Emma?". */
import { button, make } from "./gear-form";
import { t } from "./i18n";
import type { AnySlot } from "./people-board";
import { say, type GroupCard, type QuestionCard } from "./people-cards";
import { leftLine } from "./people-logic";

export type Kind = AnySlot["kind"];
export type AnyCard = GroupCard | QuestionCard;

/** So many cards of a kind are there at first: the questions are not to be far below the groups. */
export const FEW = { group: 3, question: 6 };

/** Nobody has the focus, or something that cannot be seen. */
export function isLost(): boolean {
  const focused = document.activeElement;
  return focused === null || focused === document.body || focused.getClientRects().length === 0;
}

/** A heading with the number of those that wait, the cards, and a button for more of them. */
export class Section {
  readonly el = make("section", "people-section");
  readonly cards = make("div", "people-cards");
  readonly more = button("", t("people.more"));
  private readonly left = make("span", "people-left");
  all = false;

  constructor(
    readonly kind: Kind,
    title: string,
  ) {
    this.el.id = `people-${kind}s`;
    this.more.id = `people-${kind}s-more`;
    const heading = make("h2", "", title);
    heading.id = `${this.el.id}-title`;
    this.el.setAttribute("aria-labelledby", heading.id);
    const head = make("header");
    head.append(heading, this.left);
    this.el.append(head, this.cards, this.more);
  }

  draw(wanted: AnyCard[], all: number, left: number): void {
    this.el.hidden = left === 0;
    say(this.left, leftLine(left));
    this.more.hidden = wanted.length >= all;
    const there = new Set<Element>(wanted.map(({ el }) => el));
    // Before others come: a card that is moved would lose the focus.
    for (const el of [...this.cards.children]) if (!there.has(el)) el.remove();
    let before = this.cards.firstElementChild;
    for (const { el } of wanted) {
      if (el === before) before = before.nextElementSibling;
      else this.cards.insertBefore(el, before);
    }
  }
}
