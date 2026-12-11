/**
 * The subpage "Packliste" of a saved route in "Planen": sports, length and
 * modules to choose, the list by category with its boxes, the weight and how
 * much is packed. The page computes nothing and keeps no copy that it updates:
 * every click calls one write of the core, and its answer, the whole new list,
 * is drawn. The writes run one after another (`Steps`); only the answer of the
 * last one asked is drawn.
 */
import { isCommandError, packList, type ListItem, type PackList, type PackListView, type TourLength } from "./api";
import { weight } from "./format";
import { check, make } from "./gear-form";
import { missingShown, stepFailure, Steps } from "./gear-logic";
import { t } from "./i18n";
import { PHOTO_ICONS } from "./icons";
import { focusAfter, idsIn, PackAddPanel, PackRemoved, type PackItemsHost } from "./pack-list-items";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

const LENGTHS: TourLength[] = ["day", "multi_day", "multi_day_tent"];
/** At most this many names of gear without a weight before "und n weitere". */
const MISSING_NAMES = 3;

/**
 * A write that failed, told apart from a failed read: only after a write is the
 * list read again. `shown`: the caller showed the error at its field.
 */
class WriteFailed {
  constructor(
    readonly error: unknown,
    readonly shown: boolean,
  ) {}
}

export class PackListPage {
  /** The route whose list is open; `null` before the first and after a reset. */
  private route: string | null = null;
  /** The steps of the open route; a new route gets new ones, so nothing of the last one is drawn. */
  private steps: Steps<PackListView>;
  /** The last answer drawn: "ohne: …" draws its names again from it after a click. */
  private shown: PackListView | null = null;
  /** "ohne: …" shows all names after a click, until another route opens. */
  private missingOpen = false;
  private active = false;
  private readonly addPanel: PackAddPanel;
  private readonly removed: PackRemoved;
  /** Answers the questions in place of the dialog (self-tests). */
  autoConfirm: ((question: string) => boolean) | null = null;

  constructor(
    private readonly deps: {
      showError(e: unknown): void;
      confirm(text: string): Promise<boolean>;
      /** Back to "Planen". */
      leave(): void;
      /** To the area "Ausrüstung". */
      openGear(): void;
    },
  ) {
    this.steps = this.newSteps();
    $("pack-to-gear").addEventListener("click", () => this.deps.openGear());
    const host: PackItemsHost = {
      showError: (e) => this.deps.showError(e),
      add: (gear, count, inputError) => this.write((route) => packList.addItem(route, gear, count), inputError),
      restore: (gear) => this.write((route) => packList.restoreItem(route, gear)),
    };
    this.addPanel = new PackAddPanel(host);
    this.removed = new PackRemoved(host);
    $("pack-reset").addEventListener("click", () => void this.resetChecks());
    $("pack-delete").addEventListener("click", () => void this.deleteList());
  }

  /** Reads the list of `route` and draws it; `name` stands in the head until the answer comes. `main.ts` shows the subpage. */
  open(route: string, name: string): Promise<void> {
    if (route !== this.route) {
      this.route = route;
      this.steps = this.newSteps();
      this.missingOpen = false;
      this.clear();
      $("pack-route").textContent = name;
    } else this.addPanel.refresh();
    return this.steps.run(() => packList.get(route));
  }

  /** Reads the list again when the subpage comes into sight again. */
  setActive(active: boolean): void {
    const comes = active && !this.active;
    this.active = active;
    if (comes) this.reread();
  }

  /**
   * A round took gear, modules or lists: reads the list again if it is in
   * sight, as when it comes into sight. What is ticked, typed or open stays.
   */
  synced(): void {
    if (this.active) this.reread();
  }

  /** A round took these routes: the open one may have other sports now, or be gone (back to "Planen"). */
  routesSynced(routes: string[]): void {
    if (this.route !== null && routes.includes(this.route)) this.synced();
  }

  /** Reads the list after the steps asked before; an open panel "Gegenstand hinzufügen" reads its gear again. */
  private reread(): void {
    const route = this.route;
    if (route === null) return;
    void this.steps.run(() => packList.get(route));
    // The gear may have changed in "Ausrüstung" or on another device meanwhile.
    this.addPanel.refresh();
  }

  /** Whose routes are shown changed: empties the page and goes back to "Planen". */
  reset(): void {
    this.route = null;
    this.steps = this.newSteps();
    this.clear();
    this.deps.leave();
  }

  private newSteps(): Steps<PackListView> {
    const steps: Steps<PackListView> = new Steps(
      (view) => {
        if (steps === this.steps && view.route_id === this.route) this.draw(view);
      },
      (e) => {
        if (steps === this.steps) this.failed(e);
      },
    );
    return steps;
  }

  /**
   * One write of the core for a click; its answer is drawn. Resolves with
   * whether the core took it. `own` shows an error at its field and says so;
   * such an error does not go to the message line.
   */
  private async write(
    call: (route: string) => Promise<PackListView>,
    own: (e: unknown) => boolean = () => false,
  ): Promise<boolean> {
    const route = this.route;
    if (route === null) return false;
    let done = false;
    await this.steps.run(async () => {
      try {
        const view = await call(route);
        done = true;
        return view;
      } catch (e) {
        throw new WriteFailed(e, own(e));
      }
    });
    return done;
  }

  private ask(question: string): Promise<boolean> {
    return this.autoConfirm ? Promise.resolve(this.autoConfirm(question)) : this.deps.confirm(question);
  }

  /** "Haken zurücksetzen": asks with the number of boxes ticked now, then takes them all off. */
  private async resetChecks(): Promise<void> {
    const route = this.route;
    const packed = this.shown?.list.packed ?? 0;
    if (route === null || packed === 0) return;
    if (!(await this.ask(t("pack.reset.ask", { n: packed })))) return;
    if (this.route === route) void this.write((r) => packList.resetChecks(r));
  }

  /** "Packliste entfernen": the route stays; the page then shows the list without anything chosen. */
  private async deleteList(): Promise<void> {
    const route = this.route;
    if (route === null) return;
    const name = $("pack-route").textContent ?? "";
    if (!(await this.ask(t("pack.delete.ask", { name })))) return;
    if (this.route === route) void this.write((r) => packList.deleteList(r));
  }

  private failed(raw: unknown): void {
    const write = raw instanceof WriteFailed;
    const e = write ? raw.error : raw;
    const what = stepFailure(isCommandError(e) ? e.code : null, write, write && raw.shown);
    if (what === "leave") {
      this.deps.leave();
      return;
    }
    if (what === "unreadable" && isCommandError(e)) {
      $("pack-intro").hidden = true;
      $("pack-body").hidden = true;
      const line = $("pack-unreadable");
      line.textContent = t("error.pack_list_unreadable");
      line.hidden = false;
      // The list can still be removed, so the route gets a fresh one.
      $("pack-delete").hidden = false;
      return;
    }
    if (what !== "reread") this.deps.showError(e);
    // A write that found no gear: the panel may offer gear that is gone.
    if (write && isCommandError(e) && e.code === "not_found") this.addPanel.refresh();
    // The answer of an earlier write may have been dropped for this one, or the
    // write found no gear or no route: read what the core has now, once; a
    // failing read is not followed by another, and a gone route then leaves.
    const route = this.route;
    if (what !== "message" && route !== null) void this.steps.run(() => packList.get(route));
  }

  private clear(): void {
    this.shown = null;
    $("pack-route").textContent = "";
    $("pack-unreadable").hidden = true;
    $("pack-intro").hidden = true;
    $("pack-body").hidden = true;
    $("pack-delete").hidden = true;
    for (const id of ["pack-sports", "pack-length", "pack-modules", "pack-items"]) $(id).replaceChildren();
    this.addPanel.close();
    this.removed.reset();
  }

  /**
   * Draws `view` in place of what is shown. The element that has the focus is
   * found again by its id and focused, and the sidebar keeps its scroll position.
   */
  private draw(view: PackListView): void {
    this.shown = view;
    const active = document.activeElement;
    const focused = active instanceof HTMLElement && $("view-plan-pack").contains(active) ? active.id : "";
    const sidebar = $("sidebar");
    const scroll = sidebar.scrollTop;

    $("pack-route").textContent = view.route_name;
    $("pack-unreadable").hidden = true;
    $("pack-intro").hidden = view.has_modules;
    $("pack-body").hidden = !view.has_modules;
    $("pack-delete").hidden = !view.exists;
    if (view.has_modules) {
      const list = view.list;
      this.drawChoices(list);
      this.drawSums(list);
      const empty = list.total === 0;
      $("pack-empty").hidden = !empty;
      $("pack-summary").hidden = empty;
      this.drawItems(list);
      $<HTMLButtonElement>("pack-reset").disabled = list.packed === 0;
      this.removed.show(list);
      this.addPanel.show(view);
    }

    sidebar.scrollTop = scroll;
    if (focused) {
      const again = document.getElementById(focused);
      if (again && again !== document.activeElement) again.focus({ preventScroll: true });
    }
  }

  private drawChoices(list: PackList): void {
    $("pack-sports").replaceChildren(
      ...list.sports.map((state) => {
        const { box, input } = check(`pack-sport-${state.sport}`, t(`gear.sport.${state.sport}`));
        input.checked = state.on;
        if (state.from_route) input.dataset.route = "";
        input.addEventListener("change", () => {
          const on = input.checked;
          void this.write((route) => packList.setSport(route, state.sport, on));
        });
        return box;
      }),
    );
    $("pack-length").replaceChildren(
      ...LENGTHS.map((length) => {
        const box = make("label", "check");
        const input = make("input");
        input.type = "radio";
        input.name = "pack-length";
        input.id = `pack-length-${length}`;
        input.value = length;
        input.checked = list.length === length;
        input.addEventListener("change", () => {
          if (input.checked) void this.write((route) => packList.setLength(route, length));
        });
        box.append(input, make("span", "", t(`pack.length.${length}`)));
        return box;
      }),
    );
    $("pack-modules").replaceChildren(
      ...list.modules.map((module) => {
        const { box, input } = check(`pack-module-${module.id}`, module.name);
        input.dataset.module = module.id;
        if (module.automatic) input.dataset.automatic = "";
        input.checked = module.on;
        input.addEventListener("change", () => {
          const on = input.checked;
          void this.write((route) => packList.setModule(route, module.id, on));
        });
        return box;
      }),
    );
  }

  /** "Rucksack 7,4 kg · gesamt 9,1 kg" (one value if both are the same), "ohne: …" and "3 von 28 gepackt". */
  private drawSums(list: PackList): void {
    const { pack_g, total_g, missing } = list.weight;
    $("pack-weight").textContent =
      pack_g === total_g
        ? weight(total_g)
        : `${t("pack.weight.pack", { value: weight(pack_g) })} · ${t("pack.weight.total", { value: weight(total_g) })}`;
    const sums = $("pack-sums");
    sums.replaceChildren($("pack-weight"));
    if (missing.length > 0) {
      const { names, more } = missingShown(missing, this.missingOpen ? missing.length : MISSING_NAMES);
      const text = t("pack.missing", { names: names.join(", ") }) + (more > 0 ? t("pack.missing.more", { n: more }) : "");
      let shown: HTMLElement;
      if (more > 0) {
        const button = make("button", "pack-missing", text);
        button.type = "button";
        button.addEventListener("click", () => {
          this.missingOpen = true;
          if (this.shown) this.drawSums(this.shown.list);
          $("pack-missing").focus({ preventScroll: true });
        });
        shown = button;
      } else {
        shown = make("span", "pack-missing", text);
        // Keeps the focus after the click that showed all names.
        shown.tabIndex = -1;
      }
      shown.id = "pack-missing";
      sums.append(make("span", "pack-sep", " · "), shown);
    }
    $("pack-progress").textContent = t("pack.progress", { packed: list.packed, total: list.total });
  }

  private drawItems(list: PackList): void {
    // Categories and rows in the order of the core.
    const groups = list.groups.flatMap(({ category, items }) => {
      const rows = make("ul", "zg-list");
      rows.append(...items.map((item) => this.row(item)));
      return [make("h2", "zg-group-title", t(`gear.category.${category}`)), rows];
    });
    $("pack-items").replaceChildren(...groups);
  }

  private row(item: ListItem): HTMLLIElement {
    const row = make("li", "zg-list-row pack-item");
    row.dataset.item = item.id;
    const head = make("label", "pack-item-head");
    const input = make("input");
    input.type = "checkbox";
    input.id = `pack-item-${item.id}`;
    input.checked = item.checked;
    input.addEventListener("change", () => {
      const checked = input.checked;
      void this.write((route) => packList.setChecked(route, item.id, checked));
    });
    const text = make("span", "zg-list-text");
    text.append(make("span", "zg-list-title", item.count > 1 ? `${item.count} × ${item.name}` : item.name));
    const sources = item.by_hand ? [...item.sources, t("pack.by_hand")] : item.sources;
    if (sources.length > 0) text.append(make("span", "zg-list-facts", sources.join(", ")));
    const grams = item.weight_g === null ? t("gear.weight.none") : weight(item.weight_g * item.count);
    head.append(input, text, make("span", "zg-list-value", grams));
    // No question: the struck gear can be brought back below the list.
    const remove = make("button", "icon pack-remove");
    remove.type = "button";
    remove.id = `pack-remove-${item.id}`;
    remove.dataset.remove = item.id;
    remove.setAttribute("aria-label", t("pack.remove"));
    remove.title = t("pack.remove");
    remove.innerHTML = PHOTO_ICONS.close;
    remove.addEventListener("click", () => {
      const order = idsIn($("pack-items"), "remove");
      void this.write((route) => packList.removeItem(route, item.id)).then((done) => {
        if (done) focusAfter(remove.id, order, () => $("pack-add"));
      });
    });
    row.append(head, remove);
    return row;
  }
}
