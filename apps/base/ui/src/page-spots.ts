/**
 * The places of a page of a book, a calendar or a review that can be chosen, as
 * buttons over its picture, and the moving of a photo within its place: with the
 * mouse or the arrow keys, seen at once and told only at the release. Which places a
 * page has tell `book-spots.ts` and `page-edit-logic.ts`.
 */
import type { Crop } from "./api";
import { canMove, cropPosition, cropToStart, cropWaits, isSamePhoto, moveCrop, type PlacedPhoto, type Size } from "./book-edit-logic";
import { make } from "./gear-form";

export interface PageSpot {
  /** Names it as long as the book or calendar is open. */
  key: string;
  /** To be read out. */
  label: string;
  /** In the unit of the page. */
  x: number;
  y: number;
  w: number;
  h: number;
  /** The photo in it, if it is a place for one. */
  photo: string | null;
  /** What stands in it, where the picture has nothing. */
  text?: string;
}

export interface PageSpots {
  /** The book or calendar as it is now, to tell it from what it was before. */
  of: object;
  id: string;
  page: Size;
  /** In the order they are read. */
  spots: PageSpot[];
  /** Sizes in pixels. */
  photos: Readonly<Record<string, Size & { crop: Crop; crop_edited: boolean }>>;
}

export interface SpotsHost {
  /** The ids of what has the focus when nothing else is to have it: below the page, and in the side bar. */
  rest: { stage: string; title: string };
  /** `byKey`: with the keyboard. */
  choose(key: string, byKey: boolean): void;
  /** The photo was moved and let go; `null`: it is where Base had put it. */
  crop(photo: string, crop: Crop | null): void;
  /** The photo is moving under the hand. */
  moved?(): void;
  photoUrl(id: string, photo: string, small: boolean): string;
}

/** How far an arrow key moves a photo, in millimetres. */
const KEY_STEP = 3;
const ARROWS: Record<string, [number, number]> = {
  ArrowLeft: [-KEY_STEP, 0],
  ArrowRight: [KEY_STEP, 0],
  ArrowUp: [0, -KEY_STEP],
  ArrowDown: [0, KEY_STEP],
};

/** A photo that can be moved, or was: then it stays until the page shows it so. */
interface Moving extends PlacedPhoto {
  on: boolean;
  button: HTMLButtonElement;
  image: HTMLImageElement;
  size: Size;
  place: Size;
  crop: Crop;
  /** The crop told last, and whether it is one of the user. */
  told: Crop;
  edited: boolean;
  /** Both as they were when the moving began. */
  began: { crop: Crop; edited: boolean };
}

const isSame = (a: Crop, b: Crop) => Math.abs(a.x - b.x) < 1e-3 && Math.abs(a.y - b.y) < 1e-3;

export class SpotButtons {
  readonly el = make("div", "book-spots");
  private readonly buttons = new Map<string, HTMLButtonElement>();
  private readonly spots = new Map<string, PageSpot>();
  private view: PageSpots | null = null;
  private chosen: string | null = null;
  private moving: Moving | null = null;
  /** The photo whose crop goes back to the suggested one. */
  private undone: string | null = null;
  /** The place whose photo is to be moved as soon as that is there, and what had the focus when that was asked for. */
  private wanted: { key: string; from: Element | null } | null = null;
  /** Where the mouse was last while it holds the photo. */
  private held: { x: number; y: number } | null = null;
  private released = false;
  /** The last press on a place was one of the keyboard. */
  private keyed = false;

  constructor(private readonly host: SpotsHost) {}

  /** The picture of this page is in sight. */
  put(view: PageSpots): void {
    if (this.view?.id !== view.id) [this.undone, this.wanted] = [null, null];
    this.view = view;
    const { page, spots } = view;
    const focused = [...this.buttons].find(([, button]) => button === document.activeElement)?.[0];
    this.spots.clear();
    for (const spot of spots) this.spots.set(spot.key, spot);
    for (const key of this.buttons.keys()) if (!this.spots.has(key)) this.buttons.delete(key);
    const buttons = spots.map(({ key, label, x, y, w, h, text }) => {
      const button = this.buttons.get(key) ?? this.button(key);
      button.style.left = `${(x / page.width) * 100}%`;
      button.style.top = `${(y / page.height) * 100}%`;
      button.style.width = `${(w / page.width) * 100}%`;
      button.style.height = `${(h / page.height) * 100}%`;
      button.setAttribute("aria-label", label);
      if (text !== undefined && button.textContent !== text) button.replaceChildren(make("span", "book-spot-text", text));
      return button;
    });
    if (buttons.length !== this.el.children.length || buttons.some((button, i) => button !== this.el.children[i])) {
      this.el.replaceChildren(...buttons);
      // Else the next Tab would begin at the top of the window.
      if (focused !== undefined) (this.buttons.get(focused) ?? document.getElementById(this.host.rest.stage))?.focus({ preventScroll: true });
    }
    this.mark(this.chosen);
    this.followPage();
    if (this.undone !== null && !cropWaits(view, this.undone, this.undone)) this.endUndo();
    this.keepFocus();
  }

  /** Nothing of what was in sight stays. */
  clear(): void {
    this.drop();
    this.view = this.undone = this.wanted = this.chosen = null;
    this.spots.clear();
    this.buttons.clear();
    this.el.replaceChildren();
  }

  /** Outlines the chosen place. */
  mark(key: string | null): void {
    this.chosen = key;
    for (const [name, button] of this.buttons) button.setAttribute("aria-pressed", String(name === key));
  }

  focus(key: string): void {
    this.buttons.get(key)?.focus({ preventScroll: true });
  }

  /** The page in sight is that of the book or calendar as it is there. */
  shows(of: object): boolean {
    return this.view?.of === of;
  }

  /** Whether the photo at a place is cut off there, so that it can be moved. */
  canMove(key: string): boolean {
    const found = this.photoAt(key);
    return found !== null && canMove(found.size, found.place);
  }

  /** The chosen photo is being moved with the mouse or the keys. */
  isMoving(): boolean {
    return this.moving?.on === true;
  }

  /** The mouse let the photo go just now: the click that follows means nothing else. */
  letGo(): boolean {
    return this.released;
  }

  /** `focus`: the photo gets the focus, for the arrow keys. */
  startMoving(key: string, focus = true): void {
    const placed = this.photoAt(key);
    if (this.view !== null && placed !== null && cropWaits(this.view, placed.photo, this.undone)) {
      this.wanted = { key, from: document.activeElement };
      return;
    }
    const last = this.moving;
    this.drop();
    const found = this.photoAt(key);
    const button = this.buttons.get(key);
    if (found === null || button === undefined || this.view === null) return;
    const { photo, size, place } = found;
    const { id } = this.view;
    const now = { book: id, key, photo };
    const crop = cropToStart(last, now, found.crop);
    const edited = last !== null && isSamePhoto(last, now) ? last.edited : found.edited;
    const image = make("img");
    image.alt = "";
    image.draggable = false;
    image.src = this.host.photoUrl(id, photo, true);
    this.moving = { ...now, on: true, button, image, size, place, crop, told: crop, edited, began: { crop, edited } };
    this.paint();
    button.replaceChildren(image);
    button.classList.add("moving");
    if (focus) button.focus({ preventScroll: true });
    // The small one is there at once, the sharp one takes its place.
    const sharp = new Image();
    sharp.src = this.host.photoUrl(id, photo, false);
    sharp.decode().then(
      () => (image.src = sharp.src),
      () => undefined,
    );
  }

  /** Ends the moving; `back`: what was not let go yet does not count. */
  stopMoving(back = false): void {
    this.wanted = null;
    const { moving } = this;
    if (moving === null || !moving.on) return;
    if (back) {
      moving.crop = moving.told;
      this.paint();
    }
    this.release();
    this.tell();
    moving.on = false;
    moving.button.classList.remove("moving");
    this.followPage();
  }

  /** The photo that moves is not where it was when that began; `edited`: there the user had put it. `null`: it is. */
  moved(): { edited: boolean } | null {
    const { moving } = this;
    return moving !== null && moving.on && !isSame(moving.crop, moving.began.crop) ? { edited: moving.began.edited } : null;
  }

  /** Ends the moving with the photo where it was when that began. */
  putBack(): void {
    const { moving } = this;
    if (moving === null || this.moved() === null) return;
    const { crop, edited } = moving.began;
    const isTold = !isSame(moving.told, crop);
    this.release();
    this.wanted = null;
    Object.assign(moving, { on: false, crop, told: crop, edited });
    moving.button.classList.remove("moving");
    this.paint();
    // The page may still show where it was meanwhile, so it stays until the picture is there.
    if (isTold) this.host.crop(moving.photo, edited ? crop : null);
    else this.followPage();
  }

  /** The page in sight is right as it is: what was moved need not stay for it. */
  settle(): void {
    if (!this.isMoving()) this.drop();
    // The suggested crop may never come: it was taken back before its picture was there.
    if (this.undone !== null) this.endUndo();
  }

  /**
   * The page shows the photo as it is in the book, until the suggested crop is
   * there. Moving it waits for that, else it would begin from the old one.
   */
  async undoCrop(photo: string, stored: Promise<boolean>): Promise<void> {
    this.stopMoving();
    this.drop();
    this.undone = photo;
    if (!(await stored) && this.undone === photo) this.endUndo();
  }

  private endUndo(): void {
    const { wanted } = this;
    this.undone = null;
    this.wanted = null;
    if (wanted === null || wanted.key !== this.chosen) return;
    // Meanwhile the user may have gone on to something else.
    this.startMoving(wanted.key, this.isFree() || document.activeElement === wanted.from);
  }

  /** Nothing the user went to has the focus: the stage and the title of the side bar get it when something goes. */
  private isFree(): boolean {
    const now = document.activeElement;
    const { stage, title } = this.host.rest;
    return now === null || now === document.body || now.id === stage || now.id === title;
  }

  /** The arrow keys go to the photo that moves, unless something else got the focus. */
  private keepFocus(): void {
    if (this.isFree() && this.isMoving()) this.moving?.button.focus({ preventScroll: true });
  }

  /** The page itself shows the photo again. */
  drop(): void {
    const { moving } = this;
    if (moving === null) return;
    this.release();
    this.moving = null;
    moving.button.classList.remove("moving");
    moving.button.replaceChildren();
  }

  /** Tells where the photo is, if it was moved since the last time. */
  tell(): void {
    const { moving } = this;
    if (moving === null || isSame(moving.crop, moving.told)) return;
    moving.told = moving.crop;
    moving.edited = true;
    this.host.crop(moving.photo, moving.crop);
  }

  private photoAt(key: string): { photo: string; size: Size; place: Size; crop: Crop; edited: boolean } | null {
    const spot = this.spots.get(key);
    if (spot === undefined || spot.photo === null) return null;
    const photo = this.view?.photos[spot.photo];
    const place = { width: spot.w, height: spot.h };
    return photo ? { photo: spot.photo, size: photo, place, crop: photo.crop, edited: photo.crop_edited } : null;
  }

  /** What moves goes with its place, and at the end as soon as the page shows the same. */
  private followPage(): void {
    const { moving } = this;
    if (moving === null) return;
    const now = this.buttons.get(moving.key) === moving.button ? this.photoAt(moving.key) : null;
    const same = now !== null && this.view !== null && isSamePhoto(moving, { book: this.view.id, key: moving.key, photo: now.photo });
    if (!same || (!moving.on && isSame(now.crop, moving.crop))) {
      this.drop();
      return;
    }
    moving.place = now.place;
    this.paint();
  }

  private paint(): void {
    if (this.moving === null) return;
    const { image, crop, size, place } = this.moving;
    const { x, y } = cropPosition(crop, size, place);
    image.style.objectPosition = `${x}% ${y}%`;
  }

  private button(key: string): HTMLButtonElement {
    const button = make("button", "book-spot");
    button.type = "button";
    button.dataset.place = key;
    button.addEventListener("mousedown", (e) => {
      this.keyed = false;
      this.grab(e, button);
    });
    button.addEventListener("keydown", (e) => {
      if (e.key === "Enter" || e.key === " ") this.keyed = true;
      const step = ARROWS[e.key];
      if (step === undefined || !this.moves(button) || e.ctrlKey || e.altKey || e.metaKey) return;
      e.preventDefault();
      this.move(...step);
    });
    button.addEventListener("keyup", (e) => {
      if (e.key in ARROWS && this.moves(button)) this.tell();
    });
    // The key may be let go somewhere else.
    button.addEventListener("blur", () => this.moves(button) && this.held === null && this.tell());
    button.addEventListener("click", () => {
      if (this.spots.has(key)) this.host.choose(key, this.keyed);
      this.keyed = false;
    });
    this.buttons.set(key, button);
    return button;
  }

  private moves(button: HTMLButtonElement): boolean {
    return this.moving?.on === true && this.moving.button === button;
  }

  private move(dx: number, dy: number): void {
    const { moving } = this;
    if (moving === null) return;
    moving.crop = moveCrop(moving.crop, dx, dy, moving.size, moving.place);
    this.paint();
    this.host.moved?.();
  }

  private grab(e: MouseEvent, button: HTMLButtonElement): void {
    if (e.button !== 0 || !this.moves(button)) return;
    e.preventDefault();
    button.focus({ preventScroll: true });
    this.held = { x: e.clientX, y: e.clientY };
    document.body.classList.add("book-moving");
    window.addEventListener("mousemove", this.drag);
    window.addEventListener("mouseup", this.letItGo);
    // Alt-Tab with the button held: the page never hears the release.
    window.addEventListener("blur", this.letItGo);
  }

  private readonly drag = (e: MouseEvent): void => {
    const { held, moving } = this;
    if (held === null || moving === null) return;
    // The button was released where the page could not see it.
    if ((e.buttons & 1) === 0) {
      this.letItGo();
      return;
    }
    const mm = moving.place.width / moving.button.getBoundingClientRect().width;
    // From where the mouse is, not from where it began: at the edge of the photo it turns at once.
    this.move((e.clientX - held.x) * mm, (e.clientY - held.y) * mm);
    this.held = { x: e.clientX, y: e.clientY };
  };

  private readonly letItGo = (): void => {
    this.release();
    this.tell();
    this.keepFocus();
    this.released = true;
    setTimeout(() => (this.released = false));
  };

  private release(): void {
    this.held = null;
    document.body.classList.remove("book-moving");
    window.removeEventListener("mousemove", this.drag);
    window.removeEventListener("mouseup", this.letItGo);
    window.removeEventListener("blur", this.letItGo);
  }
}
