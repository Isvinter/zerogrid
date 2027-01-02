/** Leafing through a finished review, and what stands beside the page in sight. */
import { reviewPageUrl, type MadeReview } from "./api";
import { make } from "./gear-form";
import type { PageWork } from "./page-kind";
import { PageTurner, type TurnerHost } from "./page-turner";
import { say } from "./people-cards";
import { pageHints } from "./review-logic";

/** A review that is finished. */
export type MadeWork = PageWork<MadeReview>;

export class ReviewPages extends PageTurner<MadeWork> {
  constructor(host: TurnerHost<MadeWork>) {
    const leaves = {
      id: ({ entry }: MadeWork) => entry.id,
      parts: ({ made }: MadeWork) => made.pages,
      url: ({ entry, made }: MadeWork, at: number, width: number) => reviewPageUrl(entry.id, at, made.pages[at]!.key, width),
      label: ({ made }: MadeWork, at: number) => made.pages[at]?.name ?? "",
      single: () => true,
      leftOut: ({ made }: MadeWork, at: number) => made.pages[at]?.empty === true,
    };
    super("review", leaves, host);
  }
}

/** The name of the page in sight, what can be changed on it, and what to know of it. */
export class ReviewPanel {
  private shown: { work: MadeWork; at: number } | null = null;
  /** What is chosen on the page; `null`: nothing. */
  private chosen: string | null = null;
  readonly title = document.getElementById("review-sheet-title")!;
  /** For what can be changed on the page (`review-edit.ts`). */
  readonly edit = document.getElementById("review-edit")!;
  private readonly hints = document.getElementById("review-hints")!;

  show(work: MadeWork, at: number): void {
    this.shown = { work, at };
    this.render();
  }

  /** Something is chosen on the page, or nothing any more. */
  choose(name: string | null): void {
    this.chosen = name;
    this.render();
  }

  /** Another account is open, or none. */
  reset(): void {
    this.shown = this.chosen = null;
    say(this.title, "");
    this.hints.replaceChildren();
  }

  private render(): void {
    const page = this.shown?.work.made.pages[this.shown.at];
    if (page === undefined) return;
    const { chosen } = this;
    say(this.title, chosen === null || page.page === "cover" ? (chosen ?? page.name) : `${chosen} · ${page.name}`);
    const hints = pageHints(page);
    this.hints.hidden = hints.length === 0 || chosen !== null;
    const had = [...this.hints.children].map(({ textContent }) => textContent);
    if (had.join("\n") !== hints.join("\n")) this.hints.replaceChildren(...hints.map((hint) => make("li", "", hint)));
  }
}
