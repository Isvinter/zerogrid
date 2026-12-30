/**
 * Changing a finished calendar: what is chosen on its page, and what the side bar
 * offers for it. Nothing chosen: what goes for the whole sheet. The page itself is
 * `calendar-pages.ts`, the changes on their way are `calendar-edits.ts`.
 */
import { calendars, type CalendarEdit as Edit, type MadeCalendar } from "./api";
import { CalendarButtons } from "./calendar-buttons";
import { countTo, exchange, followed, isThere, leaveOut, pageName, placesOn, undoneText, whatChanged } from "./calendar-edit-logic";
import type { CalendarEdits, Changed, Step } from "./calendar-edits";
import type { MadeWork } from "./calendar-pages";
import { CalendarPhotos } from "./calendar-photo";
import { CalendarSpots } from "./calendar-spots";
import { CalendarTitles, type TitleField } from "./calendar-titles";
import { make } from "./gear-form";
import { leaveOnEscape } from "./message-preview";

export interface CalendarEditHost {
  edits: CalendarEdits;
  /** Where the panel stands. */
  el: HTMLElement;
  /** Gets the focus when a button that had it goes. */
  title: HTMLElement;
  /** Something is chosen, named so, and the rest of the side bar makes room for it; `null`: nothing. */
  chosen(name: string | null): void;
  /** Leafs to a page. */
  goTo(at: number): void;
  showError(e: unknown): void;
}

/** What is chosen. Its key goes with the changes, so that what waits finds the place it was meant for. */
interface Chosen {
  at: number;
  key: string;
}

const isText = (key: string): key is TitleField => key === "title" || key === "below";
/** A tick or a choice has nothing of its own to take back. */
const inText = (target: EventTarget | null): boolean =>
  target instanceof Element && target.closest("textarea, [contenteditable], input:not([type=checkbox], [type=radio])") !== null;

export class CalendarEditor {
  readonly spots: CalendarSpots;
  private readonly photos: CalendarPhotos;
  private readonly titles: CalendarTitles;
  private readonly buttons: CalendarButtons;
  /** What came of the last change, near the buttons: below the photos nobody would see it. */
  private readonly said = make("p");
  private work: MadeWork | null = null;
  private at = 0;
  private chosen: Chosen | null = null;
  /** The page whose picture is in sight; that of `at` may still be on its way. */
  private seenAt = 0;
  /** The pages are in sight. */
  private open = false;
  /** Counts the pages the user turned to: only who stays is led to what was taken back. */
  private turns = 0;
  private leading = false;

  constructor(private readonly host: CalendarEditHost) {
    this.spots = new CalendarSpots({
      choose: (key, byKey) => this.choose(key, byKey),
      crop: (photo, crop) => {
        const id = this.work?.entry.id;
        void this.send({ crop: { photo, crop } }).then((changed) => {
          // The page still shows where it was.
          if (changed === null && this.work?.entry.id === id) this.spots.drop();
          this.render();
        });
        this.render();
      },
      moved: () => this.render(),
    });
    this.photos = new CalendarPhotos({ chosen: (photo) => this.exchange(photo), showError: (e) => host.showError(e) });
    this.titles = new CalendarTitles({
      store: async (which, text) => (await this.send((now) => (now[which] === text ? null : which === "title" ? { title: text } : { below: text }))) !== null,
      entered: (which) => {
        if (this.chosen?.key !== which) this.take(which);
      },
      left: () => {
        if (this.chosen !== null && isText(this.chosen.key)) this.take(null);
      },
    });
    host.el.id = "calendar-edit";
    this.said.id = "calendar-said";
    this.said.setAttribute("role", "status");
    this.buttons = new CalendarButtons(host.el, this.titles.el, this.said, this.photos.el, {
      cut: () => this.change((_, at) => ({ next_cut: { sheet: at - 1 } })),
      count: (n) => this.change((now, at) => countTo(now, at, n)),
      colour: () => this.change((_, at) => ({ next_colour: { page: pageName(at) } })),
      proposed: () => this.change((now, at) => (now.pages[at]?.as_proposed === false ? { as_proposed: { page: pageName(at) } } : null)),
      undo: () => void this.undo(),
      other: () => this.togglePhotos(),
      crop: () => {
        if (this.spots.isMoving()) this.spots.stopMoving();
        else if (this.chosen) this.spots.startMoving(this.chosen.key);
        this.render();
      },
      reset: () => {
        this.spots.putBack();
        this.render();
      },
      automatic: () => this.cropAutomatic(),
      leaveOut: () => this.leaveOut(),
    });
    leaveOnEscape(
      () => this.open && this.chosen !== null,
      () => this.escape(),
    );
    document.addEventListener("keydown", (e) => this.keys(e));
    document.getElementById("calendar-pane")!.addEventListener("click", (e) => {
      const beside = e.target instanceof Element && e.target.closest("button") === null;
      if (beside && !this.spots.letGo()) this.choose(null);
    });
  }

  /** The keys may turn the pages. */
  mayTurn(): boolean {
    return this.chosen === null;
  }

  /** The calendar as it is now, with the page that comes into sight. */
  show(work: MadeWork, at: number): void {
    const other = this.work?.entry.id !== work.entry.id;
    if (other || at !== this.at) {
      this.leave();
      if (!this.leading) this.turns++;
      this.tell("");
    }
    if (other) this.spots.clear();
    this.open = true;
    this.work = work;
    this.at = at;
    if (this.chosen !== null && !isThere(work.made, at, this.chosen.key)) {
      this.spots.stopMoving(true);
      this.closePhotos();
      this.chosen = null;
    }
    this.titles.show(work);
    this.render();
  }

  /** The picture of a page is in sight. */
  seen(work: MadeWork, at: number): void {
    this.seenAt = at;
    this.spots.show(work, at);
    this.settle();
    this.render();
  }

  /** The pages go out of sight. */
  close(): void {
    this.leave();
    this.open = false;
    this.turns++;
    this.photos.close();
  }

  /** Stores what was typed or moved. */
  commit(): void {
    this.titles.commit();
    this.spots.tell();
  }

  /** Stores what was typed or moved and waits for all changes of `id`: the text that is not stored then, or `change` if anything else was not. */
  async unstored(id: string): Promise<TitleField | "change" | null> {
    this.commit();
    const made = await this.host.edits.settled(id);
    const text = this.work?.entry.id === id ? await this.titles.unstored() : null;
    return text ?? (made ? null : "change");
  }

  /** Makes a change of `id` that is asked for elsewhere in the side bar; what becomes of it is told here as well. */
  store(id: string, step: Step, on: Chosen | null = null, wanted?: string): Promise<Changed | null> {
    this.tell("");
    return this.after(id, this.host.edits.send(id, step, (changed) => this.follow(changed, on, wanted)));
  }

  /** Says what came of a change; the next one takes it back. */
  tell(text: string, isError = false): void {
    this.said.className = isError ? "book-said" : "gear-note";
    this.said.textContent = text;
    if (isError) this.said.scrollIntoView({ block: "nearest" });
  }

  newEdits(): number {
    return this.titles.newEdits();
  }

  /** The calendar is deleted, or the account changes. */
  forget(): void {
    this.titles.forget();
    this.tell("");
    this.photos.close();
    this.spots.clear();
    this.chosen = null;
    this.work = null;
    this.turns++;
    this.host.chosen(null);
  }

  // --- choosing ------------------------------------------------------------------------

  private choose(key: string | null, byKey = false): void {
    if (this.work === null || !this.open) return;
    // The picture still in sight may be the last one, or that of the page before, with places of the same names.
    if (key !== null && (this.seenAt !== this.at || !isThere(this.work.made, this.at, key))) return;
    if (key !== null && isText(key)) {
      // The fields are hidden while a photo is chosen, and take no focus then.
      this.take(key);
      this.titles.focus(key);
      return;
    }
    if (key !== (this.chosen?.key ?? null)) {
      this.take(key);
      // For an empty field there is nothing else to do.
      if (key?.startsWith("empty:")) this.togglePhotos();
    }
    if (key !== null && byKey && !this.spots.isMoving()) this.buttons.focusPhoto();
  }

  private take(key: string | null): void {
    if (this.work === null || !this.open) return;
    this.leave();
    this.chosen = key !== null && isThere(this.work.made, this.at, key) ? { at: this.at, key } : null;
    this.render();
  }

  /** What is chosen is no longer: what was typed or moved is stored. */
  private leave(): void {
    this.commit();
    this.spots.stopMoving();
    this.closePhotos();
    this.chosen = null;
  }

  private escape(): void {
    if (this.spots.isMoving()) {
      this.spots.stopMoving(true);
      this.render();
      return;
    }
    const key = this.chosen?.key;
    this.choose(null);
    if (key !== undefined) this.spots.focus(key);
  }

  private togglePhotos(): void {
    if (this.photos.isOpen) this.closePhotos();
    else this.showPhotos(true);
    this.render();
  }

  /** The photos go, and the focus with them: the button that shows them gets it, or what `render` finds then. */
  private closePhotos(): void {
    if (this.photos.el.contains(document.activeElement)) this.buttons.focusPhoto();
    this.photos.close();
  }

  private showPhotos(other: boolean): void {
    if (this.work !== null && this.chosen !== null) this.photos.show({ work: this.work, at: this.at, key: this.chosen.key }, other);
  }

  // --- changing -------------------------------------------------------------------------

  /** Asks for a change of the calendar as it is when its turn comes; `null`: it was not made. */
  private async send(edit: Edit | ((now: MadeCalendar) => Edit | null), on: Chosen | null = this.chosen, wanted?: string): Promise<Changed | null> {
    const { work } = this;
    if (work === null) return null;
    const { id } = work.entry;
    const step: Step = ({ made }) => {
      const asked = typeof edit === "function" ? (made && edit(made)) : edit;
      return asked === null ? null : calendars.edit(id, asked);
    };
    return this.store(id, step, on, wanted);
  }

  /** What was sent shows at once that it is on its way, and at the end that nothing is any more. */
  private async after(id: string, sent: Promise<Changed | null>): Promise<Changed | null> {
    this.render();
    const changed = await sent;
    await this.host.edits.settled(id);
    this.settle();
    this.render();
    return changed;
  }

  /** The place that was changed, and the chosen one, are where their photos are now. */
  private follow({ before, after }: Changed, on: Chosen | null, wanted?: string): void {
    if (before.made === null || after.made === null) return;
    const now = (one: Chosen, photo?: string) => followed(before.made!, after.made!, one.at, one.key, photo);
    const { chosen } = this;
    if (on !== null && on !== chosen) on.key = now(on, wanted) ?? on.key;
    if (chosen === null || this.work?.entry.id !== after.entry.id) return;
    const key = now(chosen, on === chosen ? wanted : undefined);
    if (key === null) {
      this.spots.stopMoving(true);
      this.closePhotos();
      this.chosen = null;
    } else chosen.key = key;
  }

  /** A change of the page in sight. */
  private change(edit: (now: MadeCalendar, at: number) => Edit | null): void {
    const { at } = this;
    void this.send((now) => edit(now, at));
  }

  /** One after the other: a second choice is for the photo that is there by then. */
  private exchange(photo: string): void {
    const on = this.chosen;
    if (on === null) return;
    // It stays there, and what is moved is stored first.
    this.spots.stopMoving();
    void this.send((now) => exchange(now, on.at, on.key, photo), on, photo);
  }

  private leaveOut(): void {
    const on = this.chosen;
    if (on === null) return;
    this.spots.stopMoving();
    void this.send((now) => leaveOut(now, on.at, on.key), on);
    this.take(null);
  }

  private cropAutomatic(): void {
    const { photo } = this.place() ?? {};
    if (!photo) return;
    this.spots.stopMoving();
    const stored = this.send({ crop: { photo, crop: null } }).then((changed) => changed !== null);
    void this.spots.undoCrop(photo, stored).then(() => this.render());
  }

  private async undo(): Promise<void> {
    if (this.work === null || !this.open) return;
    this.commit();
    this.spots.stopMoving();
    const { id } = this.work.entry;
    const { turns, chosen } = this;
    this.tell("");
    const step: Step = (now) => (now.undo ? calendars.undo(id) : null);
    const changed = await this.after(id, this.host.edits.undo(id, step, (done) => this.follow(done, chosen)));
    if (changed === null || !this.open || this.work?.entry.id !== id) return;
    this.tellUndone(changed, turns === this.turns);
  }

  private tellUndone({ before, after }: Changed, stays: boolean): void {
    if (before.made === null || after.made === null) return;
    const what = whatChanged(before.made, after.made, this.at);
    if (what !== null && what.at !== this.at && stays) {
      this.leading = true;
      this.host.goTo(what.at);
      this.leading = false;
    }
    this.tell(undoneText(after.made, what, this.at));
  }

  private keys(e: KeyboardEvent): void {
    if (!this.open || e.defaultPrevented || e.key.toLowerCase() !== "z" || !(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey) return;
    if (inText(e.target) || document.querySelector("dialog[open], [role=dialog]:not([hidden]), [role=menu]") !== null) return;
    if (!this.canUndo()) return;
    e.preventDefault();
    if (!e.repeat) void this.undo();
  }

  private canUndo(): boolean {
    return this.work !== null && (this.work.undo || this.host.edits.busy(this.work.entry.id));
  }

  /** Nothing is on its way: where the page in sight is that of the calendar, it is right as it is. */
  private settle(): void {
    if (this.work !== null && !this.host.edits.busy(this.work.entry.id) && this.spots.shows(this.work.made)) this.spots.settle();
  }

  // --- the side bar ----------------------------------------------------------------------

  private place() {
    return this.work === null || this.chosen === null ? undefined : placesOn(this.work.made, this.at).find(({ key }) => key === this.chosen!.key);
  }

  private render(): void {
    const { work, at, chosen, spots } = this;
    if (work === null || !this.open) return;
    const focused = document.activeElement;
    // What stands above the photos comes and goes: the one just pressed must not move away under the hand.
    const held = focused !== null && this.photos.el.contains(focused) ? focused : null;
    const top = held?.getBoundingClientRect().top ?? 0;
    spots.mark(chosen?.key ?? null);
    const place = this.place();
    const field = place === undefined || isText(place.key) ? null : place;
    this.host.chosen(field?.name ?? null);
    this.titles.el.hidden = field !== null || at !== 0;
    if (field !== null && this.photos.isOpen) this.showPhotos(false);
    this.buttons.render({ work, at, field: field?.key ?? null, undo: this.canUndo(), photosOpen: this.photos.isOpen, spots });
    if (focused instanceof HTMLElement && this.host.el.contains(focused) && focused.closest("[hidden]") !== null) {
      const { undo } = this.buttons;
      (undo.hidden ? this.host.title : undo).focus({ preventScroll: true });
    }
    if (held?.isConnected && this.photos.isOpen) document.getElementById("sidebar")!.scrollTop += held.getBoundingClientRect().top - top;
  }
}
