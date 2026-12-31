/** Leafing through a finished review, and what is told of its pages beside it. */
import { reviewPageUrl, type MadeReview } from "./api";
import { make } from "./gear-form";
import { PageTurner, type TurnerHost } from "./page-turner";
import { pageHints } from "./review-logic";

/** A review that is finished. */
export interface MadeWork {
  entry: { id: string };
  made: MadeReview;
}

export class ReviewPages extends PageTurner<MadeWork> {
  constructor(host: TurnerHost<MadeWork>) {
    const leaves = {
      id: ({ entry }: MadeWork) => entry.id,
      parts: ({ made }: MadeWork) => made.pages,
      url: ({ entry, made }: MadeWork, at: number, width: number) => reviewPageUrl(entry.id, at, made.pages[at]!.key, width),
      label: ({ made }: MadeWork, at: number) => made.pages[at]?.name ?? "",
      single: () => true,
      leftOut: () => false,
    };
    super("review", leaves, host);
  }
}

/** The hints of the page in sight; `null`: there is none. */
export function showHints(shown: { work: MadeWork; at: number } | null): void {
  const page = shown?.work.made.pages[shown.at];
  const hints = page === undefined ? [] : pageHints(page);
  const list = document.getElementById("review-hints")!;
  list.hidden = hints.length === 0;
  list.replaceChildren(...hints.map((hint) => make("li", "", hint)));
}
