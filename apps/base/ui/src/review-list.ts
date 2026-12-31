/**
 * The list of a review in place of the map, as long as there is no book: its chapters
 * and days, which the user changes before the book is made. What a row offers and
 * which change that is says `review-list-logic.ts`, the changes on their way are
 * `review-edits.ts`, and a day is dragged with `review-drag.ts`.
 */
import { visible } from "./action-bar";
import type { Activity, BookModels, OpenReview, ReviewList as List } from "./api";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import { say } from "./people-cards";
import { dragDays, type DayDrag } from "./review-drag";
import type { ReviewEdits } from "./review-edits";
import * as logic from "./review-list-logic";
import { ListMenu } from "./review-list-menu";
import { GroupRow, lineOf, partOf, type RowHost } from "./review-list-row";
import { listFacts, reviewTitle, sentence } from "./review-logic";

logic.speakWith(t);

export interface ReviewListHost {
  edits: ReviewEdits;
  /** Makes the book of the review `id`; resolves once it began or could not. */
  make(id: string): Promise<void>;
  models(): Promise<BookModels>;
  /** The sport of a tour; `null` if the page does not know it. */
  sportOf(tour: string): Activity | null;
  /** Asks, changes the tours themselves, and puts the list together anew. */
  changeSport(id: string, tours: string[], sport: Activity): Promise<void>;
  /** Shows "Touren prüfen", which leads back here. */
  check(): void;
}

const text = (tag: "p" | "span", id: string, className = ""): HTMLElement => Object.assign(make(tag, className), { id });

export class ReviewList {
  private shown: OpenReview | null = null;
  /** Why no book can be made now; empty: it can. */
  private busy = "";
  /** The button was pressed, and it did not begin yet. */
  private beginning = false;
  /** The groups the user opened or closed, as long as this review is shown. */
  private readonly folded = new Map<string, boolean>();
  private readonly rows = new Map<string, GroupRow>();
  /** The chapter whose title is being typed, and the one it had. */
  private renaming: { key: string; from: string } | null = null;
  /** How far it was scrolled when it went out of sight. */
  private place = 0;
  /** Counts the questions for the models. */
  private asked = 0;
  private readonly pane = document.getElementById("review-list")!;
  private readonly title = text("span", "review-list-title", "zg-list-title");
  private readonly count = text("span", "review-count");
  private readonly why = text("p", "review-make-why", "gear-note");
  private readonly plain = text("p", "review-plain", "gear-note");
  private readonly said = text("p", "review-said");
  private readonly go = button("review-make", t("reviews.list.make"), "primary");
  /** What scrolls. */
  private readonly body = make("div");
  private readonly outdated: HTMLElement;
  private readonly suspects: HTMLElement;
  private readonly hints = make("div", "book-hints");
  private readonly groups = make("ul", "review-chapters");
  private readonly menu: ListMenu;
  private readonly drag: DayDrag;
  private readonly rowHost: RowHost;

  constructor(private readonly host: ReviewListHost) {
    this.pane.setAttribute("aria-label", t("reviews.list"));
    for (const line of [this.why, this.said]) line.setAttribute("role", "status");
    this.go.setAttribute("aria-describedby", `${this.why.id} ${this.plain.id}`);
    this.go.addEventListener("click", () => void this.begin());
    this.outdated = this.notice("review-outdated", "review-renew", t("reviews.list.renew"), () => this.renew());
    this.suspects = this.notice("review-suspects", "review-check", t("reviews.list.check"), () => host.check());
    const names = make("div", "zg-list-text");
    names.append(this.title, this.count);
    const line = make("div", "review-list-line");
    line.append(names, this.go);
    const head = make("header", "review-list-head");
    head.append(line, this.why, this.plain, this.said);
    this.body.id = "review-list-body";
    this.body.append(this.outdated, this.suspects, this.hints, this.groups);
    this.pane.append(head, this.body);
    this.body.addEventListener("scroll", () => {
      if (visible(this.body)) this.place = this.body.scrollTop;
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
      rename: (key) => this.rename(key),
      renamed: (key, typed) => this.renamed(key, typed),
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
        const day = this.list() && logic.dayOf(this.list()!, key);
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
    if (comes) this.body.scrollTop = this.place;
    this.render(before);
    if (other || comes) void this.askModels();
  }

  close(): void {
    if (this.pane.hidden) return;
    this.commit();
    this.drag.cancel();
    this.pane.hidden = true;
  }

  /** Another account is open, or none: nothing stays, also not out of sight. */
  forget(): void {
    this.clear();
    this.shown = null;
    this.pane.hidden = true;
    for (const el of [this.title, this.count]) el.textContent = "";
    this.hints.replaceChildren();
  }

  /** Something is being made, and `why` tells so; empty: nothing any more. */
  setBusy(why: string): void {
    this.busy = why;
    this.still(() => this.renderHead());
  }

  /** Says what came of a change. */
  tell(told: string, isError = false): void {
    this.still(() => {
      this.said.className = isError ? "book-said" : "gear-note";
      say(this.said, told);
    });
  }

  /** The head may get another height: the rows below stay where they are in the window. */
  private still(change: () => void): void {
    const { top } = this.body.getBoundingClientRect();
    change();
    const by = this.body.getBoundingClientRect().top - top;
    if (by !== 0) this.body.scrollTop += by;
  }

  /** What is being typed goes to the changes on their way. */
  commit(): void {
    const { renaming } = this;
    if (renaming !== null) this.renamed(renaming.key, this.rows.get(renaming.key)?.typedTitle() ?? null);
    if (this.shown) this.host.edits.commit(this.shown.entry.id);
  }

  private clear(): void {
    this.drag.cancel();
    this.menu.close();
    this.renaming = null;
    this.folded.clear();
    this.rows.clear();
    this.groups.replaceChildren();
    this.place = this.body.scrollTop = 0;
    this.tell("");
    this.plain.textContent = "";
  }

  private list(): List | null {
    return this.shown?.list ?? null;
  }

  private notice(id: string, does: string, label: string, run: () => void): HTMLElement {
    const box = make("div", "book-said review-notice");
    box.id = id;
    box.hidden = true;
    const act = button(does, label);
    act.addEventListener("click", run);
    box.append(make("span"), act);
    return box;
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
      if (sent === "made" && this.shown?.entry.id === id) this.tell(t("reviews.list.left_out"));
    });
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
    const isMine = this.focused()?.part === "field";
    if (from !== null) this.renaming = null;
    const title = typed === null || isRefused ? (typed?.trim() ?? null) : logic.typedTitle(from!, typed);
    if (typed === null) edits.drop(id, "title", chapter);
    else if (title !== null) {
      this.tell("");
      edits.type(id, "title", chapter, title);
      edits.commit(id);
    }
    this.render();
    if (isMine) this.focus(key, "title");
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
      if (document.activeElement === document.body && visible(this.go) && !this.go.disabled) this.go.focus({ preventScroll: true });
    }
  }

  /** Says before the start what stays plain. */
  private async askModels(): Promise<void> {
    const asked = ++this.asked;
    // If nobody knows, the run finds out.
    const models = await this.host.models().catch(() => null);
    if (asked !== this.asked) return;
    this.plain.textContent = models === null ? "" : logic.plainText(models);
    this.still(() => this.renderHead());
  }

  // --- drawing ------------------------------------------------------------------------------------

  /** `before`: the list that is in sight still. */
  private render(before = this.list()): void {
    const list = this.list();
    if (this.shown === null || list === null) return;
    const views = logic.groupsOf(list);
    const keys = new Set(views.flatMap((group) => [group.key, ...group.days.map((day) => day.key)]));
    if (this.renaming !== null && !keys.has(this.renaming.key)) this.renaming = null;
    const focus = this.focused();
    const held = this.hold(focus?.key ?? null, keys);
    this.renderHead();
    const renewed = this.outdated.contains(document.activeElement);
    this.renderNotices(this.shown, list);
    if (renewed && this.outdated.hidden) this.leaveRows();
    const { edits } = this.host;
    const { id } = this.shown.entry;
    for (const key of this.rows.keys()) if (!keys.has(key)) this.rows.delete(key);
    const groups = views.map((view) => {
      const row = this.rows.get(view.key) ?? new GroupRow(view.key, this.rowHost);
      this.rows.set(view.key, row);
      const chapter = logic.chapterOf(view.key);
      const refused = chapter === null ? null : edits.refused(id, "title", chapter);
      const shape = {
        open: this.isOpen(view.key),
        renaming: this.renaming?.key === view.key ? this.renaming.from : refused,
        refused: { title: refused !== null, keywords: chapter !== null && edits.refused(id, "keywords", chapter) !== null },
      };
      row.update(view, shape, (day) => logic.targetsOf(list, day).chapters.length > 0);
      return row.el;
    });
    logic.placeRows(this.groups, groups, document.activeElement);
    held();
    if (focus !== null && before !== null) this.keepFocus(before, list, focus);
    this.drag.follow((key) => keys.has(key));
    this.menu.follow();
  }

  private renderHead(): void {
    const { shown } = this;
    const list = this.list();
    if (shown === null) return;
    const { entry, asked } = shown;
    const title = entry.title || asked.order.title;
    this.title.textContent = `${title === "" ? reviewTitle(entry) : t("reviews.file", { title })} · ${t(`reviews.kind.${asked.order.kind}`)}`;
    if (list) this.count.textContent = listFacts(list);
    // One that was begun goes on with "Fortsetzen" beside the reason why it waits.
    const isDraft = entry.stage === "draft";
    this.go.hidden = !isDraft;
    this.go.disabled = this.beginning || this.busy !== "";
    say(this.why, !isDraft ? "" : this.busy || (this.beginning ? t("reviews.list.begins") : ""));
    this.plain.hidden = !isDraft || this.plain.textContent === "";
  }

  private renderNotices({ entry, remarks }: OpenReview, { hints, outdated, suspects }: List): void {
    const tell = (box: HTMLElement, told: string) => {
      box.hidden = told === "";
      box.firstElementChild!.textContent = told;
    };
    tell(this.outdated, outdated ? t("reviews.list.outdated") : "");
    tell(this.suspects, logic.suspectsText(suspects));
    // Of one that was begun the side bar tells why it waits.
    const told = [...(entry.stage === "draft" ? remarks : []), ...hints].map(sentence);
    this.hints.replaceChildren(...told.map((hint) => make("p", "", hint)));
  }

  /** The element of a row, or a part of it, if it is in the page. */
  private element(key: string, part?: string): HTMLElement | null {
    let row: HTMLElement | null = null;
    for (const group of this.rows.values()) row ??= group.row(key);
    return row === null || part === undefined ? row : partOf(row, part);
  }

  private focused(): { key: string; part: string } | null {
    const active = document.activeElement;
    if (!(active instanceof HTMLElement) || !this.groups.contains(active)) return null;
    const key = active.closest<HTMLElement>("[data-key]")?.dataset.key;
    return key === undefined ? null : { key, part: active.dataset.part ?? "" };
  }

  /** The row worked on, or the first in sight, is where it was once what this returns is called. */
  private hold(working: string | null, now: ReadonlySet<string>): () => void {
    const { top, bottom } = this.body.getBoundingClientRect();
    const tops = new Map<string, number>();
    for (const row of this.groups.querySelectorAll<HTMLElement>("[data-key]")) {
      const box = lineOf(row).getBoundingClientRect();
      if (box.height > 0 && box.bottom > top && box.top < bottom) tops.set(row.dataset.key!, box.top);
    }
    const key = logic.heldRow([...tops.keys()], working, now);
    return () => {
      const row = key === null ? null : this.element(key);
      // A chapter that is closed takes its days with it.
      if (!visible(row)) return;
      const by = lineOf(row).getBoundingClientRect().top - tops.get(key!)!;
      if (Math.abs(by) >= 1) this.body.scrollTop += by;
    };
  }

  /** The row that had the focus went, or the part of it. */
  private keepFocus(before: List, after: List, { key, part }: { key: string; part: string }): void {
    const active = document.activeElement;
    if (active instanceof HTMLElement && this.groups.contains(active) && visible(active)) return;
    const { top, bottom } = this.body.getBoundingClientRect();
    for (const next of logic.focusAfter(before, after, key)) {
      const row = this.element(next.key);
      if (!visible(row)) continue;
      const box = lineOf(row).getBoundingClientRect();
      if (next.inSight && (box.top < top || box.bottom > bottom)) continue;
      if (this.focus(next.key, part)) return;
    }
    this.leaveRows();
  }

  /** The focus goes to what is there in any case. */
  private leaveRows(): void {
    (visible(this.go) && !this.go.disabled ? this.go : document.getElementById("review-title")!).focus({ preventScroll: true });
  }

  /** The part of a row, or what of it can take the focus. */
  private focus(key: string, part: string): boolean {
    // A title the core did not take is in its field.
    const names = [part, ...(part === "title" ? ["field"] : []), "more", "back", "fold"];
    const parts = names.map((name) => (name === "" ? null : this.element(key, name)));
    const target = parts.find((one) => visible(one));
    target?.focus({ preventScroll: true });
    // The next one may be just out of sight.
    target?.scrollIntoView({ block: "nearest" });
    return target !== undefined;
  }
}
