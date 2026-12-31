/** "Als PDF speichern …" on the page of a book, a calendar or a review: the button, its menu and what became of it. */
import { closeMenu, openMenu, type BarAction } from "./action-bar";
import type { SavedPdf } from "./api";
import { PdfSaving, type PdfBook, type PdfSavingHost, type PdfState } from "./book-work";
import { coarseLines, defaultPath, pdfError } from "./books-logic";
import type { Many } from "./creative-list";
import { make } from "./gear-form";
import { t } from "./i18n";

export interface PdfButtonHost {
  /** The finished one whose page is in sight. */
  work(): PdfBook | null;
  /** Where to save a file of this name; `null`: nowhere. */
  choose(name: string): Promise<string | null>;
  showMessage(text: string): void;
  showError(e: unknown): void;
}

/** What is told of the two kinds of PDF beside their names; empty: nothing. */
export interface PdfNotes {
  /** Above the two in the menu. */
  before(): string;
  /** Once one is saved. */
  after(print: boolean): string;
}

export class PdfButton {
  protected readonly saving: PdfSaving;
  protected state: PdfState = null;
  /** The one of which it is said that a PDF was saved. */
  private savedOf: string | null = null;
  /** It was changed since, but another PDF is being saved. */
  private outdated = false;
  private readonly button: HTMLButtonElement;
  private readonly title: HTMLElement;
  protected readonly said: HTMLElement;

  constructor(
    private readonly many: Many,
    private readonly host: PdfButtonHost,
    steps: Pick<PdfSavingHost, "drawing" | "ready" | "write">,
    fileName: (title: string) => string,
    private readonly notes: PdfNotes = { before: () => "", after: () => "" },
  ) {
    const el = <T extends HTMLElement>(name: string) => document.getElementById(`${many.slice(0, -1)}-${name}`) as T;
    this.button = el<HTMLButtonElement>("pdf");
    this.title = el("title");
    this.said = el("saved");
    this.saving = new PdfSaving({
      ...steps,
      ask: ({ title }) => host.choose(defaultPath(fileName(title))),
      changed: (state) => this.show(state),
      saved: (work, saved, print) => this.told(work, saved, print),
      failed: (e) => {
        const error = pdfError(e);
        if (error !== null) host.showError(error);
      },
    });
    this.button.textContent = t("books.pdf");
    this.button.addEventListener("click", () => this.open());
  }

  /** What was said of one goes with it. */
  clear(): void {
    this.savedOf = null;
    this.outdated = false;
    this.said.replaceChildren();
  }

  /** One was changed: a PDF saved of it is not that of it any more. */
  changed(id: string): void {
    if (this.savedOf !== id) return;
    if (this.state === null) this.clear();
    else this.outdated = true;
  }

  /** `id` is deleted; without one, the account changes. */
  stop(id?: string): void {
    this.saving.stop(id);
  }

  private open(): void {
    if (this.button.getAttribute("aria-expanded") === "true") {
      closeMenu(this.button);
      return;
    }
    const begin = (print: boolean) => () => void this.begin(print);
    const items: BarAction[] = [
      { id: "screen", label: t(`${this.many}.pdf.screen`), run: begin(false) },
      { id: "print", label: t(`${this.many}.pdf.print`), run: begin(true) },
    ];
    const note = this.notes.before();
    const head = note === "" ? undefined : make("p", "zg-menu-note", note);
    // Below: above it would cover the title.
    openMenu(this.button, items, undefined, { around: [this.button], head });
  }

  protected async begin(print: boolean): Promise<void> {
    const work = this.host.work();
    if (work !== null) void this.saving.save(work, print);
  }

  private show(state: PdfState): void {
    this.state = state;
    const { button, title } = this;
    const focused = document.activeElement === button;
    button.disabled = state !== null;
    button.textContent = t(state === "draws" ? "books.pdf.drawing" : state === "writes" ? "books.pdf.saving" : "books.pdf");
    if (state === "draws" || state === "writes" || (state === null && this.outdated)) this.clear();
    // Greyed out it loses the focus, and gets it back afterwards.
    if (focused) title.focus({ preventScroll: true });
    if (state === null && document.activeElement === title) button.focus({ preventScroll: true });
  }

  private told({ id, title }: PdfBook, { pages, coarse }: SavedPdf, print: boolean): void {
    if (this.host.work()?.id !== id) {
      this.host.showMessage(t("books.pdf.saved.named", { title: title || t(`${this.many}.no_title`), n: pages }));
      return;
    }
    this.clear();
    this.savedOf = id;
    const said: HTMLElement[] = [make("p", "", t("books.pdf.saved", { n: pages }))];
    const note = this.notes.after(print);
    if (note !== "") said.push(make("p", "", note));
    if (print && coarse.length > 0) {
      const list = make("ul");
      list.append(...coarseLines(coarse).map((line) => make("li", "", line)));
      said.push(make("p", "", t("books.pdf.coarse")), list);
    }
    this.said.replaceChildren(...said);
  }
}
