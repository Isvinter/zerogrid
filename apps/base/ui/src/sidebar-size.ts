/** The width of the sidebar: dragged at its right edge, remembered, and kept within the window. */

import { t } from "./i18n";
import { clampSidebar, parseSidebar, SIDEBAR_DEFAULT, SIDEBAR_MIN } from "./ui-logic";

/** Where the width the user wants for the sidebar is kept, in pixels. */
export const SIDEBAR_WIDTH_KEY = "zerogrid.base.sidebar-width";

/** How far one arrow key moves the edge. */
const KEY_STEP = 16;

/**
 * Sizes the sidebar from the wanted width. The window may be too narrow for
 * it; then it is shown narrower, but the wish is kept for a wider window.
 */
export class SidebarSize {
  private wanted = parseSidebar(localStorage.getItem(SIDEBAR_WIDTH_KEY));
  /** The wish when dragging started; `null` while not dragging. */
  private dragFrom: number | null = null;
  /** How far right of the sidebar's edge the grip was pressed, so that the edge does not jump at the first move. */
  private grabOffset = 0;

  constructor(
    private readonly sidebar: HTMLElement,
    private readonly grip: HTMLElement,
    private readonly onResize: () => void,
  ) {
    grip.setAttribute("aria-label", t("sidebar.resize"));
    grip.title = t("sidebar.resize.hint");
    grip.addEventListener("mousedown", (e) => this.start(e));
    grip.addEventListener("dblclick", () => this.set(SIDEBAR_DEFAULT));
    grip.addEventListener("keydown", (e) => this.key(e));
    window.addEventListener("resize", () => this.apply());
    this.apply();
  }

  private apply(): void {
    const width = clampSidebar(this.wanted, innerWidth);
    // What a screen reader says of the separator: the width and its limits in this window.
    this.grip.setAttribute("aria-valuemin", String(SIDEBAR_MIN));
    this.grip.setAttribute("aria-valuemax", String(clampSidebar(Number.MAX_SAFE_INTEGER, innerWidth)));
    this.grip.setAttribute("aria-valuenow", String(width));
    if (this.sidebar.style.width === `${width}px`) return;
    this.sidebar.style.width = `${width}px`;
    this.onResize();
  }

  /** Takes a new wish, shows it and saves it. */
  private set(wanted: number): void {
    this.wanted = clampSidebar(wanted, innerWidth);
    localStorage.setItem(SIDEBAR_WIDTH_KEY, String(this.wanted));
    this.apply();
  }

  private key(e: KeyboardEvent): void {
    const shown = this.sidebar.getBoundingClientRect().width;
    if (e.key === "ArrowLeft") this.set(shown - KEY_STEP);
    else if (e.key === "ArrowRight") this.set(shown + KEY_STEP);
    else if (e.key === "Home") this.set(SIDEBAR_DEFAULT);
    else return;
    e.preventDefault();
  }

  private start(e: MouseEvent): void {
    if (e.button !== 0) return;
    e.preventDefault();
    this.stop();
    this.dragFrom = this.wanted;
    this.grabOffset = e.clientX - this.sidebar.getBoundingClientRect().right;
    // Nothing is selected and the map does not see the mouse meanwhile, see style.css.
    document.body.classList.add("resizing");
    window.addEventListener("mousemove", this.move);
    window.addEventListener("mouseup", this.release);
    // Alt-Tab with the button held: the page never hears the release.
    window.addEventListener("blur", this.stop);
  }

  private readonly stop = (): void => {
    if (this.dragFrom === null) return;
    const from = this.dragFrom;
    this.dragFrom = null;
    window.removeEventListener("mousemove", this.move);
    window.removeEventListener("mouseup", this.release);
    window.removeEventListener("blur", this.stop);
    document.body.classList.remove("resizing");
    // A click without a move keeps a wish the window is too narrow for.
    if (this.wanted !== from) localStorage.setItem(SIDEBAR_WIDTH_KEY, String(this.wanted));
  };

  private readonly move = (e: MouseEvent): void => {
    // The button was released where the page could not see it.
    if ((e.buttons & 1) === 0) {
      this.stop();
      return;
    }
    this.wanted = clampSidebar(
      e.clientX - this.sidebar.getBoundingClientRect().left - this.grabOffset,
      innerWidth,
    );
    this.apply();
  };

  private readonly release = (e: MouseEvent): void => {
    if (e.button === 0) this.stop();
  };
}
