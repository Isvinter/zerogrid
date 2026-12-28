/**
 * A photo of the area "Fotos" in large, over the grid: when it was taken, what
 * it shows, and its tour or its file. The arrows leaf through what was found.
 */
import { isCommandError, library, libraryUrl, type LibraryHit, type LibraryPhotoInfo } from "./api";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import { PHOTO_ICONS, PHOTO_MISSING } from "./icons";
import { dateLine, keyOf } from "./library-logic";
import { leaveOnEscape } from "./message-preview";
import { ShownLabel } from "./photo-search-logic";
import { typing } from "./photos";

/** So long a photo stays before it is loaded in full: not while leafing past it. */
const FULL_MS = 150;

export interface LibraryPhotoHost {
  neighbour(hit: LibraryHit, by: 1 | -1): LibraryHit | null;
  /** This photo is in sight now. */
  shown(hit: LibraryHit): void;
  /** The view closed with the focus in it. */
  closed(): void;
  /** The photo is not known any more, or cannot be asked about. */
  gone(): void;
  openTour(tour: string, photo: string): void;
  tourName(tour: string): string | null;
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
  private readonly asked: ShownLabel<LibraryPhotoInfo>;
  private hit: LibraryHit | null = null;
  private info: LibraryPhotoInfo | null = null;
  /** The picture in full: on its way, there, or not to be had. */
  private full: "asked" | "there" | "failed" = "asked";
  /** What is loading in full, or waits for it. */
  private loading: HTMLImageElement | null = null;
  private wait: ReturnType<typeof setTimeout> | undefined;
  /** Counts the photos: what comes late for another one is dropped. */
  private turn = 0;

  /** `below`: what the view covers, out of reach while it is open. */
  constructor(
    pane: HTMLElement,
    private readonly below: HTMLElement,
    private readonly host: LibraryPhotoHost,
  ) {
    this.asked = new ShownLabel<LibraryPhotoInfo>({
      ask: () => this.ask(this.hit!),
      wait: () => this.clearText(),
      show: (info) => this.show(info),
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
    this.stage.append(this.before, this.picture, this.after);
    const text = make("div", "library-photo-text");
    text.setAttribute("aria-live", "polite");
    text.append(this.note, this.sentence, this.words);
    const foot = make("footer");
    foot.append(this.where, this.toTour, this.showFile);
    el.append(head, this.stage, text, foot);
    pane.append(el);
    this.toTour.addEventListener("click", () => {
      if (this.info?.tour && this.hit) host.openTour(this.info.tour[0], this.hit.id);
    });
    this.showFile.addEventListener("click", () => void this.reveal());
    leaveOnEscape(() => this.hit !== null, () => this.close(true));
    document.addEventListener("keydown", (e) => this.key(e));
  }

  open(hit: LibraryHit): void {
    this.hit = hit;
    this.el.hidden = false;
    this.below.inert = true;
    this.turnTo(hit);
    this.el.focus({ preventScroll: true });
  }

  /** `focus`: if it is in the view, it goes back to the photo in the grid. */
  close(focus: boolean): void {
    if (this.hit === null) return;
    const inside = this.el.contains(document.activeElement);
    this.hit = null;
    this.turn++;
    this.stopLoading();
    this.asked.of(null);
    this.clearText();
    this.picture.replaceChildren();
    this.el.hidden = true;
    this.below.inert = false;
    if (focus && inside) this.host.closed();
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

  /** Only a photo that is not known any more has nothing to say; after another fault what is there stays. */
  private async ask(hit: LibraryHit): Promise<LibraryPhotoInfo | null> {
    const { turn } = this;
    try {
      return await library.photo(hit);
    } catch (e) {
      return turn === this.turn && !(isCommandError(e) && e.code === "not_found") ? this.info : null;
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
    small.alt = "";
    small.addEventListener("error", () => {
      if (turn === this.turn && small.isConnected) this.picture.innerHTML = PHOTO_MISSING;
    });
    small.src = libraryUrl(hit, true);
    this.picture.replaceChildren(small);
    this.stopLoading();
    this.full = "asked";
    this.wait = setTimeout(() => this.loadFull(hit), FULL_MS);
  }

  private stopLoading(): void {
    clearTimeout(this.wait);
    this.loading?.removeAttribute("src");
    this.loading = null;
  }

  private loadFull(hit: LibraryHit): void {
    const { turn } = this;
    this.full = "asked";
    const full = make("img");
    this.loading = full;
    full.alt = "";
    const done = (state: "there" | "failed") => {
      if (turn !== this.turn) return;
      this.loading = null;
      this.full = state;
      if (state === "there") this.picture.replaceChildren(full);
      this.drawNote();
    };
    full.addEventListener("load", () => done("there"));
    full.addEventListener("error", () => done("failed"));
    full.src = libraryUrl(hit);
  }

  private show(info: LibraryPhotoInfo | null): void {
    if (this.hit === null) return;
    // Its folder may be connected again.
    if (info?.here && this.info?.here === false && this.full === "failed") this.loadFull(this.hit);
    this.info = info;
    if (info === null) {
      this.clearText();
      say(this.note, t("labels.gone.photo"));
      this.host.gone();
      return;
    }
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
    const { info } = this;
    if (info === null) return;
    if (info.here) say(this.note, this.full === "failed" ? t("library.large.failed") : "");
    else say(this.note, t(info.tour ? "photos.file.missing" : "library.large.away"));
    this.note.dataset.state = info.here ? "error" : "partial";
  }

  /** Nothing of the photo before stays. */
  private clearText(): void {
    this.info = null;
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
