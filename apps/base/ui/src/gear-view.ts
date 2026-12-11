/**
 * The page "Ausrüstung": the tabs "Gegenstände" and "Module". The page keeps no
 * copy of its own that it updates: after every save and delete it reads the
 * overview of the core again and draws both tabs from it.
 */
import { pack } from "./api";
import { GearItems, type GearHost } from "./gear-items";
import { GearModules } from "./gear-modules";

type Tab = "items" | "modules";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

export class GearView {
  private tab: Tab = "items";
  /** Counts the loads: only the answer of the newest one is drawn. */
  private loads = 0;
  private readonly items: GearItems;
  private readonly modules: GearModules;
  /** Answers the questions before deleting in place of the dialog (self-tests). */
  autoConfirm: ((question: string) => boolean) | null = null;

  constructor(private readonly deps: { showError(error: unknown): void; confirm(text: string): Promise<boolean> }) {
    const host: GearHost = {
      showError: (e) => this.deps.showError(e),
      confirm: (text) => (this.autoConfirm ? Promise.resolve(this.autoConfirm(text)) : this.deps.confirm(text)),
      refresh: () => this.refresh(),
    };
    this.items = new GearItems(host);
    this.modules = new GearModules(host);
    for (const button of $("gear-tabs").querySelectorAll<HTMLButtonElement>("button[data-tab]")) {
      button.addEventListener("click", () => this.choose(button.dataset.tab as Tab));
    }
    this.choose(this.tab);
  }

  /** Loads when it comes into sight. */
  setActive(active: boolean): void {
    if (active) void this.refresh();
  }

  /** Reads the overview and draws both tabs. */
  async refresh(): Promise<void> {
    const number = ++this.loads;
    try {
      const overview = await pack.overview();
      if (number !== this.loads) return;
      this.items.render(overview.gear);
      this.modules.render(overview);
    } catch (e) {
      if (number !== this.loads) return;
      // Nothing under the error: it may be of the last account.
      this.items.clear();
      this.modules.clear();
      this.deps.showError(e);
    }
  }

  /** Whose gear is shown changed: empties both tabs, closes an open form, back to "Gegenstände". Call it before `refresh`. */
  reset(): void {
    this.loads++;
    this.items.clear();
    this.modules.clear();
    this.choose("items");
  }

  private choose(tab: Tab): void {
    this.tab = tab;
    for (const button of $("gear-tabs").querySelectorAll<HTMLButtonElement>("button[data-tab]")) {
      button.setAttribute("aria-selected", String(button.dataset.tab === tab));
    }
    $("gear-items").hidden = tab !== "items";
    $("gear-modules").hidden = tab !== "modules";
  }
}
