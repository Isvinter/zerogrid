/**
 * The "⋯" of a chapter or a day in the list of a review. Where something is to be
 * chosen, a second menu takes the place of the first. What a row offers and which
 * change that is says `review-list-logic.ts`.
 */
import { closeMenu, menuAt, openMenu, type BarAction } from "./action-bar";
import { ACTIVITIES, type Activity, type ReviewList } from "./api";
import { t } from "./i18n";
import * as logic from "./review-list-logic";

export interface ListMenuHost {
  /** The list in sight. */
  list(): ReviewList;
  /** The sport of a tour; `null` if the page does not know it. */
  sportOf(tour: string): Activity | null;
  change(step: logic.ListStep): void;
  /** Puts the chapter `next` into the one before it. */
  join(chapter: string, next: string): void;
  rename(key: string): void;
  leaveOut(key: string): void;
  changeSport(tours: string[], sport: Activity): void;
  /** Gets the focus when the menu closes and its row is gone. */
  fallback(): HTMLElement | null;
}

export class ListMenu {
  /** The menu that is open, and what there was to choose. */
  private open: { key: string; anchor: HTMLElement; choice: string } | null = null;

  constructor(private readonly host: ListMenuHost) {}

  toggle(key: string, anchor: HTMLElement): void {
    if (menuAt(anchor)) closeMenu(anchor);
    else this.show(key, anchor, this.actions(key, anchor));
  }

  close(): void {
    if (this.open !== null) closeMenu(this.open.anchor);
    this.open = null;
  }

  /** The list is another one: a menu that would offer something else now goes. */
  follow(): void {
    if (this.open !== null && (!menuAt(this.open.anchor) || this.choice(this.open.key) !== this.open.choice)) this.close();
  }

  private show(key: string, anchor: HTMLElement, items: BarAction[]): void {
    if (items.length === 0) return;
    openMenu(anchor, items, () => this.host.fallback());
    this.open = { key, anchor, choice: this.choice(key) };
  }

  private choice(key: string): string {
    const list = this.host.list();
    const { chapters, own } = logic.targetsOf(list, key);
    return JSON.stringify([logic.offersOf(list, key, this.host.sportOf), chapters.map(({ id, title }) => [id, title]), own, logic.dayOf(list, key)?.what]);
  }

  private actions(key: string, anchor: HTMLElement): BarAction[] {
    const { host } = this;
    const list = host.list();
    const further = (items: () => BarAction[]) => () => this.show(key, anchor, items());
    const tours = logic.sportsOf(logic.dayOf(list, key), host.sportOf);
    const offers: Record<logic.Offer, () => Omit<BarAction, "id">> = {
      rename: () => ({ label: t("reviews.list.rename"), run: () => host.rename(key) }),
      join: () => this.join(list, logic.chapterOf(key)!),
      move: () => ({ label: t("reviews.list.move"), run: further(() => this.targets(key)) }),
      split: () => ({ label: t("reviews.list.split"), run: () => host.change(logic.split(key)) }),
      kind: () => ({ label: t("reviews.list.kind"), run: further(() => this.kinds(key)) }),
      sport: () => ({ label: t(`reviews.list.sport.${tours.length === 1 ? "one" : "many"}`), run: further(() => this.sports(tours)) }),
      leave_out: () => ({ label: t("reviews.list.leave_out"), danger: true, run: () => host.leaveOut(key) }),
    };
    return logic.offersOf(list, key, host.sportOf).map((id) => ({ id, ...offers[id]() }));
  }

  private join(list: ReviewList, chapter: string): Omit<BarAction, "id"> {
    const { next, fits } = logic.nextToJoin(list, chapter)!;
    const action = { label: t("reviews.list.join"), run: () => this.host.join(chapter, next.id) };
    return fits ? action : { ...action, disabled: t("reviews.list.join.long") };
  }

  private targets(key: string): BarAction[] {
    const { chapters, own } = logic.targetsOf(this.host.list(), key);
    const into = (to: string | null) => () => this.host.change(logic.move(key, to));
    const items = chapters.map(({ id, title, when }) => ({ id: `to-${id}`, label: `${title} (${when})`, run: into(id) }));
    return own ? [...items, { id: "to-own", label: t("reviews.list.move.own"), run: into(null) }] : items;
  }

  private kinds(key: string): BarAction[] {
    const what = logic.dayOf(this.host.list(), key)?.what;
    const others = logic.KINDS.filter((kind) => kind !== what);
    return others.map((kind) => ({ id: `kind-${kind}`, label: t(`reviews.list.kind.${kind}`), run: () => this.host.change(logic.callKind(key, kind)) }));
  }

  private sports(tours: string[]): BarAction[] {
    const others = ACTIVITIES.filter((sport) => tours.some((tour) => this.host.sportOf(tour) !== sport));
    return others.map((sport) => ({ id: `sport-${sport}`, label: t(`activity.${sport}`), run: () => this.host.changeSport(tours, sport) }));
  }
}
