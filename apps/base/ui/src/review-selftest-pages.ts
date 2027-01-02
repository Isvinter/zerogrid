/** What the steps share in which a finished review is changed: its pages in sight, and the texts beside them. See `review-selftest-change.ts`. */
import { reviews, type MadeReview, type OpenReview, type ReviewPage, type ReviewPageName, type ReviewText } from "./api";
import { click, seen } from "./books-selftest";
import { until } from "./diagnostics";
import { t } from "./i18n";
import { $, typeInto } from "./messages-selftest-tools";
import { PagesInSight, sightOf, SHOWN_MS } from "./pages-selftest";
import { reviewKind, type TextKey } from "./review-edit-logic";

export const { at, spots, chosen, tiles, said, isTold } = sightOf("review");

/** Where a page stands by what it is. */
export function pageOf({ pages }: MadeReview, name: ReviewPageName): number {
  const on = pages.findIndex(({ page }) => JSON.stringify(page) === JSON.stringify(name));
  if (on < 0) throw new Error(`no page ${JSON.stringify(name)}`);
  return on;
}

/** The pages with photos of a chapter. */
export const photosOf = ({ pages }: Pick<MadeReview, "pages">, chapter: number): number[] =>
  pages.flatMap(({ page }, on) => (typeof page === "object" && "photos" in page && page.photos[0] === chapter ? [on] : []));

export const photosOn = ({ pages }: MadeReview, on: number): (string | null)[] => pages[on]!.fields.map(({ photo }) => photo);

/** The field of a text of the page in sight. */
export const field = (key: TextKey) => $<HTMLInputElement | HTMLTextAreaElement>(`review-edit-${key}`);

/** The user clicks into a field and is at its end. */
export function enter(key: TextKey): void {
  click(field(key));
  field(key).focus();
  field(key).setSelectionRange(field(key).value.length, field(key).value.length);
}

/** Types where the focus is, as the keys do. */
export const keys = (letters: string) => document.execCommand("insertText", false, letters);

export const undone = (what: string) => until(`"${what}" to be told`, () => said() === t("calendars.undone", { what }), SHOWN_MS);

/** A finished review whose pages are in sight. */
export class ReviewInSight extends PagesInSight<MadeReview, OpenReview> {
  constructor(id: string) {
    super(id, "review", reviewKind, (one) => reviews.open(one));
  }

  async text(name: ReviewPageName, what: ReviewText["what"]): Promise<ReviewText> {
    const made = await this.made();
    return textOf(made.pages[pageOf(made, name)]!, what);
  }

  /** Goes to a page, and the buttons beside it are those of the page. */
  async goTo(name: ReviewPageName): Promise<number> {
    const on = pageOf(await this.made(), name);
    await this.go(on);
    return on;
  }

  /** Types another text and stores it with the next click. */
  write(key: TextKey, text: string): Promise<MadeReview> {
    click(field(key));
    typeInto(field(key), text);
    return this.change(() => $("review-sheet-title").focus());
  }
}

/** A page with photos and their place, and another one behind it. */
export function twoPages(made: MadeReview): { on: number; behind: number } {
  const isOne = (page: ReviewPage) => typeof page.page === "object" && "photos" in page.page && textOf(page, "place") !== undefined;
  const on = made.pages.findIndex(isOne);
  const behind = made.pages.findIndex((page, i) => i > on && isOne(page));
  if (on < 0 || behind < 0) throw new Error("no two pages with photos");
  return { on, behind };
}

/** A chapter with a page of at least two photos, and that page. */
export function roomy(made: MadeReview): { chapter: number; on: number } {
  for (let chapter = 0; made.pages.some(({ page }) => JSON.stringify(page) === JSON.stringify({ opener: chapter })); chapter++) {
    const on = photosOf(made, chapter).find((one) => made.pages[one]!.fields.length > 1);
    if (on !== undefined) return { chapter, on };
  }
  throw new Error("no page has two photos");
}

export const textOf = ({ texts }: ReviewPage, what: ReviewText["what"]): ReviewText => texts.find((one) => one.what === what)!;

export const isSeen = (...ids: string[]) => ids.every(seen);
