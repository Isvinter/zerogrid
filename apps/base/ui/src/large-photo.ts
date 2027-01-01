/**
 * A photo in large, over what it was opened from: when it was taken, its picture,
 * and the arrows, as buttons and as keys. Escape leads back. What else there is to
 * tell of it says who extends this.
 */
import { libraryUrl, type LibraryHit } from "./api";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import { PHOTO_ICONS, PHOTO_MISSING } from "./icons";
import { LargePicture } from "./large-picture";
import { leaveOnEscape } from "./message-preview";
import { typing } from "./photos";

export abstract class LargePhoto<H extends LibraryHit> {
  protected readonly el = make("div", "library-photo");
  protected readonly date = make("strong");
  protected readonly stage = make("div", "library-photo-stage");
  protected readonly frame = make("div", "library-photo-picture");
  protected readonly picture: LargePicture<HTMLImageElement>;
  protected hit: H | null = null;
  /** Counts the photos: what comes late for another one is dropped. */
  protected turn = 0;
  private readonly before: HTMLButtonElement;
  private readonly after: HTMLButtonElement;

  /** `name` begins the ids. `below`: what the view covers, out of reach while it is open. */
  protected constructor(
    name: string,
    private readonly below: readonly HTMLElement[],
  ) {
    this.picture = new LargePicture({
      make: () => {
        const made = make("img");
        made.alt = this.nameOf(this.hit!);
        return made;
      },
      put: (picture, full) => this.put(picture, full),
      smallFailed: () => (this.frame.innerHTML = PHOTO_MISSING),
      told: () => this.pictureTold(),
    });
    const { el } = this;
    el.hidden = true;
    el.tabIndex = -1;
    el.setAttribute("role", "dialog");
    el.setAttribute("aria-label", t("library.large"));
    const icon = (what: "close" | "prev" | "next", run: () => void) => {
      const made = button(`${name}-photo-${what}`, "");
      made.className = "icon";
      made.innerHTML = PHOTO_ICONS[what];
      made.title = t(`photos.${what}`);
      made.setAttribute("aria-label", t(`photos.${what}`));
      made.addEventListener("click", run);
      return made;
    };
    this.before = icon("prev", () => this.step(-1));
    this.after = icon("next", () => this.step(1));
    const head = make("header");
    // Said with each photo, also while leafing.
    head.setAttribute("aria-live", "polite");
    head.append(this.date, icon("close", () => this.close(true)));
    this.stage.append(this.before, this.frame, this.after);
    el.append(head, this.stage);
    leaveOnEscape(() => this.hit !== null, () => this.close(true));
    document.addEventListener("keydown", (e) => this.key(e));
  }

  /** The photo before or after this one; `null`: there is none. */
  protected abstract neighbour(hit: H, by: 1 | -1): H | null;
  /** What the photo is called. */
  protected abstract nameOf(hit: H): string;
  /** This photo is in sight now. */
  protected abstract turned(hit: H): void;
  /** What became of the full picture, see `LargePicture`. */
  protected abstract pictureTold(): void;
  /** The view closes, and everything is there still. */
  protected leaves(): void {}
  /** No photo is in sight any more. */
  protected cleared(): void {}
  /** The view closed with `hit` in it; `focus`: it had the focus, which is to go back to where it was opened. */
  protected abstract closed(hit: H, focus: boolean): void;

  get isOpen(): boolean {
    return this.hit !== null;
  }

  open(hit: H): void {
    this.hit = hit;
    this.el.hidden = false;
    for (const el of this.below) el.inert = true;
    this.turnTo(hit);
    this.el.focus({ preventScroll: true });
  }

  /** `focus`: if it is in the view, it goes back to where the view was opened. */
  close(focus: boolean): void {
    if (this.hit === null) return;
    this.leaves();
    const { hit } = this;
    // Nobody has the focus after a click on something that takes none.
    const inside = document.activeElement === document.body || this.el.contains(document.activeElement);
    this.hit = null;
    this.turn++;
    this.picture.drop();
    this.cleared();
    this.frame.replaceChildren();
    this.el.hidden = true;
    for (const el of this.below) el.inert = false;
    this.closed(hit, focus && inside);
  }

  protected put(picture: HTMLImageElement, _full: boolean): void {
    this.frame.replaceChildren(picture);
  }

  /** Other photos may stand beside it now. */
  protected drawArrows(hit: H): void {
    const focused = document.activeElement;
    this.before.disabled = this.neighbour(hit, -1) === null;
    this.after.disabled = this.neighbour(hit, 1) === null;
    // A button that cannot be used loses the focus, and the keys with it.
    if ((focused === this.before && this.before.disabled) || (focused === this.after && this.after.disabled)) {
      this.el.focus({ preventScroll: true });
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
    const next = this.hit && this.neighbour(this.hit, by);
    if (next) this.turnTo(next);
  }

  private turnTo(hit: H): void {
    this.hit = hit;
    this.turn++;
    this.picture.show({ small: libraryUrl(hit, true), full: libraryUrl(hit) });
    this.turned(hit);
    this.drawArrows(hit);
  }
}

/** Sets a text only if it is another one; without any the line goes. */
export function say(el: HTMLElement, text: string): void {
  if (el.textContent !== text) el.textContent = text;
  el.hidden = text === "";
}
