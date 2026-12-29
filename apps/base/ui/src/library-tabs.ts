/** The tabs "Alle Fotos" and "Personen": a click or the arrows choose one. For Tab they are one stop. */
import { tabAfter } from "./people-logic";

const TABS = ["all", "people"] as const;
export type LibraryTab = (typeof TABS)[number];

export class LibraryTabs {
  now: LibraryTab = "all";

  constructor(private readonly changed: () => void) {
    TABS.forEach((tab, i) => {
      const button = buttonOf(tab);
      button.addEventListener("click", () => this.show(tab));
      button.addEventListener("keydown", (e) => {
        const next = e.altKey || e.ctrlKey || e.metaKey || e.shiftKey ? null : tabAfter(e.key, i, TABS.length);
        if (next === null) return;
        e.preventDefault();
        this.show(TABS[next]!);
        buttonOf(TABS[next]!).focus({ preventScroll: true });
      });
    });
    this.draw();
  }

  show(tab: LibraryTab): void {
    this.now = tab;
    this.draw();
    this.changed();
  }

  private draw(): void {
    for (const tab of TABS) {
      const button = buttonOf(tab);
      button.setAttribute("aria-selected", String(tab === this.now));
      button.tabIndex = tab === this.now ? 0 : -1;
    }
  }
}

const buttonOf = (tab: LibraryTab): HTMLElement => document.getElementById(`library-tab-${tab}`)!;
