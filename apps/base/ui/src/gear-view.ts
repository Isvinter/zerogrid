/**
 * The page "Ausrüstung": the tabs "Gegenstände" and "Module". The page keeps no
 * copy of its own that it updates: after every save and delete, and after a
 * round of the synchronisation took gear or modules, it reads the overview of
 * the core again and draws both tabs from it. An open form stays with what was
 * typed and keeps the focus.
 */
import { pack } from "./api";
import { GearItems, type GearHost } from "./gear-items";
import { GearModules } from "./gear-modules";

type Tab = "items" | "modules";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/**
 * Remembers the element that has the focus in `box`; the function returned
 * focuses it again after a redraw, with the cursor where it was. Drawing moves
 * an open form, which takes the focus from it, and draws the pick list of a
 * module anew: then the box of the same gear is focused, found by `data-pick`
 * or `data-count`.
 */
function keepFocus(box: HTMLElement): () => void {
  const active = document.activeElement;
  if (!(active instanceof HTMLElement) || !box.contains(active)) return () => {};
  const field = active instanceof HTMLInputElement || active instanceof HTMLTextAreaElement ? active : null;
  const start = field?.selectionStart ?? null;
  const end = field?.selectionEnd ?? null;
  const direction = field?.selectionDirection ?? undefined;
  const key = (["pick", "count"] as const).find((k) => active.dataset[k] !== undefined);
  const selector = active.id ? `#${CSS.escape(active.id)}` : key ? `[data-${key}="${CSS.escape(active.dataset[key]!)}"]` : null;
  return () => {
    const again = active.isConnected ? active : selector ? box.querySelector<HTMLElement>(selector) : null;
    if (again === null || again === document.activeElement) return;
    again.focus({ preventScroll: true });
    if (again === field && start !== null && end !== null) field.setSelectionRange(start, end, direction);
  };
}

export class GearView {
  private tab: Tab = "items";
  /** Counts the loads: only the answer of the newest one is drawn. */
  private loads = 0;
  private readonly items: GearItems;
  private readonly modules: GearModules;
  /** Answers the questions before deleting in place of the dialog (self-tests). */
  autoConfirm: ((question: string) => boolean) | null = null;

  constructor(
    private readonly deps: {
      showError(error: unknown): void;
      /** A notice in the message line. */
      showMessage(text: string): void;
      confirm(text: string): Promise<boolean>;
    },
  ) {
    const host: GearHost = {
      showError: (e) => this.deps.showError(e),
      showMessage: (text) => this.deps.showMessage(text),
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
      const refocus = keepFocus($("view-gear"));
      this.items.render(overview.gear);
      this.modules.render(overview);
      refocus();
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
