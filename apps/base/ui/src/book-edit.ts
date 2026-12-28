/**
 * Changing a finished book: what is chosen on its page, and what the side bar
 * offers for it. Nothing chosen: what goes for the whole spread. The page
 * itself is `book-pages.ts`, the places on it are `book-spots.ts`.
 */
import { books, isCommandError, type BookEdit as Edit, type BookModels, type BookText, type OpenBook } from "./api";
import { changes, editError, failureLine, hasText, isPrinted, isThere, leftOutPartOf, partOf, photoPlace, placeName, quotesLost, textEdited, textPlace, type Change, type Place } from "./book-edit-logic";
import { BookPhotoPanel } from "./book-edit-photo";
import { BookTextPanel } from "./book-edit-text";
import { BookEdits, Rewrites } from "./book-edits";
import { BookSpots } from "./book-spots";
import { isGone } from "./books-logic";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import { leaveOnEscape } from "./message-preview";
import type { FlushResult } from "./notes";
import type { LabelRun } from "./photo-run";

export interface BookEditHost {
  describeError(e: unknown): string;
  /** Says what did not work, to someone who is elsewhere. */
  showFailure(text: string): void;
  /** Leafs to a part of the book. */
  goTo(at: number): void;
  /** The book as it is after a change. */
  changed(book: OpenBook): void;
  labels: LabelRun;
  /** "Einstellungen → Kreativ". */
  openSettings(): void;
}

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

export class BookEditor {
  readonly spots: BookSpots;
  private readonly edits: BookEdits;
  private readonly rewrites: Rewrites;
  private readonly text: BookTextPanel;
  private readonly photo: BookPhotoPanel;
  private readonly title = make("h3", "book-edit-title");
  private readonly said = make("p", "book-said");
  private readonly news = make("div", "book-news");
  private readonly spread = make("div", "book-panel");
  private readonly hint = make("p", "gear-note");
  private readonly layout = button("book-layout-next", t("books.edit.layout"));
  private readonly quoteNote = make("p", "gear-note");
  private readonly layoutNote = make("p", "gear-note", t("books.edit.layout.lock"));
  private readonly out = button("book-spread-out", "");
  private readonly changed = make("div", "book-changes");
  private readonly changeList = make("ul");
  private book: OpenBook | null = null;
  /** The books as they were last in sight, to name what failed after they were left. */
  private readonly known = new Map<string, OpenBook>();
  /** The place whose text is said not to be stored. */
  private saidOf: string | null = null;
  private at = 0;
  private chosen: Place | null = null;
  /** What is chosen as soon as the change that brings it is there. */
  private follow: Place | null = null;
  /** The pages are in sight. */
  private open = false;
  private making = false;
  private models: BookModels | null = null;

  constructor(private readonly host: BookEditHost) {
    this.edits = new BookEdits({
      edit: books.edit,
      open: books.open,
      changed: (book) => {
        this.known.set(book.entry.id, book);
        host.changed(book);
      },
      done: (edit, book) => this.done(edit, book),
      printed: (book, edit) => {
        const known = this.known.get(book);
        return known === undefined || isPrinted(known, edit);
      },
      failed: (e, edit, book) => this.failed(e, edit, book),
      has: hasText,
      gone: isGone,
    });
    this.rewrites = new Rewrites(books.rewrite, () => this.render());
    this.spots = new BookSpots({
      choose: (place, byKey) => this.choose(place, byKey),
      crop: (photo, crop) => {
        const book = this.book?.entry.id;
        void this.send({ Crop: { photo, crop } }).then((stored) => {
          // The page still shows where it was.
          if (!stored && this.book?.entry.id === book) this.spots.drop();
          this.photo.renderCrop();
        });
      },
    });
    this.text = new BookTextPanel({
      edits: this.edits,
      rewrites: this.rewrites,
      describeError: (e) => host.describeError(e),
      send: (edit) => this.send(edit),
      changed: () => this.render(),
    });
    this.photo = new BookPhotoPanel({
      spots: this.spots,
      send: (edit, follow) => this.send(edit, follow),
      leave: () => this.choose(null),
      showError: (e) => this.tell(host.describeError(e)),
      labels: host.labels,
      openSettings: () => host.openSettings(),
    });
    this.build();
    leaveOnEscape(
      () => this.open && this.chosen !== null,
      () => this.escape(),
    );
    $("book-pane").addEventListener("click", (e) => {
      const beside = e.target instanceof Element && e.target.closest("button") === null;
      if (beside && !this.spots.letGo()) this.choose(null);
    });
  }

  /** The keys may turn the pages. */
  mayTurn(): boolean {
    return this.chosen === null;
  }

  /** The book as it is now, with the part that comes into sight. */
  show(book: OpenBook, at: number): void {
    const other = this.book?.entry.id !== book.entry.id;
    if (!this.open || other) this.loadModels();
    if (other || at !== this.at) this.leave();
    this.rewrites.open(book.entry.id);
    this.open = true;
    this.book = book;
    this.known.set(book.entry.id, book);
    this.at = at;
    if (this.follow !== null && isThere(book, at, this.follow)) {
      this.chosen = this.follow;
      this.follow = null;
    }
    if (this.chosen !== null && !isThere(book, at, this.chosen)) this.chosen = null;
    // The same place, maybe with another photo.
    if (this.chosen?.what === "cover") this.chosen = book.cover.photo === null ? null : { ...this.chosen, photo: book.cover.photo };
    this.render();
  }

  /** The picture of a part is in sight. */
  seen(book: OpenBook, at: number): void {
    this.spots.show(book, at);
    this.spots.mark(this.chosen?.key ?? null);
    this.photo.renderCrop();
  }

  /** The pages go out of sight. */
  close(): void {
    this.leave();
    this.open = false;
    // Else it goes on asking for labels during a run.
    this.photo.hide();
  }

  /** A book is being made, or no longer: meanwhile the model has no time for a single text. */
  setMaking(on: boolean): void {
    if (on === this.making) return;
    this.making = on;
    this.render();
  }

  /** The book after the changes asked for so far. */
  read(book: string): Promise<OpenBook> {
    return this.edits.read(book);
  }

  /** Stores what was typed and waits for it; whether every text of the book is stored. */
  stored(book: string): Promise<boolean> {
    this.commit();
    return this.edits.stored(book);
  }

  /** The first text of the book that is to be printed and could not be stored: its name, and the way to it. */
  unstored(book: string): { what: string; show(): void } | null {
    const known = this.known.get(book);
    const which = this.edits.unstored(book).map(textEdited).find((text) => text !== null);
    if (!known || !which) return null;
    return { what: placeName(known, textPlace(which)), show: () => this.goTo(which) };
  }

  /** Like `NotesTab.flush`, for the books. */
  flush(timeoutMs: number): Promise<FlushResult> {
    this.commit();
    return this.edits.flush(timeoutMs);
  }

  newEdits(): number {
    return this.edits.newEdits();
  }

  /** `book` is deleted; without one, the account changes. */
  forget(book?: string): void {
    this.edits.forget(book);
    if (book === undefined) this.known.clear();
    else this.known.delete(book);
    // It may be for a book that was open before this one.
    this.text.forgetWish(book);
    if (book !== undefined && this.book?.entry.id !== book) return;
    this.text.forget();
    this.photo.hide();
    this.spots.drop();
    this.rewrites.open(null);
    this.chosen = null;
    this.follow = null;
    this.book = null;
  }

  private build(): void {
    this.title.id = "book-edit-title";
    this.title.tabIndex = -1;
    this.said.id = "book-edit-said";
    this.said.setAttribute("role", "status");
    this.news.id = "book-edit-news";
    this.news.setAttribute("role", "status");
    this.changed.id = "book-changes";
    this.changed.append(make("h4", "zg-group-title", t("books.edit.changes")), this.changeList);
    this.layoutNote.id = "book-layout-note";
    this.layout.setAttribute("aria-describedby", this.layoutNote.id);
    this.layout.addEventListener("click", () => void this.send({ Layout: { spread: this.at - 1, next: true } }));
    this.out.addEventListener("click", () => {
      const out = this.book?.parts[this.at]?.left_out !== true;
      void this.send({ LeaveOutSpread: { spread: this.at - 1, out } });
    });
    const actions = make("div", "gear-actions");
    actions.append(this.layout, this.out);
    this.spread.append(this.hint, actions, this.layoutNote, this.quoteNote);
    $("book-edit").append(
      this.title, this.said, this.news, this.spread, this.text.el, this.photo.el, this.changed, this.photo.choice,
    );
  }

  private loadModels(): void {
    books.models().then(
      (models) => {
        this.models = models;
        this.render();
      },
      // The core says it when a text is asked for.
      () => undefined,
    );
  }

  private commit(): void {
    this.text.commit();
    this.spots.tell();
  }

  /** What is chosen is no longer: what was typed or moved is stored. */
  private leave(): void {
    this.commit();
    this.spots.stopMoving();
    this.chosen = null;
    this.follow = null;
    this.tell("");
  }

  private choose(place: Place | null, byKey = false): void {
    if (this.book === null || !this.open) return;
    // The picture still in sight may be the last one.
    if (place !== null && !isThere(this.book, this.at, place)) return;
    if (place?.key !== this.chosen?.key) {
      this.leave();
      this.chosen = place;
      this.render();
      // One may have been installed meanwhile.
      if (place?.what === "text" && this.models?.used.writer === null) this.loadModels();
    }
    if (place?.what === "text") this.text.focus();
    else if (place !== null && byKey && !this.spots.isMoving()) this.photo.focus();
  }

  private escape(): void {
    if (this.spots.isMoving()) {
      this.spots.stopMoving(true);
      this.photo.renderCrop();
      return;
    }
    const key = this.chosen?.key;
    this.choose(null);
    if (key !== undefined) this.spots.focus(key);
  }

  private async send(edit: Edit, follow: Place | null = null): Promise<boolean> {
    if (this.book === null) return false;
    this.tell("");
    this.follow = follow;
    const which = textEdited(edit);
    const stored = await this.edits.send(this.book.entry.id, edit, which === null ? undefined : textPlace(which).key);
    if (this.follow === follow) this.follow = null;
    return stored;
  }

  private failed(e: unknown, edit: Edit, book: string): void {
    const why = (isCommandError(e) ? editError(e, edit) : null) ?? this.host.describeError(e);
    // The book may be left by now.
    const there = this.open && this.book?.entry.id === book;
    const text = failureLine(why, edit, this.known.get(book), there, this.chosen?.key ?? null);
    const which = textEdited(edit);
    if (there) this.tell(text, which && textPlace(which).key);
    else this.host.showFailure(text);
  }

  /** What was said of a text that is stored now is no longer true. */
  private done(edit: Edit, book: string): void {
    const which = textEdited(edit);
    if (which !== null && this.book?.entry.id === book && this.saidOf === textPlace(which).key) this.tell("");
  }

  private tell(text: string, of: string | null = null): void {
    this.saidOf = of;
    this.said.textContent = text;
    if (text !== "") this.said.scrollIntoView({ block: "nearest" });
  }

  // --- the side bar -------------------------------------------------------------

  /** Everything is changed in place: a button replaced between press and release would lose its click. */
  private render(): void {
    const { book, at, chosen } = this;
    if (book === null || !this.open) return;
    const focused = $("book-edit").contains(document.activeElement);
    this.spots.mark(chosen?.key ?? null);
    if (chosen !== null) this.rewrites.looked(chosen.key);
    this.title.textContent = chosen === null ? this.partName(book) : placeName(book, chosen);
    this.renderNews(book);
    this.renderSpread(book, chosen !== null);
    if (chosen?.what === "text") this.text.show(book, at, chosen.key, chosen.which, this.making, this.models);
    else this.text.hide();
    if (chosen === null || chosen.what === "text") this.photo.hide();
    else this.photo.show(book, at, chosen);
    this.renderChanges(book);
    const now = document.activeElement;
    const lost = now === null || now === document.body || now.closest("[hidden]") !== null || now.matches(":disabled");
    if (focused && lost) this.title.focus({ preventScroll: true });
  }

  private partName(book: OpenBook): string {
    if (this.at === 0) return t("books.edit.cover");
    return t(this.at === book.parts.length - 1 ? "books.edit.back" : "books.edit.spread");
  }

  private renderSpread(book: OpenBook, hidden: boolean): void {
    const { parts } = book;
    this.spread.hidden = hidden;
    const part = parts[this.at];
    const back = this.at === parts.length - 1;
    const single = this.at === 0 || back;
    const out = part?.left_out === true;
    const some = (part?.spots.length ?? 0) > 0;
    this.hint.textContent = t(out ? "books.edit.left_out" : back ? "books.edit.back.hint" : "books.edit.hint");
    // On the page of a way there is nothing to click.
    this.hint.hidden = !out && !back && !some;
    this.layout.hidden = single || out;
    this.layout.disabled = (part?.layouts ?? 0) < 2;
    this.layoutNote.hidden = this.layout.hidden || !this.layout.disabled;
    this.quoteNote.textContent = quotesLost(book, this.at);
    this.quoteNote.hidden = this.quoteNote.textContent === "";
    this.out.hidden = single;
    this.out.textContent = t(out ? "books.edit.bring_back" : "books.edit.leave_out");
  }

  /** The model is done with a text that is not chosen. */
  private renderNews(book: OpenBook): void {
    const waiting = this.rewrites.waiting(this.chosen?.key ?? null);
    const found = waiting.find(({ which }) => partOf(book, textPlace(which)) !== null);
    const text = found ? t(found.ready ? "books.write.ready" : "books.write.none", { what: placeName(book, textPlace(found.which)) }) : "";
    if (this.news.dataset.text === text) return;
    this.news.dataset.text = text;
    if (!found) {
      this.news.replaceChildren();
      return;
    }
    const show = button("book-news-show", t("books.write.show"));
    show.addEventListener("click", () => this.goTo(found.which));
    this.news.replaceChildren(make("p", "", text), show);
  }

  private goTo(which: BookText): void {
    if (this.book === null) return;
    const place = textPlace(which);
    // It may have moved to another spread meanwhile, or gone with its photo.
    const at = partOf(this.book, place) ?? leftOutPartOf(this.book, place);
    if (at === null) {
      this.tell(t("books.text.nowhere", { what: placeName(this.book, place) }));
      return;
    }
    this.host.goTo(at);
    this.choose(isThere(this.book, at, place) ? place : null);
  }

  /** What was changed at the chosen place, or on the whole spread. */
  private renderChanges(book: OpenBook): void {
    const { chosen } = this;
    const all = book.parts[this.at]?.left_out ? [] : changes(book, this.at);
    const found = chosen === null ? all : all.filter(({ place }) => place === chosen.key);
    this.changed.hidden = found.length === 0;
    const rows = [...this.changeList.children] as HTMLElement[];
    const items = found.map((change) => {
      const key = JSON.stringify(change.undo);
      const row = rows.find(({ dataset }) => dataset.undo === key) ?? this.changeRow(change, key);
      row.querySelector("span")!.textContent = change.text;
      row.querySelector("button")!.setAttribute("aria-label", t("books.edit.undo.named", { change: change.text }));
      return row;
    });
    if (items.length !== rows.length || items.some((item, i) => item !== rows[i])) this.changeList.replaceChildren(...items);
  }

  private changeRow(change: Change, key: string): HTMLElement {
    const undo = make("button", "", t("books.edit.undo"));
    undo.type = "button";
    undo.addEventListener("click", () => this.undo(change));
    const row = make("li");
    row.dataset.undo = key;
    row.append(make("span"), undo);
    return row;
  }

  private undo({ undo }: Change): void {
    const which = textEdited(undo);
    if (which !== null) this.text.commitNew();
    const first = "Replace" in undo ? this.suggestedFor(undo.Replace.photo) : null;
    // Before the undo is sent: what was moved is told first.
    if ("Crop" in undo) this.spots.stopMoving();
    const stored = this.send(undo, first !== null && this.chosen !== null ? photoPlace(first) : null);
    if ("Crop" in undo) void this.spots.undoCrop(undo.Crop.photo, stored).then(() => this.photo.renderCrop());
  }

  private suggestedFor(photo: string): string | null {
    return this.book?.parts[this.at]?.photos.find((slot) => slot.photo === photo)?.suggested ?? null;
  }
}
