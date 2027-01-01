/**
 * What photo books, photo calendars and reviews have in common on the page: their rows in
 * the list of "Kreativ", the page of one with its progress or the reason why it
 * waits, going on, deleting, and the word when one is done. The core makes them, one
 * at a time, whatever area is in sight. `books-view.ts`, `calendar-view.ts` and
 * `review-view.ts` add the rest.
 */
import { closeMenu, type BarAction } from "./action-bar";
import type { BookEntry, ReviewStage } from "./api";
import { haltText, kindOf, newerRunning, workOf, type BookKind, type RunningWork } from "./books-logic";
import type { CreativeList, Listed, Many, One } from "./creative-list";
import { menuOf, ProgressBox, workRow } from "./creative-row";
import { make } from "./gear-form";
import { t } from "./i18n";
import type { MessageAction } from "./incoming";
import { parentOf, type Section } from "./shell";

/** What the entries of all kinds have. */
export type WorkEntry = Pick<BookEntry, "id" | "title" | "cover" | "created_ms" | "unread"> & { stage: ReviewStage };
export interface OpenWork<E> {
  entry: E;
  remarks: string[];
}

export interface WorkHost {
  show(section: Section): void;
  current(): Section;
  showMessage(text: string, kind?: "info" | "error"): void;
  /** Says what came by itself, without taking away a message with a button; what it returns takes the text back. */
  tell(text: string, action: MessageAction): () => void;
  showError(e: unknown): void;
  confirm(text: string): Promise<boolean>;
  /** The pages of a finished one come into sight, or go: `hasPages` tells. */
  arrange(): void;
}

/** What the core does with them. */
export interface WorkCore<E, R> {
  overview(): Promise<{ entries: E[]; running: R | null }>;
  /** The remarks of one, the reason why it waits first. */
  remarks(id: string): Promise<string[]>;
  cancel(): Promise<void>;
  resume(id: string, plain: boolean): Promise<void>;
  delete(id: string): Promise<void>;
}

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

export abstract class WorkView<E extends WorkEntry, R extends RunningWork, O extends OpenWork<E>> implements Listed {
  /** For the self-test only: answers questions instead of the dialog. */
  autoConfirm: ((question: string) => boolean) | null = null;

  /** The one of the page "Fotobuch", "Fotokalender" or "Rückblick". */
  protected shown: O | null = null;
  /** Counts the openings: only the newest one counts. */
  protected opens = 0;
  private entries: E[] | null = null;
  private running: R | null = null;
  /** The running one was told to stop. */
  private stopping = false;
  /** The one whose end is still to be told. */
  private awaited: string | null = null;
  /** The one just ordered, until its page stands. */
  private opening: string | null = null;
  /** Takes back what was told of the end of one outside its page, by id: it is opened, or made again. */
  private readonly told = new Map<string, () => void>();
  /** Why those wait that did not simply stop, by id. */
  private reasons = new Map<string, string[]>();
  /** Counts the readings of the list: only the newest answer counts. */
  private loads = 0;
  /** Counts what was told of the progress. */
  private steps = 0;
  /** Counts the changes of finished ones. */
  private changes = 0;
  private section: Section | null = null;
  readonly many: Many;
  readonly beginsAnytime: boolean = false;
  private readonly inRow: ProgressBox;
  private readonly onPage: ProgressBox;

  protected constructor(
    readonly one: One,
    private readonly ownPage: Section,
    private readonly newPage: Section,
    private readonly core: WorkCore<E, R>,
    private readonly list: CreativeList,
    protected readonly host: WorkHost,
  ) {
    this.many = `${one}s`;
    this.inRow = new ProgressBox(`${this.many}-cancel`, () => void this.cancel());
    this.onPage = new ProgressBox(`${one}-cancel`, () => void this.cancel());
    this.at("resume").addEventListener("click", () => this.resumeShown(false));
    this.at("resume-plain").addEventListener("click", () => this.resumeShown(true));
    this.at("progress").append(this.onPage.el, make("p", "gear-note", t(`${this.many}.progress.leave`)));
    menuOf(this.at("more"), () => (this.shown === null ? [] : [...this.actions(this.shown), this.deletion(this.shown.entry)]));
    list.add(this);
  }

  // --- what each kind has of its own --------------------------------------------------

  protected abstract read(id: string): Promise<O>;
  /** What is told of the progress. */
  protected abstract progressOf(running: R): string;
  /** The title, or what stands for it. */
  protected abstract titleOf(entry: E): string;
  /** The title that was ordered, if any. */
  protected abstract orderedTitle(open: O): string;
  protected abstract factsOf(entry: E, kind: BookKind): string;
  protected abstract coverUrl(id: string, key: string): string;
  /** What "⋯" offers besides deleting. */
  protected abstract actions(open: O): BarAction[];
  /** Shows or hides the pages, as `hasPages` says. */
  abstract arrange(): void;
  /** One is read to be shown; `other`: another than before. */
  protected abstract opened(open: O, other: boolean): void;
  /** One was made to the end while something else is in sight. */
  protected finished(_id: string): void {}
  /** One is deleted; without `id`, the account changes. */
  protected abstract forget(id?: string): void;

  // --- one of them --------------------------------------------------------------------

  /** Shows it; its progress if it is the one being made. */
  async open(id: string): Promise<void> {
    const opened = ++this.opens;
    const open = await this.read(id);
    if (opened !== this.opens) return;
    const other = this.shown?.entry.id !== id;
    if (other) $<HTMLDetailsElement>(`${this.one}-remarks`).open = false;
    this.shown = open;
    this.opened(open, other);
    this.renderShown();
    this.told.get(id)?.();
    const comes = this.host.current() !== this.ownPage;
    if (comes) this.host.show(this.ownPage);
    // Also if a button went with the redraw that had the focus.
    const focused = document.activeElement;
    if (comes || focused === null || focused === document.body || focused.closest("[hidden]") !== null) {
      this.at("title").focus({ preventScroll: true });
    }
  }

  /** The one of the page, also while another area is in sight. */
  shownId(): string | null {
    return this.shown?.entry.id ?? null;
  }

  /** The pages of a finished one are in sight, in place of the map. */
  hasPages(): boolean {
    return this.host.current() === this.ownPage && this.shownKind() === "finished";
  }

  /** What can be done with the one of the page; `null`: there is none. */
  protected shownKind(): BookKind | null {
    return this.shown === null ? null : kindOf(this.shown.entry, this.running);
  }

  /** A change is stored, and this is what came of it. */
  protected changed(open: O): void {
    const { entry } = open;
    this.changes++;
    this.entries = this.entries?.map((other) => (other.id === entry.id ? entry : other)) ?? null;
    if (this.host.current() === "creative") this.list.render();
    if (this.shown?.entry.id !== entry.id) return;
    this.shown = open;
    this.renderHead();
    this.arrange();
  }

  /** Reads the list again, and tells the end of one that was being made. */
  async refresh(): Promise<void> {
    const load = ++this.loads;
    const { steps, changes } = this;
    const { entries, running } = await this.core.overview();
    const reasons = new Map<string, string[]>();
    await Promise.all(
      entries
        .filter((entry) => kindOf(entry, running) === "halted" && entry.stage !== "stopped")
        .map(async ({ id }) => {
          // Without a reason the row still says that it waits.
          const remarks = await this.core.remarks(id).catch(() => null);
          if (remarks) reasons.set(id, remarks);
        }),
    );
    if (load !== this.loads) return;
    // Read before a change that is shown already.
    if (changes !== this.changes) return this.refresh();
    this.entries = entries;
    this.reasons = reasons;
    this.setRunning(newerRunning(running, this.running, steps !== this.steps));
    this.list.render();
    // It may have been opened before it was known to be made.
    if (running !== null && this.host.current() === this.ownPage) this.renderShown();
    if (running !== null) this.awaited = workOf(running);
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
    this.forget();
    this.entries = null;
    this.reasons.clear();
    this.awaited = null;
    this.opening = null;
    this.shown = null;
    for (const name of ["title", "facts", "remarks-list"]) this.at(name).replaceChildren();
    this.setRunning(null);
    this.list.render();
    const section = this.host.current();
    if (section === this.newPage || section === this.ownPage) this.host.show("creative");
  }

  /** `section` came into sight. */
  setActive(section: Section): void {
    const before = this.section;
    this.section = section;
    // One still being read must not come into sight over what was chosen meanwhile.
    if (section !== this.ownPage) this.opens++;
    // The last reading may have failed, and with it the end of one be unknown.
    const comes = parentOf(section) === "creative" && (before === null || parentOf(before) !== "creative");
    if (comes || section === "creative") void this.act(() => this.refresh());
    if (section !== "creative" || (before !== this.ownPage && before !== this.newPage)) return;
    // Back with "‹ Kreativ", which went with its page. The rail keeps the focus it has.
    if ($("rail").contains(document.activeElement)) return;
    const row = before === this.ownPage && this.shown ? document.getElementById(`${this.one}-row-${this.shown.entry.id}`) : null;
    (row ?? $(`${this.many}-new`)).focus({ preventScroll: true });
  }

  /** How far the one being made is, as the core tells it. */
  progress(running: R): void {
    this.steps++;
    this.setRunning(running);
  }

  private setRunning(running: R | null): void {
    const before = this.running;
    this.running = running;
    if (running === null || before === null || workOf(running) !== workOf(before)) this.stopping = false;
    if ((before === null) !== (running === null)) this.list.madeChanged();
    const said = running === null ? "" : this.progressOf(running);
    if (running !== null) {
      this.told.get(workOf(running))?.();
      for (const box of [this.inRow, this.onPage]) box.update(running, said, this.stopping);
    }
    // Said once for each stage: every photo would be too much to listen to.
    const same = running !== null && before !== null && running.stage === before.stage && workOf(running) === workOf(before);
    if (!same && running !== before) $(`${this.many}-live`).textContent = said;
  }

  /** The form ordered `id`, which is being made now. */
  protected async created(id: string): Promise<void> {
    await this.act(async () => {
      if (this.host.current() === this.newPage) {
        this.opening = id;
        try {
          await this.refresh();
          if (this.opening === id && this.host.current() === this.newPage) await this.open(id);
        } finally {
          this.opening = null;
        }
      }
      // It may have ended meanwhile.
      this.awaited = id;
      await this.refresh();
    });
  }

  /** `id` is no longer being made: it opens for who still waits for it, others are told. */
  private async ended(id: string): Promise<void> {
    if (this.opening === id) return;
    if (this.host.current() === this.ownPage && this.shown?.entry.id === id) {
      await this.open(id);
      return;
    }
    const entry = this.entries?.find((e) => e.id === id);
    if (entry?.stage === "finished") this.finished(id);
    // Stopped: the user knows. A draft was not begun.
    if (!entry || entry.stage === "stopped" || entry.stage === "draft" || entry.stage === null) return;
    // In the list its row says why it waits.
    if (entry.stage !== "finished" && this.host.current() === "creative") return;
    const text =
      entry.stage === "finished"
        ? t(`${this.many}.finished`, { title: this.titleOf(entry) })
        : t(`${this.many}.waits`, { reason: haltText(entry.stage, this.reasons.get(id) ?? [], this.many) });
    this.told.set(id, this.host.tell(text, { label: t("books.open"), run: () => this.open(id) }));
  }

  private async cancel(): Promise<void> {
    if (this.running === null || this.stopping) return;
    this.stopping = true;
    // The button is greyed out and would take the focus with it.
    const focused = document.activeElement?.id;
    if (focused === `${this.one}-cancel`) this.at("title").focus({ preventScroll: true });
    if (focused === `${this.many}-cancel`) this.at(`row-${workOf(this.running)}`).focus({ preventScroll: true });
    this.setRunning(this.running);
    $(`${this.many}-live`).textContent = t("books.stopping");
    try {
      await this.core.cancel();
    } catch (e) {
      this.stopping = false;
      this.setRunning(this.running);
      this.host.showError(e);
    }
  }

  /** Goes on with one; `plain`: without asking a model. */
  protected resume(id: string, plain: boolean): Promise<void> {
    return this.act(async () => {
      await this.core.resume(id, plain);
      this.awaited = id;
      await this.refresh();
      if (this.shown?.entry.id === id && this.host.current() === this.ownPage) await this.open(id);
    });
  }

  private resumeShown(plain: boolean): void {
    if (this.shown) void this.resume(this.shown.entry.id, plain);
  }

  private async remove(entry: E): Promise<void> {
    const kind = kindOf(entry, null);
    // Of a newer one the title may not be known.
    const known = kind === "newer" ? entry.title !== "" : kind !== "unreadable";
    const question = known
      ? t(`${this.many}.delete.confirm`, { title: this.titleOf(entry) })
      : t(`${this.many}.delete.confirm.unreadable`);
    if (!(this.autoConfirm ? this.autoConfirm(question) : await this.host.confirm(question))) return;
    await this.core.delete(entry.id);
    this.forget(entry.id);
    if (this.host.current() === this.ownPage) this.host.show("creative");
    await this.refresh();
    $(`${this.many}-new`).focus({ preventScroll: true });
  }

  protected async act(run: () => Promise<void>): Promise<void> {
    try {
      await run();
    } catch (e) {
      this.host.showError(e);
    }
  }

  // --- the row in the list --------------------------------------------------------------

  listed(): E[] | null {
    return this.entries;
  }

  isMaking(): boolean {
    return this.running !== null;
  }

  rowOf(id: string): HTMLLIElement {
    const entry = this.entries!.find((e) => e.id === id)!;
    const kind = kindOf(entry, this.running);
    // Out of sight no cover is asked for: each takes time to draw. `setActive` draws the list again.
    const seen = this.host.current() === "creative" && entry.cover !== null;
    return workRow({
      one: this.one,
      many: this.many,
      entry,
      kind,
      title: this.titleOf(entry),
      facts: this.factsOf(entry, kind),
      cover: seen ? this.coverUrl(entry.id, entry.cover!) : null,
      reason: kind === "halted" ? haltText(entry.stage, this.reasons.get(id) ?? [], this.many) : "",
      progress: this.inRow.el,
      open: () => void this.act(() => this.open(id)),
      resume: (plain) => void this.resume(id, plain),
      deletion: this.deletion(entry),
    });
  }

  // --- its page ---------------------------------------------------------------------------

  /** An element of the page of one. */
  protected at(name: string): HTMLElement {
    return $(`${this.one}-${name}`);
  }

  private renderShown(): void {
    if (!this.shown) return;
    const { entry, remarks } = this.shown;
    const kind = kindOf(entry, this.running);
    closeMenu(this.at("more"));
    this.renderHead();
    // The one being made can neither be deleted nor made again.
    this.at("more").hidden = kind === "running";
    this.at("progress").hidden = kind !== "running";
    this.at("halted").hidden = kind !== "halted";
    if (kind === "halted") this.at("reason").textContent = haltText(entry.stage, remarks, this.many);
    this.at("finished").hidden = kind !== "finished";
    this.at("resume-plain").hidden = entry.stage !== "model_gone";
    this.at("remarks").hidden = kind !== "finished" || remarks.length === 0;
    this.at("remarks-count").textContent = t(`${this.many}.remarks`, { n: remarks.length });
    this.at("remarks-list").replaceChildren(...remarks.map((remark) => make("li", "", remark)));
    if (this.host.current() === this.ownPage) this.host.arrange();
  }

  private renderHead(): void {
    if (!this.shown) return;
    const { entry } = this.shown;
    // Until it is finished, the one that was ordered.
    const ordered = entry.stage === "finished" ? "" : entry.title || this.orderedTitle(this.shown);
    this.at("title").textContent = ordered || this.titleOf(entry);
    const facts = this.factsOf(entry, kindOf(entry, this.running));
    this.at("facts").textContent = facts;
    this.at("facts").hidden = facts === "";
  }

  private deletion(entry: E): BarAction {
    return { id: "delete", label: t(`${this.many}.delete.named`), danger: true, run: () => void this.act(() => this.remove(entry)) };
  }
}
