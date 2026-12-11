/**
 * The tab "Gegenstände" of "Ausrüstung": the gear by category, and the form
 * that opens in place of a row (or above the list for a new item). The core
 * checks every input; the page only reads typed numbers (`parseGrams`) and
 * shows the core's input errors under the field they are about.
 */
import { pack, type GearCategory, type GearInput, type GearView } from "./api";
import { weight } from "./format";
import { button, check, field, FormError, make, textInput } from "./gear-form";
import { byCategory, GEAR_CATEGORIES, packErrorKey, parseGrams } from "./gear-logic";
import { t, type MessageKey } from "./i18n";

/** What a tab of "Ausrüstung" needs from the page. */
export interface GearHost {
  showError(e: unknown): void;
  /** A notice in the message line. */
  showMessage(text: string): void;
  confirm(text: string): Promise<boolean>;
  /** Reads the overview again and draws both tabs; after every save and delete. */
  refresh(): Promise<void>;
}

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** "1 Modul" or "2 Modulen", or nothing. */
function moduleFact(count: number): string | null {
  if (count <= 0) return null;
  return count === 1 ? t("gear.fact.module") : t("gear.fact.modules", { count });
}

/** The open form: for a new item (`id` null) or for the item `id`. */
interface OpenForm {
  id: string | null;
  form: HTMLFormElement;
}

export class GearItems {
  private gear: GearView[] = [];
  private open: OpenForm | null = null;
  /** The category of the last new item, for the next new one; only for this session. */
  private lastCategory: GearCategory = GEAR_CATEGORIES[0];
  /** The form that closed because its item was deleted elsewhere: its save or delete under way says nothing more. */
  private closedElsewhere: HTMLFormElement | null = null;

  constructor(private readonly host: GearHost) {
    $("gear-add").addEventListener("click", () => this.openForm(null));
  }

  /**
   * Draws the list of `gear`; an open form stays with what was typed, if its
   * item is still there. If it is not (deleted on another device; one's own
   * delete closes the form before), the form closes with a notice and the
   * focus it had goes to "Gegenstand hinzufügen".
   */
  render(gear: GearView[]): void {
    this.gear = gear;
    let vanished: HTMLFormElement | null = null;
    if (this.open?.id != null && !this.gear.some((g) => g.id === this.open?.id)) {
      vanished = this.open.form;
      this.closedElsewhere = vanished;
      this.open = null;
    }
    const hadFocus = vanished !== null && vanished.contains(document.activeElement);
    $("gear-empty").hidden = this.gear.length > 0 || this.open !== null;
    $("gear-new").replaceChildren(...(this.open?.id === null ? [this.open.form] : []));
    const groups = byCategory(this.gear).flatMap(({ category, gear }) => {
      const list = make("ul", "zg-list");
      list.append(...gear.map((g) => this.row(g)));
      return [make("h2", "zg-group-title", t(`gear.category.${category}`)), list];
    });
    $("gear-list").replaceChildren(...groups);
    if (vanished) {
      this.host.showMessage(t("gear.deleted_elsewhere"));
      if (hadFocus) $("gear-add").focus({ preventScroll: true });
    }
  }

  /** Empties the list and closes the form (account switch). */
  clear(): void {
    this.gear = [];
    this.open = null;
    $("gear-empty").hidden = true;
    $("gear-new").replaceChildren();
    $("gear-list").replaceChildren();
  }

  private row(gear: GearView): HTMLLIElement {
    const item = make("li", "zg-list-row");
    item.dataset.gear = gear.id;
    if (this.open?.id === gear.id) {
      item.dataset.open = "";
      item.append(this.open.form);
      return item;
    }
    const head = make("button", "zg-list-head");
    head.type = "button";
    const text = make("span", "zg-list-text");
    text.append(make("span", "zg-list-title", gear.name));
    const facts = [gear.worn ? t("gear.fact.worn") : null, moduleFact(gear.modules)].filter((f) => f !== null);
    if (facts.length > 0) text.append(make("span", "zg-list-facts", facts.join(" · ")));
    head.append(text, make("span", "zg-list-value", gear.weight_g === null ? t("gear.weight.none") : weight(gear.weight_g)));
    head.addEventListener("click", () => this.openForm(gear.id));
    item.append(head);
    return item;
  }

  /** Opens the form of `id` (or for a new item) in place; another open form closes without saving. */
  private openForm(id: string | null): void {
    const gear = id === null ? null : (this.gear.find((g) => g.id === id) ?? null);
    if (id !== null && gear === null) return;
    this.open = { id, form: this.buildForm(gear) };
    this.render(this.gear);
    $<HTMLInputElement>("gear-name").focus();
  }

  private close(): void {
    this.open = null;
    this.render(this.gear);
  }

  private buildForm(gear: GearView | null): HTMLFormElement {
    const form: HTMLFormElement = gearForm({
      ids: "gear",
      gear,
      category: this.lastCategory,
      save: (input, inputError) => this.save(gear?.id ?? null, input, inputError, form),
      cancel: () => this.close(),
      remove: gear ? (remove) => void this.remove(gear, remove, form) : undefined,
    });
    return form;
  }

  /** Saves; an input error of the core stays in the form, which stays open. */
  private async save(
    id: string | null,
    input: GearInput,
    inputError: (key: MessageKey) => void,
    form: HTMLFormElement,
  ): Promise<void> {
    try {
      if (id === null) await pack.addGear(input);
      else await pack.updateGear(id, input);
    } catch (e) {
      // The form closed meanwhile with the notice that the item is gone.
      if (this.closedElsewhere === form) return;
      const key = packErrorKey(e);
      if (key) inputError(key);
      else this.host.showError(e);
      return;
    }
    if (id === null) this.lastCategory = input.category;
    this.open = null;
    await this.host.refresh();
  }

  private async remove(gear: GearView, remove: HTMLButtonElement, form: HTMLFormElement): Promise<void> {
    const modules =
      gear.modules === 1
        ? ` ${t("gear.delete.in_module")}`
        : gear.modules > 1
          ? ` ${t("gear.delete.in_modules", { count: gear.modules })}`
          : "";
    if (!(await this.host.confirm(t("gear.delete.confirm", { name: gear.name }) + modules))) return;
    remove.disabled = true;
    try {
      await pack.deleteGear(gear.id);
    } catch (e) {
      remove.disabled = false;
      if (this.closedElsewhere !== form) this.host.showError(e);
      return;
    }
    this.open = null;
    await this.host.refresh();
  }
}

/** What the form "Gegenstand" needs: where it saves, cancels and deletes. */
export interface GearFormOptions {
  /** The prefix of the ids: "gear" gives `gear-form`, `gear-name`, `gear-save`, … */
  ids: string;
  /** The item to change, or `null` for a new one. */
  gear: GearView | null;
  /** The category a new item starts with. */
  category: GearCategory;
  /** Saves `input`; an input error of the core goes to `inputError`, which shows it at its field. */
  save(input: GearInput, inputError: (key: MessageKey) => void): Promise<void>;
  cancel(): void;
  /** Deletes the item; with it the form has a button "Löschen". */
  remove?(button: HTMLButtonElement): void;
}

/** The form "Gegenstand": name, category, weight, "am Körper"; used by "Ausrüstung" and the packing list. */
export function gearForm(options: GearFormOptions): HTMLFormElement {
  const { ids, gear } = options;
  const form = make("form", "gear-form");
  form.id = `${ids}-form`;
  form.noValidate = true;

  const name = textInput(`${ids}-name`);
  name.value = gear?.name ?? "";
  const category = make("select");
  category.id = `${ids}-category`;
  for (const c of GEAR_CATEGORIES) {
    const option = make("option", "", t(`gear.category.${c}`));
    option.value = c;
    category.append(option);
  }
  category.value = gear?.category ?? options.category;
  const grams = textInput(`${ids}-weight`, "gear-number");
  grams.inputMode = "numeric";
  grams.value = gear?.weight_g == null ? "" : String(gear.weight_g);
  const worn = check(`${ids}-worn`, t("gear.form.worn"));
  worn.input.checked = gear?.worn ?? false;

  const nameField = field(t("gear.form.name"), name);
  const weightField = field(t("gear.form.weight"), grams, make("span", "gear-unit", t("gear.form.grams")));
  const error = new FormError(make("p"));
  error.el.id = `${ids}-form-error`;

  const actions = make("div", "gear-actions");
  const save = button(`${ids}-save`, t("gear.form.save"), "primary", "submit");
  const cancel = button(`${ids}-cancel`, t("gear.form.cancel"));
  actions.append(save, cancel);
  const removeGear = options.remove;
  if (removeGear) {
    const remove = button(`${ids}-delete`, t("gear.form.delete"), "danger");
    remove.addEventListener("click", () => removeGear(remove));
    actions.append(remove);
  }
  cancel.addEventListener("click", () => options.cancel());
  form.addEventListener("keydown", (e) => {
    // Escape on a select closes its open list, not the form.
    if (e.key === "Escape" && !e.defaultPrevented && !(e.target instanceof HTMLSelectElement)) options.cancel();
  });

  form.append(nameField, field(t("gear.form.category"), category), weightField, worn.box, error.el, actions);

  form.addEventListener("submit", (e) => {
    e.preventDefault();
    if (save.disabled) return;
    const weight_g = parseGrams(grams.value);
    if (weight_g === "invalid") {
      error.show("error.pack_weight", weightField, grams);
      return;
    }
    const input: GearInput = {
      name: name.value,
      category: category.value as GearCategory,
      weight_g,
      worn: worn.input.checked,
    };
    save.disabled = true;
    void options
      .save(input, (key) =>
        error.show(key, key === "error.pack_weight" ? weightField : nameField, key === "error.pack_weight" ? grams : name),
      )
      .finally(() => (save.disabled = false));
  });
  return form;
}
