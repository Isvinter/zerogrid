/** The hover window of a pin on the map: the photos of the pin as small pictures next to it. */
import { fileHere, placeholder, smallPicture } from "./photo-tiles";
import type { TourPhoto } from "./tour-photos";

/** How long the window stays after the pointer left the pin. */
const CLOSE_MS = 300;

/** A photo on the map and its label there. */
export interface PinnedPhoto {
  photo: TourPhoto;
  label: string;
}

interface Figure {
  id: string;
  el: HTMLElement;
}

export class PhotoHover {
  private readonly el = document.getElementById("photo-hover")!;
  /** Those on the map, in the order they are shown in. */
  private pinned: ReadonlyMap<string, PinnedPhoto> = new Map();
  private figures: Figure[] = [];
  private timer: number | undefined;
  private over = false;

  constructor(private readonly open: (id: string) => void) {
    this.el.addEventListener("mouseenter", () => {
      this.over = true;
      window.clearTimeout(this.timer);
    });
    this.el.addEventListener("mouseleave", () => {
      this.over = false;
      this.hideSoon();
    });
  }

  /** Others are on the map: the window stays if its photos did, with their labels of now. */
  know(pinned: ReadonlyMap<string, PinnedPhoto>): void {
    this.pinned = pinned;
    if (this.el.hidden) return;
    if (this.figures.some(({ id }) => !pinned.has(id))) {
      this.hide();
      return;
    }
    for (const { id, el } of this.figures) {
      const { label } = pinned.get(id)!;
      el.querySelector("figcaption")!.textContent = label;
      const picture = el.querySelector("img");
      if (picture) picture.alt = label;
    }
  }

  /** Shows the photos of a pin that is at `at` on the map. */
  show(ids: readonly string[], at: { x: number; y: number }): void {
    window.clearTimeout(this.timer);
    const wanted = new Set(ids);
    this.figures = [...this.pinned].filter(([id]) => wanted.has(id)).map(([id, one]) => ({ id, el: this.figure(id, one) }));
    if (this.figures.length === 0) {
      this.hide();
      return;
    }
    this.el.replaceChildren(...this.figures.map(({ el }) => el));
    this.el.hidden = false;
    this.place(at);
  }

  hideSoon(): void {
    window.clearTimeout(this.timer);
    this.timer = window.setTimeout(() => {
      if (!this.over) this.hide();
    }, CLOSE_MS);
  }

  hide(): void {
    window.clearTimeout(this.timer);
    this.over = false;
    this.el.hidden = true;
  }

  private figure(id: string, { photo, label }: PinnedPhoto): HTMLElement {
    const figure = document.createElement("figure");
    const caption = document.createElement("figcaption");
    caption.textContent = label;
    if (!fileHere(photo)) {
      figure.classList.add("pending");
      figure.append(placeholder(photo, "div"), caption);
      return figure;
    }
    const img = smallPicture(photo, label);
    img.addEventListener("error", () => img.replaceWith(placeholder(photo, "div")));
    figure.append(img, caption);
    figure.addEventListener("click", () => this.open(id));
    return figure;
  }

  /** Next to the pin, inside the map; the window's size is capped in style.css and it scrolls. */
  private place(at: { x: number; y: number }): void {
    const { el } = this;
    const map = document.getElementById("map")!;
    const gap = 16;
    const margin = 12;
    el.scrollTop = 0;
    const width = el.offsetWidth;
    const height = el.offsetHeight;
    const left =
      at.x + gap + width <= map.clientWidth - margin ? at.x + gap : Math.max(at.x - gap - width, margin);
    const top = Math.min(Math.max(at.y - height / 2, margin), Math.max(map.clientHeight - height - margin, margin));
    el.style.left = `${left}px`;
    el.style.top = `${top}px`;
  }
}
