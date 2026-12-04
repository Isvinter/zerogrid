/** The sections of Base behind the icon rail; shows one at a time and remembers the last. */
import { ICONS } from "./icons";
import { t } from "./i18n";

export type ViewName = "plan" | "tours" | "maps" | "settings";
export const VIEWS: ViewName[] = ["plan", "tours", "maps", "settings"];
/** The sections of the rail, and "Konto", which the user's menu opens. */
export type Section = ViewName | "account";
const SECTIONS: Section[] = [...VIEWS, "account"];

const VIEW_KEY = "zerogrid.base.view";

/** The section to open on start; anything unknown (say, from a later version) opens "plan". */
export function initialView(saved: string | null): ViewName {
  return VIEWS.find((view) => view === saved) ?? "plan";
}

export class Shell {
  private active: Section = "plan";

  constructor(private readonly onChange: (view: Section) => void) {
    for (const view of VIEWS) {
      const button = this.button(view);
      button.innerHTML = ICONS[view];
      button.title = t(`nav.${view}`);
      button.setAttribute("aria-label", t(`nav.${view}`));
      button.addEventListener("click", () => this.show(view));
    }
  }

  /** The section saved from the last session. */
  static saved(): ViewName {
    return initialView(localStorage.getItem(VIEW_KEY));
  }

  /** "Konto" is not remembered: it belongs to whoever is signed in. */
  show(view: Section): void {
    this.active = view;
    if (view !== "account") localStorage.setItem(VIEW_KEY, view);
    for (const other of SECTIONS) {
      (document.getElementById(`view-${other}`) as HTMLElement).hidden = other !== view;
    }
    for (const other of VIEWS) this.button(other).setAttribute("aria-pressed", String(other === view));
    (document.getElementById("view-title") as HTMLElement).textContent =
      view === "account" ? t("account.title") : t(`nav.${view}`);
    this.onChange(view);
  }

  current(): Section {
    return this.active;
  }

  /** A dot on the section's button, e.g. while a recording runs out of sight. */
  setBadge(view: ViewName, on: boolean): void {
    this.button(view).classList.toggle("badge", on);
  }

  private button(view: ViewName): HTMLButtonElement {
    return document.getElementById(`rail-${view}`) as HTMLButtonElement;
  }
}
