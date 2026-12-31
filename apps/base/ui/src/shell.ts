/** The areas of Base behind the icon rail and their subpages; shows one section at a time. */
import { ICONS, icon } from "./icons";
import { t } from "./i18n";

export type ViewName = "plan" | "tours" | "stats" | "creative" | "photos" | "gear" | "messages" | "maps" | "settings";
export const VIEWS: ViewName[] = ["plan", "tours", "stats", "creative", "photos", "gear", "messages", "maps", "settings"];
/** Base always opens with the tours (user's choice), whatever was open last. */
export const START_VIEW: ViewName = "tours";

/**
 * Every section of the sidebar and the area of the rail it belongs to. A
 * subpage is one more entry here, a `<div class="view" id="view-<section>">`
 * that starts with a `[data-back]` button, and its `title.<section>`.
 */
const PARENTS = {
  plan: "plan",
  tours: "tours",
  stats: "stats",
  creative: "creative",
  photos: "photos",
  gear: "gear",
  messages: "messages",
  maps: "maps",
  settings: "settings",
  account: "settings",
  connections: "settings",
  speech: "settings",
  advanced: "settings",
  about: "settings",
  body: "settings",
  "creative-models": "settings",
  folders: "settings",
  people: "settings",
  "maps-regions": "maps",
  "maps-build": "maps",
  "maps-airspace": "maps",
  "plan-pack": "plan",
  "creative-new": "creative",
  "creative-book": "creative",
  "creative-calendar-new": "creative",
  "creative-calendar": "creative",
  "creative-review-new": "creative",
  "creative-review": "creative",
} as const satisfies Record<string, ViewName>;

export type Section = keyof typeof PARENTS;
const SECTIONS = Object.keys(PARENTS) as Section[];

/** The area of the rail a section belongs to: the area itself, or the one a subpage lies under. */
export function parentOf(section: Section): ViewName {
  return PARENTS[section];
}

/** What leads back to an area with subpages. */
const BACK = {
  plan: "plan.back",
  creative: "creative.back",
  maps: "maps.back",
  settings: "settings.back",
} as const;

export class Shell {
  private active: Section = START_VIEW;

  constructor(
    private readonly onChange: (section: Section) => void,
    onAccount: () => void,
  ) {
    for (const view of VIEWS) {
      const button = this.button(view);
      button.innerHTML = `${ICONS[view]}<span class="rail-label"></span>`;
      this.label(button).textContent = t(`nav.${view}`);
      button.title = t(`nav.${view}`);
      button.setAttribute("aria-label", t(`nav.${view}`));
      button.addEventListener("click", () => this.show(view));
    }
    // "Einstellungen", "Ausrüstung" and "Nachrichten" in full where they fit under their icon, else shortened.
    for (const view of ["settings", "gear", "messages"] as const) {
      const label = this.label(this.button(view));
      if (label.scrollWidth > label.clientWidth) label.textContent = t(`nav.${view}.short`);
    }
    const account = this.accountButton();
    account.innerHTML = `${icon("account", 20)}<span class="rail-label"></span>`;
    account.addEventListener("click", onAccount);
    for (const back of document.querySelectorAll<HTMLElement>("[data-back]")) {
      const parent = parentOf(back.closest(".view")!.id.slice("view-".length) as Section);
      if (parent in BACK) back.textContent = t(BACK[parent as keyof typeof BACK]);
      back.addEventListener("click", () => this.show(parent));
    }
  }

  /** In a subpage its area stays pressed in the rail; the account entry never is. */
  show(section: Section): void {
    this.active = section;
    for (const other of SECTIONS) {
      (document.getElementById(`view-${other}`) as HTMLElement).hidden = other !== section;
    }
    for (const view of VIEWS) {
      this.button(view).setAttribute("aria-pressed", String(view === parentOf(section)));
    }
    (document.getElementById("view-title") as HTMLElement).textContent = t(`title.${section}`);
    this.onChange(section);
  }

  current(): Section {
    return this.active;
  }

  /** A dot on the section's button, e.g. while a recording runs out of sight; `said` is added to its name. */
  setBadge(view: ViewName, on: boolean, said = ""): void {
    const button = this.button(view);
    button.classList.toggle("badge", on);
    const name = t(`nav.${view}`);
    button.setAttribute("aria-label", on && said !== "" ? `${name} (${said})` : name);
  }

  /**
   * The number of unread messages on the button of "Nachrichten"; nothing
   * for an empty `text`. The button's name says it too.
   */
  setCount(view: ViewName, text: string): void {
    const button = this.button(view);
    let badge = button.querySelector<HTMLElement>(".badge");
    if (badge === null) {
      badge = document.createElement("span");
      badge.className = "badge";
      badge.setAttribute("aria-hidden", "true");
      button.append(badge);
    }
    badge.textContent = text;
    badge.hidden = text === "";
    const name = t(`nav.${view}`);
    button.setAttribute("aria-label", text === "" ? name : `${name} (${text})`);
  }

  /** The account entry at the foot of the rail: who is signed in; `null` hides it. */
  setAccount(name: string | null): void {
    const account = this.accountButton();
    account.hidden = name === null;
    this.label(account).textContent = name ?? "";
    account.title = name === null ? "" : t("account.menu", { name });
    if (name === null) account.removeAttribute("aria-label");
    else account.setAttribute("aria-label", t("account.menu", { name }));
  }

  private button(view: ViewName): HTMLButtonElement {
    return document.getElementById(`rail-${view}`) as HTMLButtonElement;
  }

  private accountButton(): HTMLButtonElement {
    return document.getElementById("rail-account") as HTMLButtonElement;
  }

  private label(button: HTMLElement): HTMLElement {
    return button.querySelector(".rail-label") as HTMLElement;
  }
}
