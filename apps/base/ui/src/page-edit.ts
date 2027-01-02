/**
 * Changing the pages of a finished calendar or review: what is chosen on the page in
 * sight, and what the side bar offers for it. Nothing chosen: what goes for the whole
 * page. What the two differ in they hand in as `PageOwn`, as `calendar-edit.ts` does.
 * What becomes of a change is in `page-changes.ts`; the pages themselves are
 * `page-turner.ts`, the changes on their way `page-edits.ts`.
 */
import type { Crop } from "./api";
import { make } from "./gear-form";
import { currentLocale, t } from "./i18n";
import { leaveOnEscape } from "./message-preview";
import { oneForEach, PageButtons } from "./page-buttons";
import { PageChanges } from "./page-changes";
import { exchange, isThere, leaveOut, placesOn, speakWith, spotsOn, takeAlong, undoneText, whatChanged } from "./page-edit-logic";
import type { Changed, Opened } from "./page-edits";
import type { Paged, PageEditHost, PageOwn, PageTools, PageWork } from "./page-kind";
import { PagePhotos } from "./page-photos";
import { SpotButtons } from "./page-spots";
import { PageTexts } from "./page-texts";

speakWith(t, currentLocale);

/** A tick or a choice has nothing of its own to take back. */
const inText = (target: EventTarget | null): boolean =>
  target instanceof Element && target.closest("textarea, [contenteditable], input:not([type=checkbox], [type=radio])") !== null;

export class PageEditor<O extends Opened<M>, M extends Paged, E, K extends string> extends PageChanges<O, M, E, K> {
  readonly spots: SpotButtons;
  protected readonly texts: PageTexts<M, K>;
  private readonly photos: PagePhotos<M>;
  private readonly tools: PageTools<M>;
  private readonly buttons: PageButtons<M>;
  /** What came of the last change, near the buttons: below the photos nobody would see it. */
  private readonly said = make("p");
  /** The button beside the page that chose the photo, and gets the focus back. */
  private picker: HTMLElement | null = null;

  constructor(host: PageEditHost<O>, own: PageOwn<O, M, E, K>) {
    super(host, own, { isThere, takeAlong, undoneText, whatChanged });
    const { one, kind } = own;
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
      title: host.title,
      entered: (key) => {
        if (this.chosen?.key !== key) this.take(key);
      },
      left: () => {
        if (this.chosen !== null && this.texts.has(this.chosen.key)) this.take(null);
      },
    });
    this.tools = own.tools(this.texts.boxes, {
      change: (edit) => this.change(edit),
      write: (key, text) => {
        this.went();
        this.texts.put(key, text);
      },
      pick: () => this.pick(),
      goTo: (at) => host.goTo(at),
      tell: (text) => this.tell(text),
    });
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
    }, this.tools.beside);
    this.said.id = `${one}-said`;
    this.said.setAttribute("role", "status");
    const { el } = host;
    el.id = `${one}-edit`;
    el.setAttribute("role", "group");
    el.setAttribute("aria-label", t(kind.words.edit));
    el.append(...this.tools.parts, ...this.buttons.parts, this.said, this.photos.el);
    oneForEach(el);
    // Typing in any field here, also in the search for a photo.
    el.addEventListener("input", () => this.went());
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

  /** The picture of a page is in sight. */
  seen(work: PageWork<M>, at: number): void {
    this.seenAt = at;
    this.spots.put(spotsOn(this.kind, work, at));
    this.settle();
    this.render();
  }

  /** The pages go out of sight. */
  close(): void {
    this.commit();
    this.leave();
    this.open = false;
    this.went();
    this.photos.close();
  }

  /** Stores what was typed or moved before it may be too late: also a text that could not be stored the last time. */
  commit(): void {
    this.texts.commit(true);
    this.spots.tell();
  }

  /** Like `commit`, and waits for all changes of `id`: the text that is not stored then and its page, or `change` if anything else was not. */
  async unstored(id: string): Promise<{ at: number; key: K } | "change" | null> {
    this.commit();
    const made = await this.host.edits.settled(id);
    const text = this.work?.entry.id === id ? await this.texts.unstored() : null;
    return text ?? (made ? null : "change");
  }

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
    this.went();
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

  /** Chooses the only photo of the page, or the place for it, and shows what it can be exchanged for. */
  private pick(): void {
    if (this.work === null || !this.open) return;
    const only = placesOn(this.kind, this.work.made, this.at).find(({ key }) => !this.texts.has(key));
    if (only === undefined) return;
    const pressed = document.activeElement;
    // Not as a click on the page does it: its picture may still be on its way.
    this.take(only.key);
    this.picker = pressed instanceof HTMLElement ? pressed : null;
    this.togglePhotos();
    this.buttons.focusPhoto();
  }

  private take(key: string | null): void {
    if (this.work === null || !this.open) return;
    this.leave();
    this.chosen = key !== null && isThere(this.kind, this.work.made, this.at, key) ? { at: this.at, key } : null;
    this.render();
  }

  protected finish(): void {
    this.texts.commit();
    this.spots.tell();
    this.spots.stopMoving();
  }

  protected leave(other = false): void {
    // What is not stored of the other one now is lost.
    if (other) this.commit();
    this.finish();
    this.closePhotos();
    this.chosen = this.picker = null;
    if (other) this.spots.clear();
  }

  protected lose(): void {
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
    const { picker } = this;
    this.choose(null);
    if (picker !== null && picker.getClientRects().length > 0) picker.focus({ preventScroll: true });
    else if (key !== undefined) this.spots.focus(key);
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

  private crop(photo: string, crop: Crop | null): Promise<Changed<O> | null> {
    return this.send(this.chosen ?? { at: this.at, key: null }, () => this.kind.crop(photo, crop));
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

  private keys(e: KeyboardEvent): void {
    if (!this.open || e.defaultPrevented || e.key.toLowerCase() !== "z" || !(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey) return;
    if (inText(e.target) || document.querySelector("dialog[open], [role=dialog]:not([hidden]), [role=menu]") !== null) return;
    if (!this.canUndo()) return;
    e.preventDefault();
    if (!e.repeat) void this.undo();
  }

  /** Nothing is on its way: where the page in sight is that of the work, it is right as it is. */
  protected settle(): void {
    if (this.work !== null && !this.host.edits.busy(this.work.entry.id) && this.spots.shows(this.work.made)) this.spots.settle();
  }

  // --- the side bar ----------------------------------------------------------------------

  private place() {
    return this.work === null || this.chosen === null ? undefined : placesOn(this.kind, this.work.made, this.at).find(({ key }) => key === this.chosen!.key);
  }

  protected render(): void {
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
    this.tools.render(work, at, field !== null);
    if (field !== null && this.photos.isOpen) this.showPhotos(false);
    this.buttons.render({ made, at, field: field?.key ?? null, undo: this.canUndo(), photosOpen: this.photos.isOpen, spots });
    if (focused instanceof HTMLElement && this.host.el.contains(focused) && focused.closest("[hidden]") !== null) {
      const { undo } = this.buttons;
      (undo.hidden ? this.host.title : undo).focus({ preventScroll: true });
    }
    if (held?.isConnected && this.photos.isOpen) document.getElementById("sidebar")!.scrollTop += held.getBoundingClientRect().top - top;
  }
}
