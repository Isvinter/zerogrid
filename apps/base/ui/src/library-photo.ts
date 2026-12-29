/**
 * A photo of the area "Fotos" in large, over the grid: when it was taken, what
 * it shows, and its tour or its file. The arrows leaf through what was found.
 */
import { isCommandError, library, libraryUrl, type FacesState, type LibraryHit, type LibraryPhotoInfo } from "./api";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import { PHOTO_ICONS, PHOTO_MISSING } from "./icons";
import { dateLine, keyOf, Latest, noteOf, type FullPicture } from "./library-logic";
import { leaveOnEscape } from "./message-preview";
import { PhotoPeople } from "./photo-people";
import { ShownLabel } from "./photo-search-logic";
import { typing } from "./photos";

/** So long a photo stays before it is loaded in full: not while leafing past it. */
const FULL_MS = 150;

export interface LibraryPhotoHost {
  neighbour(hit: LibraryHit, by: 1 | -1): LibraryHit | null;
  /** This photo is in sight now. */
  shown(hit: LibraryHit): void;
  /** A picture of it is there, small or full: the user can see it. */
  pictured(): void;
  /** The view closed; `focus`: it had the focus, which is to go back to where it was opened. */
  closed(focus: boolean): void;
  /** The photo is not known any more, or cannot be asked about. */
  gone(): void;
  openTour(tour: string, photo: string): void;
  tourName(tour: string): string | null;
  /** What a photo is called in the grid. */
  nameOf(hit: LibraryHit): string;
  /** Stores what the user said of a face. */
  store(face: string, run: () => Promise<void>): Promise<void>;
  clearMessage(): void;
  showError(e: unknown): void;
}

export class LibraryPhoto {
  private readonly el = make("div", "library-photo");
  private readonly date = make("strong");
  private readonly stage = make("div", "library-photo-stage");
  private readonly picture = make("div", "library-photo-picture");
  private readonly note = make("p", "zg-status");
  private readonly sentence = make("p");
  private readonly words = make("p", "library-photo-words");
  private readonly where = make("span");
  private readonly toTour = button("library-to-tour", t("library.to_tour"));
  private readonly showFile = button("library-show-file", t("library.show_file"));
  private readonly before: HTMLButtonElement;
  private readonly after: HTMLButtonElement;
  private readonly asked: ShownLabel<LibraryPhotoInfo | "unknown">;
  private readonly people: PhotoPeople;
  private hit: LibraryHit | null = null;
  private info: LibraryPhotoInfo | null = null;
  /** The last answer as `noteOf` takes it; `undefined`: there is none yet. */
  private told: LibraryPhotoInfo | "unknown" | null | undefined;
  private full: FullPicture = "asked";
  /** Base goes on making a picture nobody waits for any more, so the next one waits for its end. */
  private readonly loading = new Latest();
  private wait: ReturnType<typeof setTimeout> | undefined;
  /** Counts the photos: what comes late for another one is dropped. */
  private turn = 0;

  /** `below`: what the view covers, out of reach while it is open. */
  constructor(
    pane: HTMLElement,
    private readonly below: readonly HTMLElement[],
    private readonly host: LibraryPhotoHost,
  ) {
    this.asked = new ShownLabel<LibraryPhotoInfo | "unknown">({
      ask: () => this.ask(this.hit!),
      wait: () => this.clearText(),
      show: (told) => this.show(told),
    });
    this.people = new PhotoPeople("library", {
      store: (face, run) => host.store(face, run),
      focusLost: () => this.el.focus({ preventScroll: true }),
      showError: (e) => host.showError(e),
    });
    const { el } = this;
    el.hidden = true;
    el.tabIndex = -1;
    el.setAttribute("role", "dialog");
    el.setAttribute("aria-label", t("library.large"));
    const icon = (id: string, name: "close" | "prev" | "next", run: () => void) => {
      const made = button(id, "");
      made.className = "icon";
      made.innerHTML = PHOTO_ICONS[name];
      made.title = t(`photos.${name}`);
      made.setAttribute("aria-label", t(`photos.${name}`));
      made.addEventListener("click", run);
      return made;
    };
    this.before = icon("library-photo-prev", "prev", () => this.step(-1));
    this.after = icon("library-photo-next", "next", () => this.step(1));
    const head = make("header");
    // Said with each photo, also while leafing.
    head.setAttribute("aria-live", "polite");
    head.append(this.date, icon("library-photo-close", "close", () => this.close(true)));
    this.stage.append(this.before, this.picture, this.people.layer, this.after);
    const text = make("div", "library-photo-text");
    text.setAttribute("aria-live", "polite");
    text.append(this.note, this.sentence, this.words);
    const foot = make("footer");
    foot.append(this.where, this.toTour, this.showFile);
    el.append(head, this.stage, text, this.people.el, foot);
    pane.append(el);
    this.toTour.addEventListener("click", () => {
      if (this.info?.tour && this.hit) host.openTour(this.info.tour[0], this.hit.id);
    });
    this.showFile.addEventListener("click", () => void this.reveal());
    leaveOnEscape(() => this.hit !== null, () => this.close(true));
    document.addEventListener("keydown", (e) => this.key(e));
  }

  get isOpen(): boolean {
    return this.hit !== null;
  }

  open(hit: LibraryHit): void {
    this.hit = hit;
    this.el.hidden = false;
    for (const el of this.below) el.inert = true;
    this.turnTo(hit);
    this.el.focus({ preventScroll: true });
  }

  /** `focus`: if it is in the view, it goes back to the photo in the grid. */
  close(focus: boolean): void {
    if (this.hit === null) return;
    // With the focus in its field that goes back to the face first.
    this.people.leave();
    // Nobody has the focus after a click on something that takes none.
    const inside = document.activeElement === document.body || this.el.contains(document.activeElement);
    this.hit = null;
    this.turn++;
    this.stopLoading();
    this.asked.of(null);
    this.people.of(null);
    this.clearText();
    this.picture.replaceChildren();
    this.el.hidden = true;
    for (const el of this.below) el.inert = false;
    this.host.closed(focus && inside);
  }

  /** Another account is open, or nobody is known any more. */
  reset(): void {
    this.close(true);
    this.people.reset();
  }

  /** There is another answer: the view closes if something else is looked for now, or if its photo is gone. */
  follow(fresh: boolean, has: (hit: LibraryHit) => boolean): void {
    if (this.hit === null) return;
    if (fresh || !has(this.hit)) {
      this.close(true);
      return;
    }
    this.drawArrows(this.hit);
    this.again();
  }

  /** It may have a label by now, or its folder is connected again. */
  again(): void {
    this.asked.again();
  }

  /** `faces:run`. */
  facesTold(state: FacesState): void {
    this.people.facesTold(state);
  }

  /** `null`: the photo is not known any more. After another fault what is there stays. */
  private async ask(hit: LibraryHit): Promise<LibraryPhotoInfo | "unknown" | null> {
    const { turn } = this;
    try {
      return await library.photo(hit);
    } catch (e) {
      return turn === this.turn && !(isCommandError(e) && e.code === "not_found") ? (this.info ?? "unknown") : null;
    }
  }

  private key(e: KeyboardEvent): void {
    const by = e.key === "ArrowLeft" ? -1 : e.key === "ArrowRight" ? 1 : null;
    if (by === null || this.hit === null || e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    if (typing(e.target) || document.querySelector("dialog[open]")) return;
    e.preventDefault();
    this.step(by);
  }

  private step(by: 1 | -1): void {
    const next = this.hit && this.host.neighbour(this.hit, by);
    if (next) this.turnTo(next);
  }

  private turnTo(hit: LibraryHit): void {
    this.hit = hit;
    this.turn++;
    this.drawPicture(hit);
    this.asked.of(keyOf(hit));
    this.people.of(hit);
    this.host.shown(hit);
    this.drawArrows(hit);
  }

  private drawArrows(hit: LibraryHit): void {
    const focused = document.activeElement;
    this.before.disabled = this.host.neighbour(hit, -1) === null;
    this.after.disabled = this.host.neighbour(hit, 1) === null;
    // A button that cannot be used loses the focus, and the keys with it.
    if ((focused === this.before && this.before.disabled) || (focused === this.after && this.after.disabled)) {
      this.el.focus({ preventScroll: true });
    }
  }

  /** The small picture at once, and the full one in its place as soon as it is there. */
  private drawPicture(hit: LibraryHit): void {
    const { turn } = this;
    const small = make("img");
    small.alt = this.host.nameOf(hit);
    small.addEventListener("load", () => {
      if (turn === this.turn) this.host.pictured();
    });
    small.addEventListener("error", () => {
      if (turn === this.turn && small.isConnected) this.picture.innerHTML = PHOTO_MISSING;
    });
    small.src = libraryUrl(hit, true);
    this.picture.replaceChildren(small);
    this.people.picture(small);
    this.stopLoading();
    this.full = "asked";
    this.wait = setTimeout(() => this.loading.want(() => this.loadFull(hit)), FULL_MS);
  }

  private stopLoading(): void {
    clearTimeout(this.wait);
    this.loading.drop();
  }

  private async loadFull(hit: LibraryHit): Promise<void> {
    const { turn } = this;
    this.full = "asked";
    const full = make("img");
    full.alt = this.host.nameOf(hit);
    const state = await new Promise<FullPicture>((resolve) => {
      full.addEventListener("load", () => resolve("there"));
      full.addEventListener("error", () => resolve("failed"));
      full.src = libraryUrl(hit);
    });
    if (turn !== this.turn) return;
    this.full = state;
    if (state === "there") {
      this.picture.replaceChildren(full);
      this.people.picture(full);
      this.host.pictured();
    }
    this.drawNote();
  }

  private show(told: LibraryPhotoInfo | "unknown" | null): void {
    const { hit } = this;
    if (hit === null) return;
    if (told === null || told === "unknown") {
      this.clearText();
      this.told = told;
      this.drawNote();
      if (told === null) this.host.gone();
      return;
    }
    const info = told;
    // Its folder may be connected again.
    if (info.here && this.info?.here === false && this.full === "failed") this.loading.want(() => this.loadFull(hit));
    this.info = this.told = info;
    say(this.date, dateLine(info));
    say(this.sentence, info.label?.sentence ?? "");
    say(this.words, info.label?.words.join(" · ") ?? "");
    say(this.where, info.tour ? (info.tour[1] ?? this.host.tourName(info.tour[0]) ?? "") : (info.path ?? ""));
    this.toTour.hidden = info.tour === null;
    this.showFile.hidden = info.path === null || !info.here;
    this.drawNote();
    this.keepFocus();
  }

  private drawNote(): void {
    if (this.told === undefined) return;
    const note = noteOf(this.told, this.full);
    if (note !== null) this.note.dataset.state = note.state;
    say(this.note, note === null ? "" : t(note.key));
  }

  /** Nothing of the photo before stays. */
  private clearText(): void {
    this.info = null;
    this.told = undefined;
    for (const el of [this.date, this.note, this.sentence, this.words, this.where]) say(el, "");
    this.toTour.hidden = this.showFile.hidden = true;
    this.keepFocus();
  }

  /** The button with the focus went. */
  private keepFocus(): void {
    const focused = document.activeElement;
    if ((focused === this.toTour || focused === this.showFile) && (focused as HTMLElement).hidden) this.el.focus({ preventScroll: true });
  }

  private async reveal(): Promise<void> {
    const { hit, turn } = this;
    if (hit === null) return;
    // What went wrong the last time.
    this.host.clearMessage();
    try {
      await library.showFile(hit.id);
    } catch (e) {
      if (turn !== this.turn) return;
      this.host.showError(e);
      this.again();
    }
  }
}

/** Sets a text only if it is another one; without any the line goes. */
function say(el: HTMLElement, text: string): void {
  if (el.textContent !== text) el.textContent = text;
  el.hidden = text === "";
}
