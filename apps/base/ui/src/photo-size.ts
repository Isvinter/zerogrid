/** The size of the large photo view: its limits, its handles and what is remembered of it. */

/** Where the size chosen by the user is kept. */
export const PHOTO_SIZE_KEY = "zerogrid.base.photo-size";

/** Smallest size, unless the map has no room for it. */
const MIN: Size = { width: 280, height: 240 };
/** Right of the view, for the zoom buttons. */
const RIGHT = 52;
/** Above the view. */
const TOP = 12;
/** Below the view, for the filmstrip. */
const BOTTOM = 124;
/** This much of the map stays free on the left ... */
const FREE_LEFT = 200;
/** ... unless the view would become narrower than this and its handles hard to reach. */
const NARROWEST = 120;
/** Smaller mouse movements along a side are a shaky click and do not resize it. */
const MIN_MOVE = 3;
/** Part of the map's width the view takes by default. */
const DEFAULT_WIDTH = 0.46;

export interface Size {
  width: number;
  height: number;
}

/** The size chosen by the user; `null` stands for the default, which follows the map. */
export interface WantedSize {
  width: number | null;
  height: number | null;
}

/** The size as it was saved; anything else than a saved size counts as the default. */
export function parseWanted(stored: string | null): WantedSize {
  const none: WantedSize = { width: null, height: null };
  const valid = (value: unknown): value is number | null =>
    value === null || (typeof value === "number" && Number.isFinite(value) && value > 0);
  try {
    const value: unknown = JSON.parse(stored ?? "null");
    if (typeof value !== "object" || value === null) return none;
    const { width, height } = value as Record<string, unknown>;
    return valid(width) && valid(height) ? { width, height } : none;
  } catch {
    return none;
  }
}

/** The size to show on a map of this size. */
export function fitPhotoSize(wanted: WantedSize, map: Size): Size {
  const maxWidth = Math.max(map.width - RIGHT - FREE_LEFT, Math.min(NARROWEST, map.width - RIGHT - TOP));
  const maxHeight = Math.max(map.height - TOP - BOTTOM, 0);
  const width = wanted.width === null ? DEFAULT_WIDTH * map.width : Math.max(wanted.width, MIN.width);
  const height = wanted.height === null ? maxHeight : Math.max(wanted.height, MIN.height);
  return { width: Math.round(Math.min(width, maxWidth)), height: Math.round(Math.min(height, maxHeight)) };
}

export interface Box {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/**
 * How far the middle of the larger free part of the map is from the map's
 * middle. Free is what lies left of the view or below it, above the filmstrip.
 */
export function freeMiddleOffset(map: Box, viewer: Box, strip: Box): [number, number] {
  const left: Box = { left: map.left, top: map.top, right: viewer.left, bottom: strip.top };
  const below: Box = { left: map.left, top: viewer.bottom, right: map.right, bottom: strip.top };
  const area = (box: Box) => Math.max(box.right - box.left, 0) * Math.max(box.bottom - box.top, 0);
  const free = area(below) > area(left) ? below : left;
  return [(free.left + free.right - map.left - map.right) / 2, (free.top + free.bottom - map.top - map.bottom) / 2];
}

/** What is needed while a handle is dragged. */
interface Drag {
  x: number;
  y: number;
  /** The size shown at the start; the wanted one may be larger than the map allows. */
  size: Size;
  /** The wanted size at the start. */
  wanted: WantedSize;
  /** The sides this handle moves. */
  sides: (keyof Size)[];
  /** The sides moved far enough to be resized. */
  moved: Set<keyof Size>;
}

/** Sizes the photo view, which hangs in the top right corner of the map, and drags its handles. */
export class PhotoSize {
  private wanted = parseWanted(localStorage.getItem(PHOTO_SIZE_KEY));
  private drag: Drag | null = null;

  constructor(
    private readonly viewer: HTMLElement,
    private readonly wrap: HTMLElement,
  ) {
    for (const grip of viewer.querySelectorAll<HTMLElement>(".photo-resize")) {
      grip.addEventListener("mousedown", (e) => this.start(e, grip));
      if (grip.dataset.edge === "corner") grip.addEventListener("dblclick", () => this.reset());
    }
    new ResizeObserver(() => this.apply()).observe(wrap);
    this.apply();
  }

  /** Ends dragging, if a handle is being dragged, and saves the size. */
  stop(): void {
    const drag = this.drag;
    if (!drag) return;
    this.drag = null;
    window.removeEventListener("mousemove", this.move);
    window.removeEventListener("mouseup", this.release);
    this.wrap.classList.remove("resizing");
    this.wrap.style.cursor = "";
    if (this.wanted.width !== drag.wanted.width || this.wanted.height !== drag.wanted.height) {
      localStorage.setItem(PHOTO_SIZE_KEY, JSON.stringify(this.wanted));
    }
  }

  private mapSize(): Size {
    return { width: this.wrap.clientWidth, height: this.wrap.clientHeight };
  }

  private apply(): void {
    const { width, height } = fitPhotoSize(this.wanted, this.mapSize());
    this.viewer.style.width = `${width}px`;
    this.viewer.style.height = `${height}px`;
  }

  private reset(): void {
    this.stop();
    this.wanted = { width: null, height: null };
    localStorage.removeItem(PHOTO_SIZE_KEY);
    this.apply();
  }

  private start(e: MouseEvent, grip: HTMLElement): void {
    if (e.button !== 0) return;
    e.preventDefault();
    this.stop();
    const edge = grip.dataset.edge;
    this.drag = {
      x: e.clientX,
      y: e.clientY,
      size: fitPhotoSize(this.wanted, this.mapSize()),
      wanted: { ...this.wanted },
      sides: edge === "left" ? ["width"] : edge === "bottom" ? ["height"] : ["width", "height"],
      moved: new Set(),
    };
    // The map does not see the mouse meanwhile, see style.css.
    this.wrap.classList.add("resizing");
    this.wrap.style.cursor = getComputedStyle(grip).cursor;
    window.addEventListener("mousemove", this.move);
    window.addEventListener("mouseup", this.release);
  }

  private readonly move = (e: MouseEvent): void => {
    const drag = this.drag;
    if (!drag) return;
    // The button was released where the page could not see it.
    if ((e.buttons & 1) === 0) {
      this.stop();
      return;
    }
    const by: Size = { width: drag.x - e.clientX, height: e.clientY - drag.y };
    const size = fitPhotoSize(
      { width: drag.size.width + by.width, height: drag.size.height + by.height },
      this.mapSize(),
    );
    for (const side of drag.sides) {
      if (Math.abs(by[side]) >= MIN_MOVE) drag.moved.add(side);
      if (!drag.moved.has(side)) continue;
      // A side shown as before stays as wanted, even if the map has no room for that now.
      this.wanted[side] = size[side] === drag.size[side] ? drag.wanted[side] : size[side];
    }
    this.apply();
  };

  private readonly release = (e: MouseEvent): void => {
    if (e.button === 0) this.stop();
  };
}
