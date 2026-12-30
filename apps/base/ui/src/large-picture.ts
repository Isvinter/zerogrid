/**
 * The picture of a large view: the small one at once, and the full one in its
 * place as soon as it is there. No imports at run time, for `node --test`.
 */

/** So long a photo stays before it is loaded in full: not while leafing past it. */
export const FULL_MS = 150;

/** The picture in full: on its way, there, or not to be had. */
export type FullPicture = "asked" | "there" | "failed";

/** The addresses of a photo. */
export interface PictureUrls {
  small: string;
  full: string;
}

export interface LargePictureHost<P> {
  /** A new, empty picture. */
  make(): P;
  /** This one takes the place of the last; the small one is not loaded yet. */
  put(picture: P, full: boolean): void;
  /** The small one cannot be shown, and the full one is not there. */
  smallFailed(): void;
  /** What became of the full one; `put` was called before. */
  told(state: "there" | "failed"): void;
}

/** Does one thing at a time; of those that wait only the newest. */
export class Latest {
  private busy = false;
  private next: (() => Promise<void>) | null = null;

  want(run: () => Promise<void>): void {
    this.next = run;
    void this.go();
  }

  /** What waits is not wanted any more. */
  drop(): void {
    this.next = null;
  }

  private async go(): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    while (this.next !== null) {
      const run = this.next;
      this.next = null;
      await run().catch(() => undefined);
    }
    this.busy = false;
  }
}

export class LargePicture<P extends EventTarget & { src: string }> {
  private photo: PictureUrls | null = null;
  private full: FullPicture = "asked";
  /** Base goes on making a picture nobody waits for any more, so the next one waits for its end. */
  private readonly loading = new Latest();
  private wait: ReturnType<typeof setTimeout> | undefined;
  /** Counts the photos: what comes late for another one is dropped. */
  private turn = 0;
  private readonly host: LargePictureHost<P>;

  constructor(host: LargePictureHost<P>) {
    this.host = host;
  }

  get state(): FullPicture {
    return this.full;
  }

  show(photo: PictureUrls): void {
    this.drop();
    this.photo = photo;
    const { turn } = this;
    const small = this.host.make();
    small.addEventListener("error", () => {
      if (turn === this.turn && this.full !== "there") this.host.smallFailed();
    });
    small.src = photo.small;
    this.host.put(small, false);
    this.wait = setTimeout(() => this.loading.want(() => this.load(photo)), FULL_MS);
  }

  /** The file may be there again: a full picture that failed is loaded once more. */
  again(): void {
    const { photo } = this;
    if (photo !== null && this.full === "failed") this.loading.want(() => this.load(photo));
  }

  /** The view closes, or shows another photo. */
  drop(): void {
    this.turn++;
    this.photo = null;
    this.full = "asked";
    clearTimeout(this.wait);
    this.loading.drop();
  }

  private async load(photo: PictureUrls): Promise<void> {
    const { turn } = this;
    this.full = "asked";
    const picture = this.host.make();
    const state = await new Promise<"there" | "failed">((resolve) => {
      picture.addEventListener("load", () => resolve("there"));
      picture.addEventListener("error", () => resolve("failed"));
      picture.src = photo.full;
    });
    if (turn !== this.turn) return;
    this.full = state;
    if (state === "there") this.host.put(picture, true);
    this.host.told(state);
  }
}
