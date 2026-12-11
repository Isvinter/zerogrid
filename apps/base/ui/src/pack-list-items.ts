/**
 * Below the list of the subpage "Packliste": the panel "Gegenstand hinzufügen"
 * (the gear of the account that the list does not show yet, or a new item)
 * and the struck gear to bring back. Both draw from the answer the page drew
 * last; every change goes to the page, which runs it as one step of the core.
 */
import { pack, type GearCategory, type GearInput, type GearView, type PackList, type PackListView } from "./api";
import { weight } from "./format";
import { button, field, FormError, make, textInput } from "./gear-form";
import { gearForm } from "./gear-items";
import { byCategory, GEAR_CATEGORIES, packErrorKey, parseWhole } from "./gear-logic";
import { t, type MessageKey } from "./i18n";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** What the panel and the struck gear need from the page. */
export interface PackItemsHost {
  showError(e: unknown): void;
  /**
   * Adds `gear` `count` times to the open list; resolves with whether the core
   * took it. `inputError` shows an input error of the core at the field and
   * says whether it did; such an error does not go to the message line.
   */
  add(gear: string, count: number, inputError: (e: unknown) => boolean): Promise<boolean>;
  /** Brings the struck `gear` back into the open list; resolves with whether the core took it. */
  restore(gear: string): Promise<boolean>;
}

/**
 * After a step for the button `clicked` (one of `order`, the ids of its kind in
 * the order shown at the click): if the redraw took the button away and the
 * focus with it, the focus goes to the next one still there, else the one
 * before, else to `fallback`.
 */
export function focusAfter(clicked: string, order: string[], fallback: () => HTMLElement | null): void {
  if (document.getElementById(clicked)) return;
  const active = document.activeElement;
  if (active !== null && active !== document.body) return;
  const at = order.indexOf(clicked);
  const candidates = [...order.slice(at + 1), ...order.slice(0, Math.max(at, 0)).reverse()];
  for (const id of candidates) {
    const el = document.getElementById(id);
    if (el) {
      el.focus({ preventScroll: true });
      return;
    }
  }
  fallback()?.focus({ preventScroll: true });
}

/** The ids of the buttons in `box` that carry `data-<key>`, in the order shown. */
export function idsIn(box: HTMLElement, key: string): string[] {
  return [...box.querySelectorAll<HTMLElement>(`[data-${key}]`)].map((el) => el.id);
}

/** The panel "Gegenstand hinzufügen" (`#pack-add-panel`), opened by `#pack-add`. */
export class PackAddPanel {
  private readonly panel = $("pack-add-panel");
  private readonly count: HTMLInputElement;
  private readonly countField: HTMLLabelElement;
  private readonly error = new FormError(make("p"));
  private readonly offer = make("div", "pack-add-gear");
  private readonly none = make("p", "gear-empty", t("pack.add.none"));
  private readonly newBox = make("div", "pack-add-new");
  private readonly newButton: HTMLButtonElement;
  /** The gear of the account; read when the panel opens and after a new item is saved. */
  private gear: GearView[] = [];
  /** Whether the gear has been read since the panel opened. */
  private loaded = false;
  /** The ids the list shows (all groups); struck gear is not among them and is offered again. */
  private inList = new Set<string>();
  /** Counts the closings: a new item saved after the panel closed is not added. */
  private closings = 0;
  /** Counts the reads of the gear: only the answer of the newest one is drawn. */
  private loads = 0;
  /** The category of the last new item, for the next new one; only for this session. */
  private lastCategory: GearCategory = GEAR_CATEGORIES[0];

  constructor(private readonly host: PackItemsHost) {
    this.count = textInput("pack-add-count", "gear-number gear-count");
    this.count.inputMode = "numeric";
    this.count.value = "1";
    this.countField = field(t("pack.add.count"), this.count);
    this.error.el.id = "pack-add-error";
    this.offer.id = "pack-add-gear";
    this.none.hidden = true;
    this.newButton = button("pack-add-new", t("pack.add.new"));
    const close = button("pack-add-close", t("pack.add.close"));
    const actions = make("div", "gear-actions");
    actions.append(this.newButton, close);
    this.panel.replaceChildren(this.countField, this.offer, this.none, this.newBox, actions);

    $("pack-add").addEventListener("click", () => this.open());
    close.addEventListener("click", () => {
      this.close();
      $("pack-add").focus({ preventScroll: true });
    });
    this.newButton.addEventListener("click", () => this.openNew());
  }

  /** Remembers what the list shows and, if the panel is open, offers the rest. */
  show(view: PackListView): void {
    this.inList = new Set(view.list.groups.flatMap((group) => group.items.map((item) => item.id)));
    if (!this.panel.hidden) this.drawOffer();
  }

  /** Reads the gear of the account again if the panel is open; count and an open new item stay. */
  refresh(): void {
    if (!this.panel.hidden) void this.load();
  }

  /** Closes the panel; a new item typed and not saved is dropped. */
  close(): void {
    this.closings++;
    this.loads++;
    this.panel.hidden = true;
    $("pack-add").setAttribute("aria-expanded", "false");
    this.newBox.replaceChildren();
    this.newButton.hidden = false;
    this.error.hide();
    this.offer.replaceChildren();
    this.none.hidden = true;
    this.gear = [];
    this.loaded = false;
  }

  private open(): void {
    if (!this.panel.hidden) {
      this.count.focus();
      return;
    }
    this.count.value = "1";
    this.panel.hidden = false;
    $("pack-add").setAttribute("aria-expanded", "true");
    this.drawOffer();
    void this.load();
    this.count.focus();
  }

  /** Reads the gear of the account and offers what the list does not show. */
  private async load(): Promise<void> {
    const load = ++this.loads;
    try {
      const overview = await pack.overview();
      if (load !== this.loads) return;
      this.gear = overview.gear;
      this.loaded = true;
      this.drawOffer();
    } catch (e) {
      if (load !== this.loads) return;
      this.close();
      this.host.showError(e);
    }
  }

  private drawOffer(): void {
    const offered = this.gear.filter((g) => !this.inList.has(g.id));
    this.none.hidden = !this.loaded || offered.length > 0;
    const groups = byCategory(offered).flatMap(({ category, gear }) => {
      const rows = make("ul", "zg-list");
      rows.append(...gear.map((g) => this.offerRow(g)));
      return [make("h3", "zg-group-title", t(`gear.category.${category}`)), rows];
    });
    // A button that has the focus keeps it, found again by its id.
    const active = document.activeElement;
    const focused = active instanceof HTMLElement && this.offer.contains(active) ? active.id : "";
    this.offer.replaceChildren(...groups);
    if (focused) document.getElementById(focused)?.focus({ preventScroll: true });
  }

  private offerRow(gear: GearView): HTMLLIElement {
    const row = make("li", "zg-list-row");
    const head = make("button", "zg-list-head");
    head.type = "button";
    head.id = `pack-add-${gear.id}`;
    head.dataset.add = gear.id;
    const text = make("span", "zg-list-text");
    text.append(make("span", "zg-list-title", gear.name));
    head.append(text, make("span", "zg-list-value", gear.weight_g === null ? t("gear.weight.none") : weight(gear.weight_g)));
    head.addEventListener("click", () => {
      const count = this.readCount();
      if (count === null) return;
      const order = idsIn(this.offer, "add");
      void this.add(gear.id, count).then((done) => {
        if (done) focusAfter(head.id, order, () => this.count);
      });
    });
    row.append(head);
    return row;
  }

  /** Adds through the page; a count the core refuses shows `error.pack_count` at the count field. */
  private add(gear: string, count: number): Promise<boolean> {
    return this.host.add(gear, count, (e) => {
      if (packErrorKey(e) !== "error.pack_count") return false;
      this.error.show("error.pack_count", this.countField, this.count);
      return true;
    });
  }

  /** The count typed, or `null` after showing `error.pack_count` at the field. */
  private readCount(): number | null {
    const count = parseWhole(this.count.value);
    if (count === null || count === "invalid") {
      this.error.show("error.pack_count", this.countField, this.count);
      return null;
    }
    this.error.hide();
    return count;
  }

  /** Shows the form "Gegenstand" for a new item in the panel. */
  private openNew(): void {
    const form = gearForm({
      ids: "pack-gear",
      gear: null,
      category: this.lastCategory,
      save: (input, inputError) => this.saveNew(input, inputError),
      cancel: () => {
        this.closeNew();
        this.newButton.focus({ preventScroll: true });
      },
    });
    this.newBox.replaceChildren(form);
    this.newButton.hidden = true;
    $<HTMLInputElement>("pack-gear-name").focus();
  }

  private closeNew(): void {
    this.newBox.replaceChildren();
    this.newButton.hidden = false;
  }

  /**
   * Creates the gear, then adds it with the count typed. An empty or invalid
   * count stops before the gear is created. If adding fails (also for a count
   * the core refuses, shown at the count field), the gear stays in the account
   * and is offered in the panel, which stays open.
   */
  private async saveNew(input: GearInput, inputError: (key: MessageKey) => void): Promise<void> {
    const count = this.readCount();
    if (count === null) return;
    const closings = this.closings;
    let id: string;
    try {
      id = await pack.addGear(input);
    } catch (e) {
      const key = packErrorKey(e);
      if (key) inputError(key);
      else this.host.showError(e);
      return;
    }
    // The panel closed meanwhile (another route, another account): the gear stays, nothing is added.
    if (closings !== this.closings) return;
    this.lastCategory = input.category;
    this.closeNew();
    void this.load();
    await this.add(id, count);
  }
}

/** `#pack-removed-toggle` and the struck gear in `#pack-removed`, each with "Zurückholen". */
export class PackRemoved {
  private readonly toggle = $<HTMLButtonElement>("pack-removed-toggle");
  private readonly list = $("pack-removed");
  /** Open until another route opens or nothing is struck any more. */
  private open = false;

  constructor(private readonly host: PackItemsHost) {
    this.toggle.addEventListener("click", () => {
      this.open = !this.open;
      this.apply();
    });
  }

  show(list: PackList): void {
    const removed = list.removed;
    if (removed.length === 0) this.open = false;
    this.toggle.hidden = removed.length === 0;
    this.toggle.textContent = t("pack.removed.show", { n: removed.length });
    this.list.replaceChildren(
      ...removed.map((item) => {
        const row = make("li", "zg-list-row pack-removed-row");
        const restore = make("button", "", t("pack.removed.restore"));
        restore.type = "button";
        restore.id = `pack-restore-${item.id}`;
        restore.dataset.restore = item.id;
        restore.addEventListener("click", () => {
          const order = idsIn(this.list, "restore");
          void this.host.restore(item.id).then((done) => {
            if (done) focusAfter(restore.id, order, () => (this.toggle.hidden ? null : this.toggle));
          });
        });
        row.append(make("span", "zg-list-title", item.name), restore);
        return row;
      }),
    );
    this.apply();
  }

  reset(): void {
    this.open = false;
    this.toggle.hidden = true;
    this.list.replaceChildren();
    this.apply();
  }

  private apply(): void {
    this.list.hidden = !this.open || this.toggle.hidden;
    this.toggle.setAttribute("aria-expanded", String(!this.list.hidden));
  }
}
