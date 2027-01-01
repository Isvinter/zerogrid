/**
 * A photo of the area "Fotos" in large, over the grid: when it was taken, what
 * it shows, and its tour or its file. The arrows leaf through what was found.
 */
import { isCommandError, library, type FacesState, type LibraryHit, type LibraryPhotoInfo } from "./api";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import { LargePhoto, say } from "./large-photo";
import { dateLine, keyOf, noteOf } from "./library-logic";
import { PhotoPeople } from "./photo-people";
import { ShownLabel } from "./photo-search-logic";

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

export class LibraryPhoto extends LargePhoto<LibraryHit> {
  private readonly note = make("p", "zg-status");
  private readonly sentence = make("p");
  private readonly words = make("p", "library-photo-words");
  private readonly where = make("span");
  private readonly toTour = button("library-to-tour", t("library.to_tour"));
  private readonly showFile = button("library-show-file", t("library.show_file"));
  private readonly asked: ShownLabel<LibraryPhotoInfo | "unknown">;
  private readonly people: PhotoPeople;
  private info: LibraryPhotoInfo | null = null;
  /** The last answer as `noteOf` takes it; `undefined`: there is none yet. */
  private told: LibraryPhotoInfo | "unknown" | null | undefined;

  /** `below`: what the view covers, out of reach while it is open. */
  constructor(
    pane: HTMLElement,
    below: readonly HTMLElement[],
    private readonly host: LibraryPhotoHost,
  ) {
    super("library", below);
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
    this.frame.after(this.people.layer);
    const text = make("div", "library-photo-text");
    text.setAttribute("aria-live", "polite");
    text.append(this.note, this.sentence, this.words);
    const foot = make("footer");
    foot.append(this.where, this.toTour, this.showFile);
    this.el.append(text, this.people.el, foot);
    pane.append(this.el);
    this.toTour.addEventListener("click", () => {
      if (this.info?.tour && this.hit) host.openTour(this.info.tour[0], this.hit.id);
    });
    this.showFile.addEventListener("click", () => void this.reveal());
  }

  protected override leaves(): void {
    // With the focus in its field that goes back to the face first.
    this.people.leave();
  }

  protected override cleared(): void {
    this.asked.of(null);
    this.people.of(null);
    this.clearText();
  }

  protected closed(_hit: LibraryHit, focus: boolean): void {
    this.host.closed(focus);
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

  protected neighbour(hit: LibraryHit, by: 1 | -1): LibraryHit | null {
    return this.host.neighbour(hit, by);
  }

  protected nameOf(hit: LibraryHit): string {
    return this.host.nameOf(hit);
  }

  protected turned(hit: LibraryHit): void {
    this.asked.of(keyOf(hit));
    this.people.of(hit);
    this.host.shown(hit);
  }

  protected pictureTold(): void {
    this.drawNote();
  }

  protected override put(picture: HTMLImageElement, full: boolean): void {
    super.put(picture, full);
    this.people.picture(picture);
    if (full) this.host.pictured();
    else picture.addEventListener("load", () => picture.isConnected && this.host.pictured());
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
    if (info.here && this.info?.here === false) this.picture.again();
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
    const note = noteOf(this.told, this.picture.state);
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
