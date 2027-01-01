/**
 * Changing the pages of a finished calendar or review: what is chosen on the page in
 * sight, and what the side bar offers for it. Nothing chosen: what goes for the whole
 * page. What the two differ in they hand in as `PageOwn`, as `calendar-edit.ts` does.
 * The pages themselves are `page-turner.ts`, the changes on their way `page-edits.ts`.
 */
import type { Crop } from "./api";
import { make } from "./gear-form";
import { currentLocale, t } from "./i18n";
import { leaveOnEscape } from "./message-preview";
import { oneForEach, PageButtons } from "./page-buttons";
import { exchange, isThere, leaveOut, placesOn, speakWith, spotsOn, takeAlong, undoneText, whatChanged, type Meant } from "./page-edit-logic";
import type { Changed, Opened, Step } from "./page-edits";
import type { Paged, PageEditHost, PageKind, PageOwn, PageTools, PageWork } from "./page-kind";
import { PagePhotos } from "./page-photos";
import { SpotButtons } from "./page-spots";
import { PageTexts } from "./page-texts";

speakWith(t, currentLocale);

/** What is chosen. Its key goes with the changes, so that what waits finds the place it was meant for. */
type Chosen = Meant & { key: string };

/** A tick or a choice has nothing of its own to take back. */
const inText = (target: EventTarget | null): boolean =>
  target instanceof Element && target.closest("textarea, [contenteditable], input:not([type=checkbox], [type=radio])") !== null;

export class PageEditor<O extends Opened<M>, M extends Paged, E, K extends string> {
  readonly spots: SpotButtons;
  private readonly kind: PageKind<M, E, K>;
  private readonly photos: PagePhotos<M>;
  private readonly texts: PageTexts<M, K>;
  private readonly tools: PageTools<M>;
  private readonly buttons: PageButtons<M>;
  /** What came of the last change, near the buttons: below the photos nobody would see it. */
  private readonly said = make("p");
  private work: PageWork<M> | null = null;
  private at = 0;
  private chosen: Chosen | null = null;
  /** What the changes on their way are meant for, each with the id of its work. */
  private waiting: { id: string; on: Meant }[] = [];
  /** The page whose picture is in sight; that of `at` may still be on its way. `null`: it has another place by now. */
  private seenAt: number | null = 0;
  /** The pages are in sight. */
  private open = false;
  /** Counts the pages the user turned to: only who stays is led to what was taken back. */
  private turns = 0;
  private leading = false;

  constructor(
    private readonly host: PageEditHost<O>,
    private readonly own: PageOwn<O, M, E, K>,
  ) {
    const { one, kind } = own;
    this.kind = kind;
    this.spots = new SpotButtons({
      rest: { stage: `${one}-stage`, title: host.title.id },
      photoUrl: (id, photo, small) => own.photoUrl(id, photo, small),
      choose: (key, byKey) => this.choose(key, byKey),
      crop: (photo, crop) => {
        const id = this.work?.entry.id;
        void this.crop(photo, crop).then((changed) => {
          // The page still shows where it was.
          if (changed === null && this.work?.entry.id === id) this.spots.drop();
          this.render();
        });
        this.render();
      },
      moved: () => this.render(),
    });
    this.photos = new PagePhotos(one, kind, {
      offer: (id, made, at) => own.offer(id, made, at),
      chosen: (photo) => this.exchange(photo),
      showError: (e) => host.showError(e),
    });
    this.texts = new PageTexts(one, kind, own.fields, {
      store: (at, key, text) => this.write(at, key, text),
      entered: (key) => {
        if (this.chosen?.key !== key) this.take(key);
      },
      left: () => {
        if (this.chosen !== null && this.texts.has(this.chosen.key)) this.take(null);
      },
    });
    this.tools = own.tools(this.texts.boxes, (edit) => this.change(edit));
    this.buttons = new PageButtons(one, kind, {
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
    this.said.id = `${one}-said`;
    this.said.setAttribute("role", "status");
    const { el } = host;
    el.id = `${one}-edit`;
    el.setAttribute("role", "group");
    el.setAttribute("aria-label", t(kind.words.edit));
    el.append(...this.tools.parts, ...this.buttons.parts, this.said, this.photos.el);
    oneForEach(el);
    leaveOnEscape(
      () => this.open && this.chosen !== null,
      () => this.escape(),
    );
    document.addEventListener("keydown", (e) => this.keys(e));
    document.getElementById(`${one}-pane`)!.addEventListener("click", (e) => {
      const beside = e.target instanceof Element && e.target.closest("button") === null;
      if (beside && !this.spots.letGo()) this.choose(null);
    });
  }

  /** The keys may turn the pages. */
  mayTurn(): boolean {
    return this.chosen === null;
  }

  /** The work as it is now, with the page that comes into sight. */
  show(work: PageWork<M>, at: number): void {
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
    if (this.chosen !== null && !isThere(this.kind, work.made, at, this.chosen.key)) this.lose();
    this.texts.show(work.entry.id, work.made, at);
    this.render();
  }

  /** The picture of a page is in sight. */
  seen(work: PageWork<M>, at: number): void {
    this.seenAt = at;
    this.spots.put(spotsOn(this.kind, work, at));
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
    this.texts.commit();
    this.spots.tell();
  }

  /** Stores what was typed or moved and waits for all changes of `id`: the text that is not stored then, or `change` if anything else was not. */
  async unstored(id: string): Promise<K | "change" | null> {
    this.commit();
    const made = await this.host.edits.settled(id);
    const text = this.work?.entry.id === id ? await this.texts.unstored() : null;
    return text ?? (made ? null : "change");
  }

  /**
   * Makes a change of `id`, also one that is asked for elsewhere in the side bar; what
   * becomes of it is told here. `on`: what it is meant for, where `wanted` is to come.
   */
  async store(id: string, step: Step<O>, on: Meant | null = null, wanted?: string): Promise<Changed<O> | null> {
    this.tell("");
    const waits = on === null ? [] : [{ id, on }];
    this.waiting.push(...waits);
    const changed = await this.after(id, this.host.edits.send(id, step, (done) => this.follow(done, on, wanted)));
    this.waiting = this.waiting.filter((one) => !waits.includes(one));
    return changed;
  }

  /** Says what came of a change; the next one takes it back. */
  tell(text: string, isError = false): void {
    this.said.className = isError ? "book-said" : "gear-note";
    this.said.textContent = text;
    if (isError) this.said.scrollIntoView({ block: "nearest" });
  }

  newEdits(): number {
    return this.texts.newEdits();
  }

  /** The work is deleted, or the account changes. */
  forget(): void {
    this.texts.forget();
    this.tell("");
    this.photos.close();
    this.spots.clear();
    this.chosen = null;
    this.work = null;
    this.turns++;
    this.host.chosen(null);
  }

  // --- choosing ------------------------------------------------------------------------

  /** Chooses a place of the page in sight, as a click on it does; `null`: nothing. */
  choose(key: string | null, byKey = false): void {
    if (this.work === null || !this.open) return;
    // The picture still in sight may be the last one, or that of the page before, with places of the same names.
    if (key !== null && (this.seenAt !== this.at || !isThere(this.kind, this.work.made, this.at, key))) return;
    if (key !== null && this.texts.has(key)) {
      // The fields are hidden while a photo is chosen, and take no focus then.
      this.take(key);
      this.texts.focus(key);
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
    this.chosen = key !== null && isThere(this.kind, this.work.made, this.at, key) ? { at: this.at, key } : null;
    this.render();
  }

  /** What is chosen is no longer: what was typed or moved is stored. */
  private leave(): void {
    this.commit();
    this.spots.stopMoving();
    this.closePhotos();
    this.chosen = null;
  }

  /** What is chosen is not there any more. */
  private lose(): void {
    this.spots.stopMoving(true);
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
    if (this.work === null || this.chosen === null) return;
    const { entry, made } = this.work;
    this.photos.show({ id: entry.id, made, at: this.at, key: this.chosen.key }, other);
  }

  // --- changing -------------------------------------------------------------------------

  /** A change of the page in sight, see `ChangePage`. */
  async change(edit: (now: M, at: number) => E | null): Promise<number | null> {
    const on: Meant = { at: this.at, key: null };
    const id = this.work?.entry.id;
    const { turns } = this;
    const changed = await this.send(on, edit);
    return changed !== null && this.open && this.work?.entry.id === id && turns === this.turns ? on.at : null;
  }

  /** Asks for a change of the work as it is when its turn comes, `on` the page or place it is meant for; `null`: it was not made. */
  private async send(on: Meant, edit: (now: M, at: number) => E | null, wanted?: string): Promise<Changed<O> | null> {
    const { work } = this;
    if (work === null) return null;
    const { id } = work.entry;
    const step: Step<O> = ({ made }) => {
      // With its page what was to be changed is gone.
      const asked = made === null || on.at === null ? null : edit(made, on.at);
      return asked === null ? null : this.own.edit(id, asked);
    };
    return this.store(id, step, on, wanted);
  }

  /** What was sent shows at once that it is on its way, and at the end that nothing is any more. */
  private async after(id: string, sent: Promise<Changed<O> | null>): Promise<Changed<O> | null> {
    this.render();
    const changed = await sent;
    await this.host.edits.settled(id);
    this.settle();
    this.render();
    return changed;
  }

  /** The page in sight, the place that was changed, the chosen one and all that waits are where they are now. */
  private follow({ before, after }: Changed<O>, on: Meant | null, wanted?: string): void {
    const [had, made] = [before.made, after.made];
    if (had === null || made === null) return;
    const { id } = after.entry;
    const isShown = this.work?.entry.id === id;
    const waiting = this.waiting.filter((one) => one.id === id).map((one) => one.on);
    const chosen = isShown ? this.chosen : null;
    const stays = takeAlong(this.kind, had, made, { chosen, on, wanted, waiting });
    if (!isShown) return;
    if (!stays) this.lose();
    const pageAfter = (at: number) => this.kind.pageAfter(had, made, at);
    this.texts.follow(made, pageAfter);
    const now = pageAfter(this.at);
    if (now === this.at) return;
    // Of a page that is gone the next one takes the place.
    this.at = now ?? Math.min(this.at, made.pages.length - 1);
    this.seenAt = null;
    this.host.moved(this.at);
  }

  private crop(photo: string, crop: Crop | null): Promise<Changed<O> | null> {
    return this.send(this.chosen ?? { at: this.at, key: null }, () => this.kind.crop(photo, crop));
  }

  private async write(at: number, key: K, text: string): Promise<boolean> {
    const isSo = (now: M, on: number) => this.kind.texts(now, on).find((one) => one.key === key)?.text === text;
    return (await this.send({ at, key }, (now, on) => (isSo(now, on) ? null : this.kind.write(now, on, key, text)))) !== null;
  }

  /** One after the other: a second choice is for the photo that is there by then. */
  private exchange(photo: string): void {
    const on = this.chosen;
    if (on === null) return;
    // It stays there, and what is moved is stored first.
    this.spots.stopMoving();
    void this.send(on, (now, at) => exchange(this.kind, now, at, on.key, photo), photo);
  }

  private leaveOut(): void {
    const on = this.chosen;
    if (on === null) return;
    this.spots.stopMoving();
    void this.send(on, (now, at) => leaveOut(this.kind, now, at, on.key));
    this.take(null);
  }

  private cropAutomatic(): void {
    const { photo } = this.place() ?? {};
    if (!photo) return;
    this.spots.stopMoving();
    const stored = this.crop(photo, null).then((changed) => changed !== null);
    void this.spots.undoCrop(photo, stored).then(() => this.render());
  }

  private async undo(): Promise<void> {
    if (this.work === null || !this.open) return;
    this.commit();
    this.spots.stopMoving();
    const { id } = this.work.entry;
    const { turns, chosen } = this;
    this.tell("");
    const step: Step<O> = (now) => (now.undo ? this.own.undo(id) : null);
    const changed = await this.after(id, this.host.edits.undo(id, step, (done) => this.follow(done, chosen)));
    if (changed === null || !this.open || this.work?.entry.id !== id) return;
    this.tellUndone(changed, turns === this.turns);
  }

  private tellUndone({ before, after }: Changed<O>, stays: boolean): void {
    if (before.made === null || after.made === null) return;
    const what = whatChanged(this.kind, before.made, after.made, this.at);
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

  /** Nothing is on its way: where the page in sight is that of the work, it is right as it is. */
  private settle(): void {
    if (this.work !== null && !this.host.edits.busy(this.work.entry.id) && this.spots.shows(this.work.made)) this.spots.settle();
  }

  // --- the side bar ----------------------------------------------------------------------

  private place() {
    return this.work === null || this.chosen === null ? undefined : placesOn(this.kind, this.work.made, this.at).find(({ key }) => key === this.chosen!.key);
  }

  private render(): void {
    const { work, at, chosen, spots } = this;
    if (work === null || !this.open) return;
    const { made } = work;
    const focused = document.activeElement;
    // What stands above the photos comes and goes: the one just pressed must not move away under the hand.
    const held = focused !== null && this.photos.el.contains(focused) ? focused : null;
    const top = held?.getBoundingClientRect().top ?? 0;
    spots.mark(chosen?.key ?? null);
    const place = this.place();
    const field = place === undefined || this.texts.has(place.key) ? null : place;
    this.host.chosen(field?.name ?? null);
    this.texts.render(field !== null);
    this.tools.render(made, at, field !== null);
    if (field !== null && this.photos.isOpen) this.showPhotos(false);
    this.buttons.render({ made, at, field: field?.key ?? null, undo: this.canUndo(), photosOpen: this.photos.isOpen, spots });
    if (focused instanceof HTMLElement && this.host.el.contains(focused) && focused.closest("[hidden]") !== null) {
      const { undo } = this.buttons;
      (undo.hidden ? this.host.title : undo).focus({ preventScroll: true });
    }
    if (held?.isConnected && this.photos.isOpen) document.getElementById("sidebar")!.scrollTop += held.getBoundingClientRect().top - top;
  }
}
