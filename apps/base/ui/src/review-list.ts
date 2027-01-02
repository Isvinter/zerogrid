/**
 * The list of a review in place of the map, as long as there is no book: its chapters
 * and days, which the user changes before the book is made. What a row offers and which
 * change that is says `review-list-logic.ts`, the changes on their way are `review-edits.ts`.
 * `review-list-{head,notices}.ts` stand above the rows, `review-list-place.ts` holds them,
 * and `review-day-photos.ts` knows whose photos are unfolded.
 */
import { visible } from "./action-bar";
import type { Activity, BookModels, DayPhoto, OpenReview, ReviewDay, ReviewList as List, ReviewRow } from "./api";
import { make } from "./gear-form";
import { t } from "./i18n";
import { UnfoldedDays, type RowPhotos } from "./review-day-photos";
import { dragDays, type DayDrag } from "./review-drag";
import type { ReviewEdits } from "./review-edits";
import { ReviewListHead } from "./review-list-head";
import * as logic from "./review-list-logic";
import { ListMenu } from "./review-list-menu";
import { ReviewListNotices } from "./review-list-notices";
import { RowsPlace } from "./review-list-place";
import { GroupRow, type RowHost } from "./review-list-row";
import { ReviewPhoto } from "./review-photo";
import { pictureAt, pictureOf } from "./review-pictures";

logic.speakWith(t);

export interface ReviewListHost {
  edits: ReviewEdits;
  /** Makes the book of the review `id`; resolves once it began or could not. */
  make(id: string): Promise<void>;
  models(): Promise<BookModels>;
  /** The photos of a row of this review. */
  photos(id: string, at: ReviewRow): Promise<DayPhoto[]>;
  photosFailed(e: unknown): void;
  /** The sport of a tour; `null` if the page does not know it. */
  sportOf(tour: string): Activity | null;
  /** Asks, changes the tours themselves, and puts the list together anew. */
  changeSport(id: string, tours: string[], sport: Activity): Promise<void>;
  /** Shows "Touren prüfen", which leads back here. */
  check(): void;
}

export class ReviewList {
  private shown: OpenReview | null = null;
  /** Why no book can be made now; empty: it can. */
  private busy = "";
  /** The button was pressed, and it did not begin yet. */
  private beginning = false;
  /** The review whose start was sent to the core. */
  private starting: string | null = null;
  /** While the rows take nothing: what had the focus in them. */
  private resting: HTMLElement | null = null;
  /** The groups the user opened or closed, as long as this review is shown. */
  private readonly folded = new Map<string, boolean>();
  private readonly rows = new Map<string, GroupRow>();
  /** The chapter whose title is being typed, and the one it had. */
  private renaming: { key: string; from: string } | null = null;
  /** How far it was scrolled when it went out of sight. */
  private scrolled = 0;
  /** Counts the questions for the models. */
  private asked = 0;
  private readonly pane = document.getElementById("review-list")!;
  private readonly head = new ReviewListHead(() => void this.begin());
  /** What scrolls. */
  private readonly body = make("div");
  private readonly notices: ReviewListNotices;
  private readonly groups = make("ul", "review-chapters");
  private readonly place = new RowsPlace(this.body, this.groups, this.rows, (typing) => this.leaveRows(typing));
  private readonly unfolded = new UnfoldedDays({
    ask: (key) => this.askPhotos(key),
    changed: () => this.render(),
    failed: (e) => this.host.photosFailed(e),
  });
  private readonly large: ReviewPhoto;
  /** What a screen reader hears of a photo that was taken out, or in again. */
  private readonly said = make("p", "unseen");
  private readonly menu: ListMenu;
  private readonly drag: DayDrag;
  private readonly rowHost: RowHost;

  constructor(private readonly host: ReviewListHost) {
    this.pane.setAttribute("aria-label", t("reviews.list"));
    this.notices = new ReviewListNotices({ renew: () => this.renew(), check: () => host.check(), dismiss: () => this.dismiss() });
    this.body.id = "review-list-body";
    this.head.el.append(this.notices.lost);
    this.body.append(...this.notices.above, this.groups);
    this.pane.append(this.head.el, this.body);
    this.large = new ReviewPhoto(this.pane, [this.head.el, this.body], {
      without: (day) => this.dayOf(this.unfolded.keyOf(day))?.photos_without ?? null,
      // That it is out the head of the view says.
      take: (day, photo, on) => this.take(this.unfolded.keyOf(day)!, photo, on, on),
      back: (day, photo, focus) => {
        if (!focus) return;
        const key = this.unfolded.keyOf(day);
        if (key !== null) this.place.focus(key, pictureOf(photo));
        // It is gone, or the rows take nothing just now.
        if (!this.pane.contains(document.activeElement)) this.leaveRows();
      },
    });
    this.said.setAttribute("role", "status");
    this.pane.append(this.said);
    this.body.addEventListener("scroll", () => {
      if (visible(this.body)) this.scrolled = this.body.scrollTop;
    });
    this.rowHost = {
      fold: (key) => this.fold(key),
      tick: (key, on) => void this.send((id) => host.edits.tick(id, key, on, logic.tick(key, on))),
      menu: (key, anchor) => {
        // What is offered depends on the words, too.
        this.commit();
        this.menu.toggle(key, anchor);
      },
      takeBack: (key) => void this.change(logic.takeBack(key)),
      photos: (key) => {
        this.unfolded.toggle(key);
        this.render(this.list(), key);
      },
      unfolded: (key) => this.unfolded.of(key),
      large: (key, photo) => this.large.show(this.unfolded.of(key)!, photo),
      take: (key, photo, on) => this.take(key, photo, on),
      rename: (key) => this.rename(key),
      renamed: (key, typed) => this.renamed(key, typed),
      typed: (key) => (this.shown === null ? null : host.edits.typed(this.shown.entry.id, "keywords", logic.chapterOf(key)!)),
      keywords: (key, typed) => this.shown && host.edits.type(this.shown.entry.id, "keywords", logic.chapterOf(key)!, typed),
      left: () => {
        if (this.shown === null) return;
        // What was said of them is not so any more, or is said again.
        const { id } = this.shown.entry;
        if (this.list()?.chapters.some((chapter) => host.edits.refused(id, "keywords", chapter.id) !== null)) this.tell("");
        host.edits.commit(id);
      },
    };
    this.menu = new ListMenu({
      list: () => this.list()!,
      sportOf: (tour) => host.sportOf(tour),
      change: (step) => void this.change(step),
      join: (chapter, next) => void this.send((id) => host.edits.join(id, chapter, logic.join(chapter, next))),
      rename: (key) => this.rename(key),
      leaveOut: (key) => this.leaveOut(key),
      changeSport: (tours, sport) => void this.send((id) => host.changeSport(id, tours, sport)),
      fallback: () => document.getElementById("review-title"),
    });
    this.drag = dragDays({
      body: this.body,
      accepts: (key, chapter) => this.list() !== null && logic.targetsOf(this.list()!, key).chapters.some(({ id }) => id === chapter),
      drop: (key, chapter) => void this.change(logic.move(key, chapter)),
      label: (key) => {
        const day = this.dayOf(key);
        return day ? `${day.when}, ${day.name}` : "";
      },
    });
  }

  show(review: OpenReview): void {
    const other = this.shown?.entry.id !== review.entry.id;
    const comes = this.pane.hidden;
    if (other) this.clear();
    const before = this.shown?.list ?? null;
    this.shown = review;
    this.pane.hidden = false;
    if (comes) this.body.scrollTop = this.scrolled;
    this.follow();
    this.render(before);
    if (other || comes) void this.askModels();
  }

  close(): void {
    if (this.pane.hidden) return;
    this.commit();
    this.drag.cancel();
    this.menu.close();
    this.large.close(false);
    // Who comes back finds all photos folded, and the rows where they were.
    this.unfolded.clear();
    this.render();
    if (visible(this.body)) this.scrolled = this.body.scrollTop;
    this.pane.hidden = true;
  }

  /** Another account is open, or none: nothing stays, also not out of sight. */
  forget(): void {
    this.clear();
    this.shown = null;
    this.pane.hidden = true;
    this.head.clear();
    this.notices.clear();
  }

  /** Something is being made, and `why` tells so; empty: nothing any more. */
  setBusy(why: string): void {
    this.busy = why;
    this.still(() => this.renderHead());
  }

  /** Says what came of a change. */
  tell(told: string, isError = false): void {
    this.still(() => this.head.tell(told, isError));
    this.large.tell(told, isError);
  }

  /** The book is made from the list as it is now: its rows take nothing until what this returns is called. */
  starts(id: string): () => void {
    this.starting = id;
    this.follow();
    return () => {
      this.starting = null;
      this.follow();
    };
  }

  /**
   * While the list is put together anew, or its book begins, the rows take neither clicks
   * nor words, which may have no place afterwards. They scroll on.
   */
  follow(): void {
    const id = this.shown?.entry.id;
    const rests = id !== undefined && (this.starting === id || this.host.edits.renewing(id));
    if (rests !== this.groups.inert) this.rest(rests);
    this.still(() => this.renderHead());
    if (rests || this.resting === null) return;
    const { resting } = this;
    this.resting = null;
    // Who went elsewhere stays there.
    if (document.activeElement === this.body || document.activeElement === document.body) {
      if (visible(resting)) resting.focus({ preventScroll: true });
      else if (visible(this.pane)) this.leaveRows();
    }
    this.body.removeAttribute("tabindex");
  }

  private rest(rests: boolean): void {
    if (rests) {
      this.commit();
      this.drag.cancel();
      this.menu.close();
      const active = document.activeElement;
      if (active instanceof HTMLElement && this.body.contains(active)) {
        this.resting = active;
        // The keys scroll on.
        this.body.tabIndex = 0;
        this.body.focus({ preventScroll: true });
      }
    }
    // Nor is another new list asked for meanwhile.
    this.groups.inert = rests;
    this.notices.rest(rests);
  }

  /** The head may get another height: the rows below stay where they are in the window. */
  private still(change: () => void): void {
    // At its end the list may have moved by itself already: so the rows are measured, not what scrolls.
    const { top } = this.groups.getBoundingClientRect();
    change();
    const by = this.groups.getBoundingClientRect().top - top;
    if (by !== 0) this.body.scrollTop += by;
  }

  /** What is being typed goes to the changes on their way, also a title that was refused and is another one now. */
  commit(): void {
    for (const [key, row] of [...this.rows]) {
      const typed = row.typedTitle();
      if (typed !== null) this.renamed(key, typed);
    }
    if (this.shown) this.host.edits.commit(this.shown.entry.id);
  }

  /** What stands in the field for a title that was refused; `null`: it is not in sight. */
  titleField(id: string, chapter: string): string | null {
    return this.shown?.entry.id === id ? (this.rows.get(logic.chapterKey(chapter))?.typedTitle() ?? null) : null;
  }

  private clear(): void {
    this.drag.cancel();
    this.menu.close();
    this.large.close(false);
    this.unfolded.clear();
    this.renaming = this.resting = null;
    this.body.removeAttribute("tabindex");
    this.folded.clear();
    this.rows.clear();
    this.groups.replaceChildren();
    this.scrolled = this.body.scrollTop = 0;
    this.tell("");
    this.head.setPlain("");
  }

  private list(): List | null {
    return this.shown?.list ?? null;
  }

  private dayOf(key: string | null): ReviewDay | null {
    const list = this.list();
    return key === null || list === null ? null : logic.dayOf(list, key);
  }

  private askPhotos(key: string): Promise<RowPhotos | null> {
    const { id } = this.shown!.entry;
    return this.host.edits.ask(id, (now) => {
      const row = logic.photosAt(now, key);
      return row && this.host.photos(id, row.at).then((photos) => ({ photos, of: row.of }));
    });
  }

  // --- changes ---------------------------------------------------------------------------

  private async send(ask: (id: string) => Promise<unknown>): Promise<void> {
    if (this.shown === null) return;
    this.tell("");
    await ask(this.shown.entry.id);
  }

  private change(step: logic.ListStep): Promise<void> {
    return this.send((id) => this.host.edits.send(id, step));
  }

  private leaveOut(key: string): void {
    void this.send(async (id) => {
      const sent = await this.host.edits.send(id, logic.leaveOut(key));
      // Words that were refused on the way count more.
      if (sent === "made" && this.shown?.entry.id === id && !this.head.saysError) this.tell(t("reviews.list.left_out"));
    });
  }

  /** `says`: nothing else tells a screen reader what came of it. */
  private take(key: string, photo: DayPhoto, on: boolean, says = true): void {
    const named = pictureAt(photo, this.unfolded.of(key)?.photos ?? []);
    void this.send(async (id) => {
      const sent = await this.host.edits.send(id, logic.takePhoto(key, photo.id, on));
      if (sent !== "made") return;
      const told = t(on ? "reviews.list.photo.was_taken_in" : "reviews.list.photo.was_taken_out", { photo: named });
      // Empty in between: the same once more would not be read out.
      this.said.textContent = says ? told : "";
    });
  }

  private dismiss(): void {
    if (this.shown) this.host.edits.dismiss(this.shown.entry.id);
    this.render();
  }

  private renew(): void {
    void this.send((id) => this.host.edits.renew(id));
  }

  private rename(key: string): void {
    this.commit();
    const chapter = this.list()?.chapters.find((one) => logic.chapterKey(one.id) === key);
    if (!chapter) return;
    this.renaming = { key, from: chapter.title };
    this.render();
    this.rows.get(key)?.focusField();
  }

  /** `typed` `null`: the title is as it was. */
  private renamed(key: string, typed: string | null): void {
    const { edits } = this.host;
    const id = this.shown?.entry.id;
    if (id === undefined) return;
    const chapter = logic.chapterOf(key)!;
    const from = this.renaming?.key === key ? this.renaming.from : null;
    // Its field stays open, and the words are tried again.
    const isRefused = edits.refused(id, "title", chapter) !== null;
    if (from === null && !isRefused) return;
    const isMine = this.place.focused()?.part === "field";
    if (from !== null) this.renaming = null;
    const title = typed === null || isRefused ? (typed?.trim() ?? null) : logic.typedTitle(from!, typed);
    if (typed === null) edits.drop(id, "title", chapter);
    else if (title !== null) {
      this.tell("");
      edits.type(id, "title", chapter, title);
      edits.commit(id);
    }
    this.render();
    if (isMine) this.place.focus(key, "title");
  }

  private fold(key: string): void {
    this.folded.set(key, !this.isOpen(key));
    this.render();
  }

  private isOpen(key: string): boolean {
    return this.folded.get(key) ?? !logic.isClosedAtFirst(key);
  }

  // --- the book ---------------------------------------------------------------------------------

  private async begin(): Promise<void> {
    if (this.shown === null || this.beginning || this.busy !== "") return;
    this.commit();
    this.beginning = true;
    this.tell("");
    this.still(() => this.renderHead());
    try {
      await this.host.make(this.shown.entry.id);
    } finally {
      this.beginning = false;
      this.still(() => this.renderHead());
      // It was greyed out, and the focus went with that.
      if (document.activeElement === document.body) this.head.focus();
    }
  }

  /** Says before the start what stays plain. */
  private async askModels(): Promise<void> {
    const asked = ++this.asked;
    // If nobody knows, the run finds out.
    const models = await this.host.models().catch(() => null);
    if (asked !== this.asked) return;
    this.head.setPlain(models === null ? "" : logic.plainText(models));
    this.still(() => this.renderHead());
  }

  // --- drawing ------------------------------------------------------------------------------------

  /** `before`: the list that is in sight still. `clicked`: the row that stays where it is, else the one with the focus. */
  private render(before = this.list(), clicked: string | null = null): void {
    const list = this.list();
    if (this.shown === null || list === null) return;
    const views = logic.groupsOf(list);
    this.unfolded.follow(views, (group) => this.isOpen(group));
    const keys = new Set(views.flatMap((group) => [group.key, ...group.days.map((day) => day.key)]));
    this.dropRows(keys);
    const focus = this.place.focused();
    const held = this.place.hold(clicked ?? focus?.key ?? null, keys);
    this.renderHead();
    const { edits } = this.host;
    const { id } = this.shown.entry;
    const active = document.activeElement;
    this.notices.show(this.shown, edits.lost(id));
    // A notice went with its button.
    if (active instanceof HTMLElement && this.pane.contains(active) && !visible(active)) this.leaveRows();
    const groups = views.map((view) => {
      const row = this.rows.get(view.key) ?? new GroupRow(view.key, this.rowHost);
      this.rows.set(view.key, row);
      const chapter = logic.chapterOf(view.key);
      const refused = chapter === null ? null : edits.refused(id, "title", chapter);
      const shape = {
        open: this.isOpen(view.key),
        renaming: this.renaming?.key === view.key ? this.renaming.from : refused,
        refused: { title: refused !== null, keywords: chapter !== null && edits.refused(id, "keywords", chapter) !== null },
        joining: chapter !== null && edits.joining(id, chapter),
      };
      row.update(view, shape, (day) => logic.targetsOf(list, day).chapters.length > 0);
      return row.el;
    });
    logic.placeRows(this.groups, groups, document.activeElement);
    held();
    if (focus !== null && before !== null) this.place.keepFocus(before, list, focus);
    this.large.follow();
    this.drag.follow((key) => keys.has(key));
    this.menu.follow();
  }

  /** The chapters that are gone; a title being typed into one is not lost without a word. */
  private dropRows(keys: ReadonlySet<string>): void {
    for (const [key, row] of this.rows) {
      if (keys.has(key)) continue;
      this.rows.delete(key);
      if (this.renaming?.key !== key) continue;
      const { edits } = this.host;
      const { id } = this.shown!.entry;
      const text = logic.typedTitle(this.renaming.from, row.typedTitle() ?? "");
      // One that was refused before is told already.
      if (text && !edits.lost(id).some((words) => words.text === text)) edits.lose(id, [{ title: this.renaming.from, text }]);
      this.renaming = null;
    }
  }

  private renderHead(): void {
    if (this.shown === null) return;
    const { id } = this.shown.entry;
    const beginning = this.beginning || this.starting === id;
    this.head.show(this.shown, { busy: this.busy, beginning, renewing: this.host.edits.renewing(id) });
  }

  /** The focus goes to what is there in any case; `typing`: where the keys do nothing. */
  private leaveRows(typing = false): void {
    if (typing || !this.head.focus()) document.getElementById("review-title")!.focus({ preventScroll: true });
  }
}
