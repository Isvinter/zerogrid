/**
 * Dragging a day of the list of a review into another chapter. What happens on the way
 * is `DayDrag`, without the DOM; `dragDays` brings it to the page. No run-time imports,
 * so `node --test` can load it. With the keyboard the same is in the menu of the day.
 */

export interface Point {
  x: number;
  y: number;
}

/** What is dragged, where the pointer is, and the chapter that would take it. */
export interface Dragged extends Point {
  key: string;
  to: string | null;
}

export interface DragHost {
  /** The chapter at this place of the window. */
  chapterAt(x: number, y: number): string | null;
  /** Whether the day can go there; not into the chapter it is in. */
  accepts(key: string, chapter: string): boolean;
  /** Where the list is seen, in the window. */
  area(): { top: number; bottom: number };
  scroll(by: number): void;
  /** `null`: nothing is dragged any more. */
  show(now: Dragged | null): void;
  drop(key: string, chapter: string): void;
  /** Runs it with the next picture; what it returns takes that back. */
  frame(run: () => void): () => void;
}

/** So far a press may move and still be none. */
const SLACK = 4;
/** So near to the edge the list scrolls, in pixels. */
export const EDGE = 56;
/** So many pixels at most with each picture. */
const FASTEST = 16;

/** How far the list scrolls with the next picture, with the pointer at this height. */
export function edgeStep(y: number, { top, bottom }: { top: number; bottom: number }): number {
  const edge = Math.min(EDGE, (bottom - top) / 3);
  const into = (depth: number) => Math.ceil(Math.min(1, Math.max(0, depth / edge)) * FASTEST);
  const [up, down] = [into(top + edge - y), into(y - (bottom - edge))];
  return down > 0 ? down : up > 0 ? -up : 0;
}

export class DayDrag {
  private key: string | null = null;
  private from: Point = { x: 0, y: 0 };
  private at: Point = { x: 0, y: 0 };
  private to: string | null = null;
  private moving = false;
  private stopFrame: (() => void) | null = null;
  private readonly host: DragHost;

  // Spelled out: `node --test` knows no parameter properties.
  constructor(host: DragHost) {
    this.host = host;
  }

  /** A day is on its way. */
  get on(): boolean {
    return this.moving;
  }

  press(key: string, x: number, y: number): void {
    this.cancel();
    this.key = key;
    this.from = this.at = { x, y };
  }

  move(x: number, y: number): void {
    if (this.key === null) return;
    this.at = { x, y };
    if (!this.moving && Math.hypot(x - this.from.x, y - this.from.y) < SLACK) return;
    this.moving = true;
    this.look();
    this.go();
  }

  /** The button is let go: the day goes into the chapter there, if that is another one. */
  release(): void {
    if (this.moving) this.look();
    const { key, to } = this;
    this.cancel();
    if (key !== null && to !== null) this.host.drop(key, to);
  }

  /** Whether there was something to end. */
  cancel(): boolean {
    const was = this.moving;
    this.stopFrame?.();
    this.stopFrame = this.key = this.to = null;
    this.moving = false;
    if (was) this.host.show(null);
    return was;
  }

  /** The list was drawn anew: without its row there is nothing to drag, else the chapters may stand elsewhere. */
  follow(isThere: (key: string) => boolean): void {
    if (this.key === null) return;
    if (!isThere(this.key)) this.cancel();
    else if (this.moving) this.look();
  }

  private look(): void {
    const { x, y } = this.at;
    const chapter = this.host.chapterAt(x, y);
    this.to = chapter !== null && this.host.accepts(this.key!, chapter) ? chapter : null;
    this.host.show({ key: this.key!, to: this.to, x, y });
  }

  /** Near the edge the list goes on, also while the pointer rests. */
  private go(): void {
    if (this.stopFrame !== null) return;
    this.stopFrame = this.host.frame(() => {
      this.stopFrame = null;
      const by = edgeStep(this.at.y, this.host.area());
      if (by === 0) return;
      this.host.scroll(by);
      this.look();
      this.go();
    });
  }
}

export interface DragPage {
  /** What scrolls. Its chapters have `data-chapter`, its rows `data-key`, the handles `data-part="grip"`. */
  body: HTMLElement;
  accepts(key: string, chapter: string): boolean;
  drop(key: string, chapter: string): void;
  /** What stands beside the pointer. */
  label(key: string): string;
}

/** Makes the days of the list go with the pointer by their handles. */
export function dragDays({ body, accepts, drop, label }: DragPage): DayDrag {
  const ghost = document.createElement("div");
  ghost.className = "review-ghost";
  ghost.setAttribute("aria-hidden", "true");
  let pointer: number | null = null;
  const drag = new DayDrag({
    chapterAt: (x, y) => {
      const group = document.elementFromPoint(x, y)?.closest<HTMLElement>("[data-chapter]");
      return group && body.contains(group) ? group.dataset.chapter! : null;
    },
    accepts,
    area: () => body.getBoundingClientRect(),
    scroll: (by) => body.scrollBy(0, by),
    show: (now) => {
      document.body.classList.toggle("review-dragging", now !== null);
      for (const group of body.querySelectorAll<HTMLElement>("[data-chapter]")) group.toggleAttribute("data-drop", now !== null && group.dataset.chapter === now.to);
      for (const row of body.querySelectorAll<HTMLElement>(".review-day")) row.toggleAttribute("data-dragged", now !== null && row.dataset.key === now.key);
      if (now === null) {
        ghost.remove();
        return;
      }
      if (!ghost.isConnected) {
        ghost.textContent = label(now.key);
        document.body.append(ghost);
      }
      ghost.style.transform = `translate(${now.x + 12}px, ${now.y + 8}px)`;
    },
    drop,
    frame: (run) => {
      const id = requestAnimationFrame(run);
      return () => cancelAnimationFrame(id);
    },
  });
  const end = (finish: () => void) => {
    pointer = null;
    finish();
  };
  body.addEventListener("pointerdown", (e) => {
    const grip = e.target instanceof Element ? e.target.closest('[data-part="grip"]') : null;
    const key = grip?.closest<HTMLElement>("[data-key]")?.dataset.key;
    if (key === undefined || e.button !== 0) return;
    // Nothing is selected, and the focus stays where it is.
    e.preventDefault();
    pointer = e.pointerId;
    drag.press(key, e.clientX, e.clientY);
  });
  window.addEventListener("pointermove", (e) => {
    if (e.pointerId !== pointer) return;
    // The button was released where the page could not see it.
    if ((e.buttons & 1) === 0) end(() => drag.cancel());
    else drag.move(e.clientX, e.clientY);
  });
  window.addEventListener("pointerup", (e) => {
    if (e.pointerId !== pointer) return;
    drag.move(e.clientX, e.clientY);
    end(() => drag.release());
  });
  window.addEventListener("pointercancel", (e) => e.pointerId === pointer && end(() => drag.cancel()));
  // Alt-Tab with the button held: the page never hears the release.
  window.addEventListener("blur", () => pointer !== null && end(() => drag.cancel()));
  document.addEventListener(
    "keydown",
    (e) => {
      if (e.key !== "Escape" || !drag.cancel()) return;
      pointer = null;
      e.preventDefault();
      e.stopPropagation();
    },
    true,
  );
  return drag;
}
