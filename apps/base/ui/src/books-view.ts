/**
 * The area "Kreativ": the list of photo books, one book with its progress or
 * the reason why it waits, and the way to a new one (`book-new.ts`). The core
 * makes the books, one at a time, whatever area is in sight. A finished one
 * lies open in place of the map (`book-pages.ts`).
 */
import { save } from "@tauri-apps/plugin-dialog";
import { closeMenu, openMenu, type BarAction } from "./action-bar";
import {
  bookPartUrl,
  books,
  isCommandError,
  type BookEntry,
  type BookOrder,
  type BooksOverview,
  type OpenBook,
  type RegionsOverview,
  type RunningBook,
  type SavedPdf,
} from "./api";
import { BookMaps } from "./book-map";
import { BookNew } from "./book-new";
import { BookPages } from "./book-pages";
import { coarseLines, defaultPath, haltText, kindOf, newerRunning, progressText, speakWith } from "./books-logic";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import { icon, ICONS } from "./icons";
import type { MessageAction } from "./incoming";
import type { Choice } from "./message-choose";
import { parentOf, type Section } from "./shell";
import { day } from "./tours";

export interface BooksHost {
  show(section: Section): void;
  current(): Section;
  /** The tours a book can have, newest first. */
  choices(): Promise<Choice[]>;
  showMessage(text: string): void;
  /** Says what came by itself, without taking away a message with a button; what it returns takes the text back. */
  tell(text: string, action: MessageAction): () => void;
  showError(e: unknown): void;
  confirm(text: string): Promise<boolean>;
  /** A book is being made, or no longer. */
  running(on: boolean): void;
  /** The pages of a book come into sight, or go: `hasPages` tells. */
  arrange(): void;
  regions(): Promise<RegionsOverview>;
}

/** Pixels of a cover in the list: twice its size, for dense screens. */
const COVER_PX = 160;

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

speakWith(t);

/** Bar, words and "Abbrechen"; updated in place, so that the button keeps the focus. */
class ProgressBox {
  readonly el = make("div", "book-progress");
  private readonly bar = make("progress");
  private readonly text = make("span");
  private readonly cancel: HTMLButtonElement;

  constructor(id: string, cancel: () => void) {
    this.bar.setAttribute("aria-label", t("books.progress"));
    this.cancel = button(id, t("books.cancel"));
    this.cancel.addEventListener("click", cancel);
    this.el.append(this.bar, this.text, this.cancel);
  }

  update({ stage, done, total }: RunningBook, stopping: boolean): void {
    if (total > 0) {
      this.bar.max = total;
      this.bar.value = done;
    } else {
      this.bar.removeAttribute("value");
    }
    this.text.textContent = stopping ? t("books.stopping") : progressText(stage, done, total);
    this.cancel.disabled = stopping;
  }
}

export class BooksView {
  private entries: BookEntry[] = [];
  private running: RunningBook | null = null;
  /** The running book was told to stop. */
  private stopping = false;
  /** The book whose end is still to be told. */
  private awaited: string | null = null;
  /** The book just ordered, until its page stands. */
  private opening: string | null = null;
  /** The book whose end was told outside its page. */
  private told: { id: string; takeBack: () => void } | null = null;
  /** Why the books wait that did not simply stop, by id. */
  private reasons = new Map<string, string[]>();
  /** The book of the page "Fotobuch". */
  private shown: OpenBook | null = null;
  /** Counts the readings of the list and the openings of a book: only the newest answer counts. */
  private loads = 0;
  private opens = 0;
  /** Counts the changes of the account. */
  private accounts = 0;
  /** Counts the `books:progress`. */
  private steps = 0;
  private section: Section | null = null;
  private readonly inRow = new ProgressBox("books-cancel", () => void this.cancel());
  private readonly onPage = new ProgressBox("book-cancel", () => void this.cancel());
  private readonly form: BookNew;
  private readonly pages = new BookPages();
  private readonly maps: BookMaps;
  /** A PDF is being saved: from the choice of its file on, or already written. */
  private saving: "asks" | "writes" | null = null;

  constructor(private readonly host: BooksHost) {
    this.maps = new BookMaps({ regions: () => host.regions(), drawn: (id) => void this.mapDrawn(id) });
    this.form = new BookNew({
      choices: () => host.choices(),
      showError: (e) => host.showError(e),
      created: (id) => void this.created(id),
    });
    $("books-new").addEventListener("click", () => this.openNew([]));
    $("book-resume").addEventListener("click", () => this.resumeShown(false));
    $("book-resume-plain").addEventListener("click", () => this.resumeShown(true));
    $("book-progress").append(this.onPage.el, make("p", "gear-note", t("books.progress.leave")));
    const more = $("book-more");
    more.innerHTML = icon("more", 18);
    more.title = t("action.more");
    more.setAttribute("aria-label", t("action.more"));
    more.addEventListener("click", () => this.openMore(more));
    const pdf = $("book-pdf");
    pdf.addEventListener("click", () => this.openPdf(pdf));
    this.renderSaving();
  }

  /** "Neues Buch" with these tours ticked. */
  openNew(tours: string[]): void {
    this.begin({ tours });
  }

  private begin(order: Partial<BookOrder>): void {
    if (this.running !== null) {
      this.host.show("creative");
      this.host.showMessage(t("books.busy"));
      return;
    }
    this.host.show("creative-new");
    void this.form.open(order);
  }

  /** Shows the book; its progress if it is the one being made. */
  async open(id: string): Promise<void> {
    const opened = ++this.opens;
    const book = await books.open(id);
    if (opened !== this.opens) return;
    if (this.shown?.entry.id !== id) {
      $<HTMLDetailsElement>("book-remarks").open = false;
      $("book-saved").replaceChildren();
    }
    this.shown = book;
    this.renderBook();
    if (book.maps.length > 0) this.maps.draw(id);
    if (this.told?.id === id) this.told.takeBack();
    const comes = this.host.current() !== "creative-book";
    if (comes) this.host.show("creative-book");
    // Also if a button went with the redraw that had the focus.
    const focused = document.activeElement;
    if (comes || focused === null || focused === document.body || focused.closest("[hidden]") !== null) {
      $("book-title").focus({ preventScroll: true });
    }
  }

  /** The pages of a finished book are in sight, in place of the map. */
  hasPages(): boolean {
    return this.host.current() === "creative-book" && this.shown !== null && kindOf(this.shown.entry, this.running) === "finished";
  }

  /** Shows or hides the pages, as `hasPages` says. */
  arrange(): void {
    if (this.hasPages() && this.shown) this.pages.show(this.shown);
    else this.pages.close();
  }

  /** The page with the new map takes the place of the one before. */
  private async mapDrawn(id: string): Promise<void> {
    const opened = this.opens;
    if (this.shown?.entry.id !== id) return;
    const book = await books.open(id).catch(() => null);
    // Without the book there is nothing to show anew.
    if (book === null || opened !== this.opens || this.shown?.entry.id !== id) return;
    this.shown = book;
    this.arrange();
  }

  /** Reads the list again, and tells the end of a book that was being made. */
  async refresh(): Promise<void> {
    const load = ++this.loads;
    const { steps } = this;
    const overview: BooksOverview = await books.overview();
    const reasons = new Map<string, string[]>();
    await Promise.all(
      overview.books
        .filter((entry) => kindOf(entry, overview.running) === "halted" && entry.stage !== "stopped")
        .map(async ({ id }) => {
          // Without a reason the row still says that the book waits.
          const book = await books.open(id).catch(() => null);
          if (book) reasons.set(id, book.remarks);
        }),
    );
    if (load !== this.loads) return;
    this.entries = overview.books;
    this.reasons = reasons;
    this.setRunning(newerRunning(overview.running, this.running, steps !== this.steps));
    this.renderList();
    // It may have been opened before it was known to be made.
    if (overview.running !== null && this.host.current() === "creative-book") this.renderBook();
    if (overview.running !== null) this.awaited = overview.running.book;
    else if (this.awaited !== null) {
      const { awaited } = this;
      this.awaited = null;
      await this.ended(awaited);
    }
  }

  /** Another account is open, or none: nothing of the last one stays. Call it before `refresh`. */
  reset(): void {
    this.loads++;
    this.opens++;
    this.accounts++;
    this.maps.stop();
    this.entries = [];
    this.reasons.clear();
    this.awaited = null;
    this.opening = null;
    this.shown = null;
    this.setRunning(null);
    this.renderList();
    $("books-empty").hidden = true;
    this.form.reset();
    const section = this.host.current();
    if (section === "creative-new" || section === "creative-book") this.host.show("creative");
  }

  /** `section` came into sight. */
  setActive(section: Section): void {
    const before = this.section;
    this.section = section;
    // A book still being read must not come into sight over what was chosen meanwhile.
    if (section !== "creative-book") this.opens++;
    // The last reading may have failed, and with it the end of a book be unknown.
    const comes = parentOf(section) === "creative" && (before === null || parentOf(before) !== "creative");
    if (comes || section === "creative") void this.act(() => this.refresh());
    if (section !== "creative" || (before !== "creative-book" && before !== "creative-new")) return;
    // Back with "‹ Kreativ", which went with its page. The rail keeps the focus it has.
    if ($("rail").contains(document.activeElement)) return;
    const row = before === "creative-book" && this.shown ? document.getElementById(`book-row-${this.shown.entry.id}`) : null;
    (row ?? $("books-new")).focus({ preventScroll: true });
  }

  /** `books:progress`. */
  progress(running: RunningBook): void {
    this.steps++;
    this.setRunning(running);
  }

  private setRunning(running: RunningBook | null): void {
    const before = this.running;
    this.running = running;
    if (running === null || running.book !== before?.book) this.stopping = false;
    $<HTMLButtonElement>("books-new").disabled = running !== null;
    $("books-new").title = running === null ? "" : t("books.busy");
    if ((before === null) !== (running === null)) this.host.running(running !== null);
    if (running !== null) {
      this.inRow.update(running, this.stopping);
      this.onPage.update(running, this.stopping);
    }
    // Said once for each stage: every photo would be too much to listen to.
    const said = running === null ? "" : progressText(running.stage, running.done, running.total);
    if (running?.stage !== before?.stage || running?.book !== before?.book) $("books-live").textContent = said;
  }

  private async created(id: string): Promise<void> {
    await this.act(async () => {
      if (this.host.current() === "creative-new") {
        this.opening = id;
        try {
          await this.refresh();
          if (this.opening === id && this.host.current() === "creative-new") await this.open(id);
        } finally {
          this.opening = null;
        }
      }
      // It may have ended meanwhile.
      this.awaited = id;
      await this.refresh();
    });
  }

  /** The book `id` is no longer being made: it opens for who still waits for it, others are told. */
  private async ended(id: string): Promise<void> {
    if (this.opening === id) return;
    if (this.host.current() === "creative-book" && this.shown?.entry.id === id) {
      await this.open(id);
      return;
    }
    const entry = this.entries.find((e) => e.id === id);
    if (entry?.stage === "finished") this.maps.draw(id);
    // Stopped: the user knows.
    if (!entry || entry.stage === "stopped" || entry.stage === null) return;
    // In the list its row says why it waits.
    if (entry.stage !== "finished" && this.host.current() === "creative") return;
    const text =
      entry.stage === "finished"
        ? t("books.finished", { title: entry.title })
        : t("books.waits", { reason: haltText(entry.stage, this.reasons.get(id) ?? []) });
    this.told = { id, takeBack: this.host.tell(text, { label: t("books.open"), run: () => this.open(id) }) };
  }

  private async cancel(): Promise<void> {
    if (this.running === null || this.stopping) return;
    this.stopping = true;
    // The button is greyed out and would take the focus with it.
    const focused = document.activeElement?.id;
    if (focused === "book-cancel") $("book-title").focus({ preventScroll: true });
    if (focused === "books-cancel") $(`book-row-${this.running.book}`).focus({ preventScroll: true });
    this.inRow.update(this.running, true);
    this.onPage.update(this.running, true);
    $("books-live").textContent = t("books.stopping");
    try {
      await books.cancel();
    } catch (e) {
      this.stopping = false;
      if (this.running !== null) {
        this.inRow.update(this.running, false);
        this.onPage.update(this.running, false);
      }
      this.host.showError(e);
    }
  }

  /** Goes on with a book; `plain`: without asking a model. */
  private resume(id: string, plain: boolean): void {
    void this.act(async () => {
      await books.resume(id, plain);
      this.awaited = id;
      await this.refresh();
      if (this.shown?.entry.id === id && this.host.current() === "creative-book") await this.open(id);
    });
  }

  private resumeShown(plain: boolean): void {
    if (this.shown) this.resume(this.shown.entry.id, plain);
  }

  private async remove(entry: BookEntry): Promise<void> {
    const readable = kindOf(entry, null) !== "unreadable";
    const title = entry.title || t("books.untitled");
    const question = readable ? t("books.delete.confirm", { title }) : t("books.delete.confirm.unreadable");
    if (!(await this.host.confirm(question))) return;
    await books.delete(entry.id);
    if (this.host.current() === "creative-book") this.host.show("creative");
    await this.refresh();
    $("books-new").focus({ preventScroll: true });
  }

  private async act(run: () => Promise<void>): Promise<void> {
    try {
      await run();
    } catch (e) {
      this.host.showError(e);
    }
  }

  // --- the list -----------------------------------------------------------------

  private renderList(): void {
    const focused = document.activeElement;
    const book = focused?.closest<HTMLElement>("#books-list > li")?.dataset.book;
    $("books-empty").hidden = this.entries.length > 0;
    $("books-list").replaceChildren(...this.entries.map((entry) => this.row(entry)));
    if (book === undefined) return;
    // "Fortsetzen" and "Abbrechen" go with what they did: then the row itself.
    const again = document.getElementById(focused!.id) ?? document.getElementById(`book-row-${book}`) ?? $("books-new");
    again.focus({ preventScroll: true });
  }

  private row(entry: BookEntry): HTMLLIElement {
    const kind = kindOf(entry, this.running);
    const item = make("li", "zg-list-row");
    item.dataset.book = entry.id;
    item.dataset.kind = kind;
    // One that cannot be read cannot be opened.
    const head = kind === "unreadable" ? make("div", "zg-list-head book-row") : make("button", "zg-list-head book-row");
    if (head instanceof HTMLButtonElement) {
      head.type = "button";
      head.id = `book-row-${entry.id}`;
      head.addEventListener("click", () => void this.act(() => this.open(entry.id)));
    }
    const cover = make("span", "book-cover");
    if (entry.cover !== null && kind !== "unreadable") {
      const picture = make("img");
      picture.src = bookPartUrl(entry.id, 0, entry.cover, COVER_PX);
      picture.alt = "";
      cover.append(picture);
    } else {
      cover.innerHTML = ICONS.creative;
    }
    const text = make("span", "zg-list-text");
    text.append(make("span", "zg-list-title", entry.title || t("books.untitled")));
    const facts = this.facts(entry);
    if (facts !== "") text.append(make("span", "zg-list-facts", facts));
    head.append(cover, text);
    item.append(head);
    const body = (...content: HTMLElement[]) => {
      const box = make("div", "zg-list-body book-body");
      box.append(...content);
      item.append(box);
    };
    const act = (id: string, label: string, run: () => void) => {
      const action = button(`${id}-${entry.id}`, label);
      action.addEventListener("click", run);
      return action;
    };
    if (kind === "running") body(this.inRow.el);
    if (kind === "halted") {
      const actions = make("div", "gear-actions");
      actions.append(act("book-resume", t("books.resume"), () => this.resume(entry.id, false)));
      if (entry.stage === "model_gone") {
        actions.append(act("book-plain", t("books.resume.plain"), () => this.resume(entry.id, true)));
      }
      body(make("p", "", haltText(entry.stage, this.reasons.get(entry.id) ?? [])), actions);
    }
    if (kind === "unreadable") {
      const remove = act("book-delete", t("books.delete"), () => void this.act(() => this.remove(entry)));
      remove.className = "danger";
      body(make("p", "", t("books.unreadable")), remove);
    }
    return item;
  }

  private facts(entry: BookEntry): string {
    // Without a period and a title, the day it was begun tells one from the other.
    const when = entry.period === "" && entry.created_ms !== null ? t("books.begun", { day: day(entry.created_ms) }) : entry.period;
    return [when, entry.pages > 0 ? t("books.pages", { n: entry.pages }) : ""].filter((fact) => fact !== "").join(" · ");
  }

  // --- one book -----------------------------------------------------------------

  private renderBook(): void {
    if (!this.shown) return;
    const { entry, order, remarks } = this.shown;
    const kind = kindOf(entry, this.running);
    closeMenu($("book-more"));
    $("book-title").textContent = entry.title || order.title || t("books.untitled");
    const facts = this.facts(entry);
    $("book-facts").textContent = facts;
    $("book-facts").hidden = facts === "";
    // The one being made can neither be deleted nor made again.
    $("book-more").hidden = kind === "running";
    $("book-progress").hidden = kind !== "running";
    $("book-halted").hidden = kind !== "halted";
    if (kind === "halted") $("book-reason").textContent = haltText(entry.stage, remarks);
    $("book-finished").hidden = kind !== "finished";
    $("book-resume-plain").hidden = entry.stage !== "model_gone";
    $("book-remarks").hidden = kind !== "finished" || remarks.length === 0;
    $("book-remarks-count").textContent = t("books.remarks", { n: remarks.length });
    $("book-remarks-list").replaceChildren(...remarks.map((remark) => make("li", "", remark)));
    if (this.host.current() === "creative-book") this.host.arrange();
  }

  private openPdf(button: HTMLElement): void {
    if (button.getAttribute("aria-expanded") === "true") {
      closeMenu(button);
      return;
    }
    const items: BarAction[] = [
      { id: "screen", label: t("books.pdf.screen"), run: () => void this.savePdf(false) },
      { id: "print", label: t("books.pdf.print"), run: () => void this.savePdf(true) },
    ];
    // Below: above it would cover the title.
    openMenu(button, items, undefined, { around: [button] });
  }

  private async savePdf(print: boolean): Promise<void> {
    if (!this.shown || this.saving !== null) return;
    const { entry } = this.shown;
    const { accounts } = this;
    this.setSaving("asks");
    try {
      const path = await save({ defaultPath: defaultPath(entry.title), filters: [{ name: t("dialog.pdf"), extensions: ["pdf"] }] });
      if (!path) return;
      this.setSaving("writes");
      $("book-saved").replaceChildren();
      // Else it would have the plain lines the maps are about to replace.
      await this.maps.ready(entry.id);
      const saved = await books.pdf(entry.id, print, path);
      // The title is not for who came after.
      if (accounts !== this.accounts) return;
      if (this.shown?.entry.id === entry.id && this.host.current() === "creative-book") this.renderSaved(saved, print);
      else this.host.showMessage(t("books.pdf.saved.named", { title: entry.title || t("books.untitled"), n: saved.pages }));
    } catch (e) {
      // "io" speaks of reading as well; the log needs the reason, but not where the user saves.
      const unwritten = isCommandError(e) && e.code === "io";
      this.host.showError(unwritten ? { code: "book_pdf", message: e.message.replace(/ at path .*/s, "") } : e);
    } finally {
      this.setSaving(null);
    }
  }

  private setSaving(saving: "asks" | "writes" | null): void {
    this.saving = saving;
    const button = $<HTMLButtonElement>("book-pdf");
    const focused = document.activeElement === button;
    this.renderSaving();
    // Greyed out it loses the focus, and gets it back afterwards.
    if (focused) $("book-title").focus({ preventScroll: true });
    if (saving === null && document.activeElement === $("book-title")) button.focus({ preventScroll: true });
  }

  private renderSaving(): void {
    const button = $<HTMLButtonElement>("book-pdf");
    button.disabled = this.saving !== null;
    button.textContent = t(this.saving === "writes" ? "books.pdf.saving" : "books.pdf");
  }

  private renderSaved({ pages, coarse }: SavedPdf, print: boolean): void {
    const said: HTMLElement[] = [make("p", "", t("books.pdf.saved", { n: pages }))];
    if (print && coarse.length > 0) {
      const list = make("ul");
      list.append(...coarseLines(coarse).map((line) => make("li", "", line)));
      said.push(make("p", "", t("books.pdf.coarse")), list);
    }
    $("book-saved").replaceChildren(...said);
  }

  private openMore(more: HTMLElement): void {
    if (more.getAttribute("aria-expanded") === "true") {
      closeMenu(more);
      return;
    }
    if (!this.shown) return;
    const { entry, order } = this.shown;
    const items: BarAction[] = [
      { id: "again", label: t("books.again"), run: () => this.begin(order) },
      { id: "delete", label: t("books.delete.named"), danger: true, run: () => void this.act(() => this.remove(entry)) },
    ];
    openMenu(more, items);
  }
}
