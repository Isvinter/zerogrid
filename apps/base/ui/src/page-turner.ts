/** Leafing through a finished photo book, photo calendar or review, in place of the map. */
import { fitPart, pixelsWide, turned } from "./books-logic";
import type { One } from "./creative-list";
import { make } from "./gear-form";
import { t } from "./i18n";
import { PHOTO_ICONS } from "./icons";
import { typing } from "./photos";

/** Where a key means something else than leafing; a proposal can be longer than its room. */
const OWN_KEYS = "dialog, [role=dialog], [role=menu], [role=tablist], #review-write-proposed";

/** What is leafed through: the parts of `W`, a spread or a sheet each. */
export interface Leaves<W> {
  id(work: W): string;
  parts(work: W): readonly unknown[];
  url(work: W, at: number, width: number): string;
  label(work: W, at: number): string;
  /** Whether the part is a single page. */
  single(work: W, at: number): boolean;
  /** Whether it is not in the PDF. */
  leftOut(work: W, at: number): boolean;
}

export interface TurnerHost<W> {
  /** What lies over the picture of a part, as large as it. */
  overlay?: HTMLElement;
  /** The part to be in sight, or what is on it, is another one; its picture may still be on its way. */
  turned(work: W, at: number): void;
  /** The picture in sight is that of this part, as it is now. */
  seen(work: W, at: number): void;
  /** The keys may turn the pages. */
  mayTurn(): boolean;
  closed(): void;
}

export class PageTurner<W> {
  private work: W | null = null;
  private open = false;
  /** The part to be in sight; the last one stays until its picture is there. */
  private at = 0;
  /** What is in sight, by its address. */
  private seen: string | null = null;
  /** The pictures of the part in sight and of its neighbours, by their addresses. */
  private readonly pictures = new Map<string, Promise<HTMLImageElement>>();
  private drawing = false;
  private readonly stage: HTMLElement;
  /** The picture in sight with the overlay. */
  private readonly page = make("div", "book-page");

  /** `one`: what the ids of the elements begin with. */
  constructor(
    private readonly one: One,
    private readonly leaves: Leaves<W>,
    private readonly host: TurnerHost<W>,
  ) {
    this.stage = this.el("stage");
    this.el("pane").setAttribute("aria-label", t(`${one}s.pages.region`));
    for (const [id, sign, label, step] of [
      ["prev", PHOTO_ICONS.prev, "books.page.prev", -1],
      ["next", PHOTO_ICONS.next, "books.page.next", 1],
    ] as const) {
      const arrow = this.el(id);
      arrow.innerHTML = sign;
      arrow.title = t(label);
      arrow.setAttribute("aria-label", t(label));
      arrow.addEventListener("click", () => this.go(step));
    }
    document.addEventListener("keydown", (e) => this.key(e));
    new ResizeObserver(() => this.resized()).observe(this.stage);
  }

  private el<T extends HTMLElement>(name: string): T {
    return document.getElementById(`${this.one}-${name}`) as T;
  }

  /** The same one again keeps its place. */
  show(work: W): void {
    const same = this.work !== null && this.leaves.id(this.work) === this.leaves.id(work);
    if (!same) this.clear();
    this.work = work;
    this.at = turned(this.leaves.parts(work), same ? this.at : 0, 0);
    this.open = true;
    this.el("pane").hidden = false;
    this.host.turned(work, this.at);
    this.update();
  }

  close(): void {
    if (!this.open) return;
    this.open = false;
    this.host.closed();
    this.el("pane").hidden = true;
    this.pictures.clear();
  }

  /** Another account is open, or none: nothing stays, also not out of sight. */
  forget(): void {
    this.close();
    this.work = null;
    this.clear();
  }

  /** Leafs by `step` parts; an infinite step goes to the end. */
  go(step: number): void {
    if (!this.open || this.work === null) return;
    this.at = turned(this.leaves.parts(this.work), this.at, step);
    this.host.turned(this.work, this.at);
    this.update();
  }

  /** A change moved the part in sight there: `show` tells it next. */
  moved(at: number): void {
    this.at = at;
  }

  /** Leafs to a part. */
  goTo(at: number): void {
    this.go(at - this.at);
  }

  private key(e: KeyboardEvent): void {
    if (!this.open || e.defaultPrevented || e.ctrlKey || e.altKey || e.metaKey || e.shiftKey) return;
    // The arrows mean nothing to a tick.
    if (typing(e.target) && !(e.target instanceof HTMLInputElement && e.target.type === "checkbox")) return;
    if (e.target instanceof Element && e.target.closest(OWN_KEYS) !== null) return;
    if (!this.host.mayTurn()) return;
    if (e.key === "ArrowLeft") this.go(-1);
    else if (e.key === "ArrowRight") this.go(1);
    else if (e.key === "Home") this.go(-Infinity);
    else if (e.key === "End") this.go(Infinity);
    else return;
    e.preventDefault();
  }

  private clear(): void {
    this.seen = null;
    this.pictures.clear();
    this.stage.replaceChildren();
    this.el("at").textContent = "";
  }

  private update(): void {
    const parts = this.work === null ? [] : this.leaves.parts(this.work);
    const [prev, next] = [this.el<HTMLButtonElement>("prev"), this.el<HTMLButtonElement>("next")];
    const focused = document.activeElement;
    prev.disabled = turned(parts, this.at, -1) === this.at;
    next.disabled = turned(parts, this.at, 1) === this.at;
    // An arrow greyed out would take the focus with it.
    if (focused === prev && prev.disabled) next.focus({ preventScroll: true });
    if (focused === next && next.disabled) prev.focus({ preventScroll: true });
    void this.draw();
  }

  private size(at: number): { width: number; height: number } {
    return fitPart(this.work === null || this.leaves.single(this.work, at), this.stage.clientWidth, this.stage.clientHeight);
  }

  /** The address of a part in the size it has here; `null`: there is nothing to show, or no room. */
  private url(at: number): string | null {
    const { width } = this.size(at);
    if (!this.open || this.work === null || at >= this.leaves.parts(this.work).length || width === 0) return null;
    return this.leaves.url(this.work, at, pixelsWide(width, devicePixelRatio));
  }

  /** The picture at `url`, ready to be drawn at once. */
  private picture(url: string): Promise<HTMLImageElement> {
    let picture = this.pictures.get(url);
    if (picture === undefined) {
      const image = new Image();
      image.src = url;
      picture = image.decode().then(() => image);
      this.pictures.set(url, picture);
      // Asked for again when the part comes into sight the next time.
      picture.catch(() => this.pictures.delete(url));
    }
    return picture;
  }

  /** One at a time: who leafs fast sees some parts and ends at the right one. */
  private async draw(): Promise<void> {
    if (this.drawing) return;
    this.drawing = true;
    try {
      for (;;) {
        const { work, at } = this;
        const url = this.url(at);
        if (url === null || work === null) break;
        if (url === this.seen) {
          // Another part may have changed, and with it the numbers of the pages.
          this.mark(work, at);
          break;
        }
        const picture = await this.picture(url).catch(() => null);
        if (this.open && this.work !== null && this.leaves.id(this.work) === this.leaves.id(work)) this.put(url, work, at, picture);
      }
    } finally {
      this.drawing = false;
    }
    this.loadNeighbours();
  }

  private put(url: string, work: W, at: number, picture: HTMLImageElement | null): void {
    this.seen = url;
    if (picture === null) {
      // The places go with the picture. If one has the focus, the stage gets it: else the next Tab would begin at the top.
      if (this.page.contains(document.activeElement)) this.stage.focus({ preventScroll: true });
      this.stage.replaceChildren(make("p", "", t(`${this.one}s.page.broken`)));
    } else {
      picture.draggable = false;
      picture.dataset.part = String(at);
      // The overlay stays where it is: it may have the focus.
      const before = this.page.querySelector(":scope > img");
      if (before === null) this.page.replaceChildren(picture, ...(this.host.overlay ? [this.host.overlay] : []));
      else before.replaceWith(picture);
      if (this.page.parentElement !== this.stage) this.stage.replaceChildren(this.page);
      this.fit();
    }
    this.mark(work, at);
  }

  private mark(work: W, at: number): void {
    const label = this.leaves.label(work, at);
    const said = this.el("at");
    // Said again each time it is set.
    if (said.textContent !== label) said.textContent = label;
    const picture = this.page.querySelector<HTMLImageElement>(":scope > img");
    if (picture !== null) picture.alt = label;
    this.page.classList.toggle("left-out", this.leaves.leftOut(work, at));
    this.host.seen(work, at);
  }

  private loadNeighbours(): void {
    const { work, at } = this;
    if (work === null) return;
    const parts = this.leaves.parts(work);
    const near = [at, turned(parts, at, 1), turned(parts, at, -1)].map((part) => this.url(part));
    for (const url of this.pictures.keys()) if (!near.includes(url)) this.pictures.delete(url);
    for (const url of near) if (url !== null) this.picture(url).catch(() => undefined);
  }

  /** The picture in sight fills its room at once; a sharper one follows if it is needed. */
  private fit(): void {
    const picture = this.page.querySelector<HTMLImageElement>(":scope > img");
    if (picture === null) return;
    const { width, height } = this.size(Number(picture.dataset.part));
    this.page.style.width = `${width}px`;
    this.page.style.height = `${height}px`;
  }

  private resized(): void {
    if (!this.open) return;
    this.fit();
    void this.draw();
  }
}
