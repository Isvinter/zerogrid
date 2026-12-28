/**
 * The places of a part of a book that can be chosen, as buttons over its
 * picture, and the moving of a photo within its place: with the mouse or the
 * arrow keys, seen at once and told only at the release.
 */
import { bookPhotoUrl, type Crop, type OpenBook, type Spot } from "./api";
import { canMove, cropPosition, cropToStart, cropWaits, inOrder, isSamePhoto, moveCrop, placeOf, spotLabel, type Place, type PlacedPhoto, type Size } from "./book-edit-logic";
import { isCover, PAGE } from "./books-logic";
import { make } from "./gear-form";

export interface BookSpotsHost {
  /** `byKey`: with the keyboard. */
  choose(place: Place, byKey: boolean): void;
  /** The photo was moved and let go. */
  crop(photo: string, crop: Crop): void;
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
  /** The crop told last. */
  told: Crop;
}

/** Nothing the user went to has the focus: the stage and the title of the side bar get it when something goes. */
function isFree(): boolean {
  const now = document.activeElement;
  return now === null || now === document.body || now.id === "book-stage" || now.id === "book-edit-title";
}

const isSame = (a: Crop, b: Crop) => Math.abs(a.x - b.x) < 1e-3 && Math.abs(a.y - b.y) < 1e-3;
const sizeOf = ({ w, h }: Spot): Size => ({ width: w, height: h });

export class BookSpots {
  readonly el = make("div", "book-spots");
  private readonly buttons = new Map<string, HTMLButtonElement>();
  private readonly spots = new Map<string, Spot>();
  private book: OpenBook | null = null;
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

  constructor(private readonly host: BookSpotsHost) {}

  /** The picture of this part is in sight. */
  show(book: OpenBook, at: number): void {
    if (this.book?.entry.id !== book.entry.id) [this.undone, this.wanted] = [null, null];
    this.book = book;
    const part = book.parts[at];
    const spots = part && !part.left_out ? inOrder(part.spots) : [];
    const width = PAGE.width * (isCover(book.parts, at) ? 1 : 2);
    const focused = [...this.buttons].find(([, button]) => button === document.activeElement)?.[0];
    const places = spots.map(placeOf);
    this.spots.clear();
    places.forEach(({ key }, i) => this.spots.set(key, spots[i]!));
    for (const key of this.buttons.keys()) if (!this.spots.has(key)) this.buttons.delete(key);
    const buttons = places.map((place, i) => {
      const button = this.buttons.get(place.key) ?? this.button(place.key);
      const { x, y, w, h } = spots[i]!;
      button.style.left = `${(x / width) * 100}%`;
      button.style.top = `${(y / PAGE.height) * 100}%`;
      button.style.width = `${(w / width) * 100}%`;
      button.style.height = `${(h / PAGE.height) * 100}%`;
      button.setAttribute("aria-label", spotLabel(book, place));
      return button;
    });
    if (buttons.length !== this.el.children.length || buttons.some((button, i) => button !== this.el.children[i])) {
      this.el.replaceChildren(...buttons);
      // Else the next Tab would begin at the top of the window.
      if (focused !== undefined) (this.buttons.get(focused) ?? document.getElementById("book-stage"))?.focus({ preventScroll: true });
    }
    this.mark(this.chosen);
    this.followPage();
    if (this.undone !== null && !cropWaits(book, this.undone, this.undone)) this.endUndo();
    this.keepFocus();
  }

  /** Outlines the chosen place. */
  mark(key: string | null): void {
    this.chosen = key;
    for (const [name, button] of this.buttons) button.setAttribute("aria-pressed", String(name === key));
  }

  focus(key: string): void {
    this.buttons.get(key)?.focus({ preventScroll: true });
  }

  /** The page in sight is that of the book as it is there. */
  shows(book: OpenBook): boolean {
    return this.book === book;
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
    if (this.book !== null && placed !== null && cropWaits(this.book, placed.photo, this.undone)) {
      this.wanted = { key, from: document.activeElement };
      return;
    }
    const last = this.moving;
    this.drop();
    const found = this.photoAt(key);
    const button = this.buttons.get(key);
    if (found === null || button === undefined || this.book === null) return;
    const { photo, size, place } = found;
    const now = { book: this.book.entry.id, key, photo };
    const crop = cropToStart(last, now, found.crop);
    const image = make("img");
    image.alt = "";
    image.draggable = false;
    image.src = bookPhotoUrl(this.book.entry.id, photo, true);
    this.moving = { ...now, on: true, button, image, size, place, crop, told: crop };
    this.paint();
    button.replaceChildren(image);
    button.classList.add("moving");
    if (focus) button.focus({ preventScroll: true });
    // The small one is there at once, the sharp one takes its place.
    const sharp = new Image();
    sharp.src = bookPhotoUrl(this.book.entry.id, photo);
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
    this.startMoving(wanted.key, isFree() || document.activeElement === wanted.from);
  }

  /** The arrow keys go to the photo that moves, unless something else got the focus. */
  private keepFocus(): void {
    if (isFree() && this.isMoving()) this.moving?.button.focus({ preventScroll: true });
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
    this.host.crop(moving.photo, moving.crop);
  }

  private photoAt(key: string): { photo: string; size: Size; place: Size; crop: Crop } | null {
    const spot = this.spots.get(key);
    if (spot === undefined || (spot.kind !== "photo" && spot.kind !== "cover")) return null;
    const photo = this.book?.photos[spot.photo];
    return photo ? { photo: spot.photo, size: photo, place: sizeOf(spot), crop: photo.crop } : null;
  }

  /** What moves goes with its place, and at the end as soon as the page shows the same. */
  private followPage(): void {
    const { moving } = this;
    if (moving === null) return;
    const now = this.buttons.get(moving.key) === moving.button ? this.photoAt(moving.key) : null;
    const same = now !== null && this.book !== null && isSamePhoto(moving, { book: this.book.entry.id, key: moving.key, photo: now.photo });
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
      const spot = this.spots.get(key);
      if (spot) this.host.choose(placeOf(spot), this.keyed);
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
