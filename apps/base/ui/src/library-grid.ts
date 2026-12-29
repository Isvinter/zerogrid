/**
 * The photos of the area "Fotos" by month, up to 50.000 of them. Only the rows
 * around those in sight are in the document. For Tab the grid is one stop; the
 * keys move within it. The photo at the top stays there when the window gets
 * another size or the same search has another answer.
 */
import { libraryUrl, type LibraryFound, type LibraryHit } from "./api";
import { make } from "./gear-form";
import { PHOTO_MISSING } from "./icons";
import { t } from "./i18n";
import {
  anchorAt, columnsIn, keyOf, monthName, neighbour, photoName, placeOf, revealed, rowAt, rowsOf, step, topOf, visible, type Anchor,
  type GridRow,
} from "./library-logic";

/** Pixels: the least width of a tile, the gap between two, and a heading with the room around it. */
const TILE = 120;
const GAP = 6;
const HEAD = 48;
/** The first photo with its heading above it. */
const TOP: Anchor = { at: 0, below: HEAD };
/** So long a tile has to stay before its picture is loaded: most of those that fly by are not. */
const LOAD_MS = 100;

type Months = LibraryFound["months"];

export interface LibraryGridHost {
  open(hit: LibraryHit): void;
  /** The focus was on a photo, and there are none any more. */
  focusLost(): void;
}

export class LibraryGrid {
  /** As high as all rows. */
  private readonly sheet = make("div", "library-sheet");
  private months: Months = [];
  /** All photos, one month after the other. */
  private hits: LibraryHit[] = [];
  private rows: GridRow[] = [];
  private columns = 0;
  /** The rows in the document, by what stands in them. */
  private shown = new Map<string, HTMLElement>();
  /** The tiles in the document, by `keyOf`. */
  private tiles = new Map<string, HTMLElement>();
  /** What was drawn last; empty: draw in any case. */
  private drawn = "";
  /** Tiles whose picture is not asked for yet. */
  private waiting = new Set<HTMLElement>();
  private loading: ReturnType<typeof setTimeout> | undefined;
  /** The photo that has the focus, or gets it with Tab. */
  private current = 0;
  /** The column where the way up or down began. */
  private column: number | undefined;
  private anchor = TOP;
  /** Where the grid was scrolled to by itself. */
  private scrolledTo = 0;

  /** `el` scrolls. */
  constructor(
    private readonly el: HTMLElement,
    private readonly host: LibraryGridHost,
  ) {
    this.sheet.setAttribute("role", "grid");
    this.sheet.setAttribute("aria-label", t("library.grid"));
    this.sheet.setAttribute("aria-readonly", "true");
    el.append(this.sheet);
    el.addEventListener("scroll", () => this.scrolled(), { passive: true });
    this.sheet.addEventListener("focusin", (e) => this.focused(e.target));
    this.sheet.addEventListener("keydown", (e) => this.key(e));
    this.sheet.addEventListener("click", (e) => {
      const at = this.placeOfTile(e.target);
      if (at !== null) host.open(this.hits[at]!);
    });
    new ResizeObserver(() => this.layout()).observe(el);
  }

  /** `fresh`: something else is looked for, so it begins at the top. */
  show(months: Months, fresh: boolean): void {
    const before = this.hits;
    // Scrolled since, and the event is still on its way.
    if (this.moved()) this.keepAnchor();
    const inside = this.sheet.contains(document.activeElement);
    const atTop = this.anchor.at === 0 && this.anchor.below >= HEAD;
    this.months = months;
    this.hits = months.flatMap(({ photos }) => photos);
    this.column = undefined;
    const place = (at: number) => (fresh ? null : placeOf(before, at, this.hits)) ?? 0;
    this.current = place(this.current);
    this.anchor = fresh || atTop ? TOP : { ...this.anchor, at: place(this.anchor.at) };
    this.columns = 0;
    this.layout(inside);
    this.loadNow();
    this.tryAgain();
    if (!inside || this.sheet.contains(document.activeElement)) return;
    if (this.hits.length === 0) this.host.focusLost();
    else this.tile(this.current)?.focus({ preventScroll: true });
  }

  /** Lays the rows out for the width there is now. Out of sight there is none: the next time does it. */
  layout(keepCurrent = false): void {
    const width = this.sheet.clientWidth;
    if (width === 0) {
      // Nothing of the answer before stays in the document.
      if (this.columns === 0) {
        this.rows = [];
        this.place([]);
      }
      return;
    }
    const { columns, tile } = columnsIn(width, TILE, GAP);
    if (columns !== this.columns || this.sheet.style.getPropertyValue("--tile") !== `${tile}px`) {
      this.rows = rowsOf(this.months, columns, { tile, gap: GAP, head: HEAD });
      this.columns = columns;
      this.column = undefined;
      this.sheet.style.setProperty("--tile", `${tile}px`);
      const last = this.rows.at(-1);
      this.sheet.style.height = `${last ? last.top + last.height + GAP : 0}px`;
      this.sheet.setAttribute("aria-rowcount", String(this.rows.length));
      this.sheet.setAttribute("aria-colcount", String(columns));
      this.drawn = "";
    }
    this.scrollTo(topOf(this.rows, this.anchor));
    this.draw(keepCurrent);
  }

  /** Brings a photo into sight and gives it the focus, if it is still there. */
  focus(hit: LibraryHit): void {
    if (this.reach(hit)) this.focusCurrent();
  }

  /** Brings a photo into sight and makes it the current one, if it is still there. */
  reach(hit: LibraryHit): boolean {
    const at = this.hits.findIndex((other) => keyOf(other) === keyOf(hit));
    if (at < 0 || this.rows.length === 0) return false;
    this.to(at);
    return true;
  }

  /** The focus goes to the current photo; if that one went, to the one that took its place. */
  focusCurrent(): void {
    if (this.rows.length === 0) this.host.focusLost();
    else this.go(this.current);
  }

  /** What its tile is called. */
  nameOf(hit: LibraryHit): string {
    for (const { month, photos } of this.months) {
      const at = photos.findIndex((other) => keyOf(other) === keyOf(hit));
      if (at >= 0) return photoName(month, at, photos.length);
    }
    return "";
  }

  /** The photo before or after this one. */
  neighbour(hit: LibraryHit, by: 1 | -1): LibraryHit | null {
    return neighbour(this.hits, hit, by);
  }

  has(hit: LibraryHit): boolean {
    return this.hits.some((other) => keyOf(other) === keyOf(hit));
  }

  /** Another account is open, or none. */
  reset(): void {
    this.show([], true);
  }

  private go(at: number): void {
    this.to(at);
    this.tile(at)?.focus({ preventScroll: true });
  }

  private to(at: number): void {
    this.current = at;
    this.scrollTo(revealed(this.rows, rowAt(this.rows, at), this.el.scrollTop, this.el.clientHeight));
    this.keepAnchor();
    this.draw(true);
  }

  private key(e: KeyboardEvent): void {
    if (e.altKey || e.metaKey || e.shiftKey) return;
    const at = this.placeOfTile(e.target);
    if (at === null) return;
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      if (!e.repeat) this.host.open(this.hits[at]!);
      return;
    }
    const next = step(this.rows, at, e.key, this.el.clientHeight, this.column);
    if (next === null) return;
    e.preventDefault();
    this.go(next.at);
    this.column = next.column;
  }

  private focused(target: EventTarget | null): void {
    const at = this.placeOfTile(target);
    if (at === null) return;
    this.current = at;
    this.column = undefined;
    this.markStop();
  }

  private scrolled(): void {
    if (this.el.clientHeight === 0) return;
    // What is at the top now is to stay there.
    if (this.moved()) this.keepAnchor();
    this.draw();
  }

  /** The user scrolled since the grid was drawn or did so itself. */
  private moved(): boolean {
    return this.el.clientHeight > 0 && this.rows.length > 0 && Math.abs(this.el.scrollTop - this.scrolledTo) > 1;
  }

  private scrollTo(top: number): void {
    if (Math.abs(this.el.scrollTop - top) > 0.5) this.el.scrollTop = top;
    // It may not go that far.
    this.scrolledTo = this.el.scrollTop;
  }

  /** What is at the top now stays there. */
  private keepAnchor(): void {
    this.scrolledTo = this.el.scrollTop;
    this.anchor = anchorAt(this.rows, this.scrolledTo);
  }

  /** `keepCurrent`: the current photo is to be there, also out of sight. */
  private draw(keepCurrent = false): void {
    const { rows, el } = this;
    const height = el.clientHeight;
    // Half as much again above and below, so that rows are there before they come into sight.
    const { from, to } = visible(rows, el.scrollTop - height / 2, height * 2);
    const wanted = Array.from({ length: to - from }, (_, i) => from + i);
    // The photo with the focus stays, else the focus would be lost.
    if (rows.length > 0 && (keepCurrent || this.sheet.contains(document.activeElement))) {
      const index = rowAt(rows, this.current);
      if (index < from) wanted.unshift(index);
      else if (index >= to) wanted.push(index);
    }
    const drawn = `${from} ${to} ${wanted.length} ${wanted[0]} ${wanted.at(-1)}`;
    if (drawn !== this.drawn) {
      this.drawn = drawn;
      this.place(wanted);
    }
    this.markStop();
  }

  /** Puts these rows into the document, in their order, and takes out all others. Rows and tiles that are there stay. */
  private place(wanted: number[]): void {
    const focused = document.activeElement;
    const inside = focused instanceof HTMLElement && this.sheet.contains(focused);
    const next = new Map<string, [HTMLElement, number]>();
    for (const index of wanted) {
      const { month, first, count } = this.rows[index]!;
      const photos = this.hits.slice(first, first + count);
      const key = count === 0 ? `month ${this.months[month]!.month}` : photos.map(keyOf).join(" ");
      next.set(key, [this.shown.get(key) ?? make("div", count === 0 ? "library-month" : "library-row"), index]);
    }
    const tiles = new Map<string, HTMLElement>();
    for (const [row, index] of next.values()) this.fill(row, index, tiles);
    for (const [key, row] of this.shown) if (!next.has(key)) row.remove();
    for (const [key, tile] of this.tiles) {
      if (tiles.has(key)) continue;
      // It is not worth loading any more.
      this.waiting.delete(tile);
      tile.querySelector("img")?.removeAttribute("src");
    }
    this.tiles = tiles;
    let before = this.sheet.firstElementChild;
    for (const [row] of next.values()) {
      if (row === before) before = before.nextElementSibling;
      else this.sheet.insertBefore(row, before);
    }
    this.shown = new Map([...next].map(([key, [row]]) => [key, row]));
    // Its tile moved into another row.
    if (inside && document.activeElement !== focused && this.sheet.contains(focused)) focused.focus({ preventScroll: true });
  }

  private fill(row: HTMLElement, index: number, tiles: Map<string, HTMLElement>): void {
    const { month, first, count, top } = this.rows[index]!;
    const { month: name, photos } = this.months[month]!;
    row.setAttribute("role", "row");
    row.setAttribute("aria-rowindex", String(index + 1));
    row.style.top = `${top}px`;
    if (count === 0) {
      if (row.firstChild) return;
      const heading = make("div", "", monthName(name));
      heading.setAttribute("role", "rowheader");
      row.append(heading);
      return;
    }
    // The first photo of the month stands below its heading.
    const begin = first - this.firstOf(index);
    for (let i = 0; i < count; i++) {
      const hit = this.hits[first + i]!;
      const key = keyOf(hit);
      const tile = this.tiles.get(key) ?? this.newTile(hit);
      tiles.set(key, tile);
      tile.dataset.at = String(first + i);
      tile.setAttribute("aria-label", photoName(name, begin + i, photos.length));
      tile.setAttribute("aria-colindex", String(i + 1));
      if (row.children[i] !== tile) row.insertBefore(tile, row.children[i] ?? null);
    }
  }

  /** The first photo of the month the row belongs to. */
  private firstOf(index: number): number {
    let head = index;
    while (this.rows[head]!.count > 0) head--;
    return this.rows[head]!.first;
  }

  private newTile(hit: LibraryHit): HTMLElement {
    const tile = make("div", "library-tile");
    tile.setAttribute("role", "gridcell");
    tile.tabIndex = -1;
    tile.dataset.url = libraryUrl(hit, true);
    this.waiting.add(tile);
    // Not begun anew by each step of scrolling, else nothing would load on the way.
    this.loading ??= setTimeout(() => this.loadNow(), LOAD_MS);
    return tile;
  }

  private loadNow(): void {
    clearTimeout(this.loading);
    this.loading = undefined;
    for (const tile of this.waiting) load(tile);
    this.waiting.clear();
  }

  /** Files that were missing may be there by now. */
  private tryAgain(): void {
    for (const tile of this.tiles.values()) if (tile.dataset.missing) load(tile);
  }

  /** One photo at a time can be reached with Tab: the current one, or the first in sight while that one is not there. */
  private markStop(): void {
    const at = this.tile(this.current) ? this.current : this.rows[visible(this.rows, this.el.scrollTop, 1).from]?.first;
    for (const tile of this.tiles.values()) {
      const index = Number(tile.dataset.at) === at ? 0 : -1;
      if (tile.tabIndex !== index) tile.tabIndex = index;
    }
  }

  private tile(at: number): HTMLElement | undefined {
    const hit = this.hits[at];
    return hit && this.tiles.get(keyOf(hit));
  }

  private placeOfTile(target: EventTarget | null): number | null {
    const tile = target instanceof Element ? target.closest<HTMLElement>(".library-tile") : null;
    return tile === null ? null : Number(tile.dataset.at);
  }
}

/** Shows the picture once it is there, and a quiet sign if there is none. */
function load(tile: HTMLElement): void {
  const picture = make("img");
  picture.alt = "";
  picture.decoding = "async";
  picture.draggable = false;
  const missing = tile.dataset.missing !== undefined;
  picture.addEventListener("load", () => {
    delete tile.dataset.missing;
    if (missing) tile.replaceChildren(picture);
  });
  picture.addEventListener("error", () => {
    // Taken out of the document meanwhile.
    if (!picture.hasAttribute("src") || missing) return;
    tile.dataset.missing = "1";
    tile.innerHTML = PHOTO_MISSING;
  });
  picture.src = tile.dataset.url!;
  // Of a second try nothing is seen until it is there.
  if (!missing) tile.replaceChildren(picture);
}
