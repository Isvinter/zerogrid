/**
 * The tab "Gegenstände" of "Ausrüstung": the gear by category, and the form
 * that opens in place of a row (or above the list for a new item). The core
 * checks every input; the page only reads typed numbers (`parseGrams`) and
 * shows the core's input errors under the field they are about.
 */
import { pack, type GearCategory, type GearInput, type GearView } from "./api";
import { weight } from "./format";
import { byCategory, GEAR_CATEGORIES, packErrorKey, parseGrams } from "./gear-logic";
import { t, type MessageKey } from "./i18n";

/** What a tab of "Ausrüstung" needs from the page. */
export interface GearHost {
  showError(e: unknown): void;
  confirm(text: string): Promise<boolean>;
  /** Reads the overview again and draws both tabs; after every save and delete. */
  refresh(): Promise<void>;
}

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** An element with a class and, if given, a text. */
export function make<K extends keyof HTMLElementTagNameMap>(tag: K, className = "", text?: string): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  if (className) el.className = className;
  if (text !== undefined) el.textContent = text;
  return el;
}

/** A labelled field: the label above, the control (and what stands beside it) below. */
export function field(label: string, ...controls: HTMLElement[]): HTMLLabelElement {
  const box = make("label", "gear-field");
  box.append(make("span", "gear-field-label", label));
  if (controls.length === 1) box.append(controls[0]);
  else {
    const line = make("span", "gear-field-line");
    line.append(...controls);
    box.append(line);
  }
  return box;
}

/** A checkbox with its text after it. */
export function check(id: string, text: string): { box: HTMLLabelElement; input: HTMLInputElement } {
  const box = make("label", "check");
  const input = make("input");
  input.type = "checkbox";
  input.id = id;
  box.append(input, make("span", "", text));
  return { box, input };
}

/** A text field; `id` may be empty for fields found by a data attribute. */
export function textInput(id: string, className = ""): HTMLInputElement {
  const input = make("input", className);
  input.type = "text";
  if (id) input.id = id;
  input.autocomplete = "off";
  input.spellcheck = false;
  return input;
}

export function button(
  id: string,
  text: string,
  kind: "" | "primary" | "danger" = "",
  type: "button" | "submit" = "button",
): HTMLButtonElement {
  const b = make("button", kind, text);
  b.type = type;
  b.id = id;
  return b;
}

/**
 * The error line of a form: placed right under the field it is about, which
 * is marked invalid; `hide` takes both back.
 */
export class FormError {
  private marked: HTMLElement | null = null;

  constructor(readonly el: HTMLElement) {
    el.className = "zg-form-error";
    el.setAttribute("role", "alert");
    el.hidden = true;
  }

  /** Shows `key` under `after` and marks `invalid` (default: `after`). */
  show(key: MessageKey, after: HTMLElement, invalid: HTMLElement | null = after): void {
    this.hide();
    this.el.textContent = t(key);
    this.el.hidden = false;
    after.after(this.el);
    if (invalid) {
      invalid.setAttribute("aria-invalid", "true");
      this.marked = invalid;
    }
  }

  hide(): void {
    this.el.hidden = true;
    this.el.textContent = "";
    this.marked?.removeAttribute("aria-invalid");
    this.marked = null;
  }
}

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

  constructor(private readonly host: GearHost) {
    $("gear-add").addEventListener("click", () => this.openForm(null));
  }

  /** Draws the list of `gear`; an open form stays with what was typed, if its item is still there. */
  render(gear: GearView[]): void {
    this.gear = gear;
    if (this.open?.id != null && !this.gear.some((g) => g.id === this.open?.id)) this.open = null;
    $("gear-empty").hidden = this.gear.length > 0 || this.open !== null;
    $("gear-new").replaceChildren(...(this.open?.id === null ? [this.open.form] : []));
    const groups = byCategory(this.gear).flatMap(({ category, gear }) => {
      const list = make("ul", "zg-list");
      list.append(...gear.map((g) => this.row(g)));
      return [make("h2", "zg-group-title", t(`gear.category.${category}`)), list];
    });
    $("gear-list").replaceChildren(...groups);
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
    const form = make("form", "gear-form");
    form.id = "gear-form";
    form.noValidate = true;

    const name = textInput("gear-name");
    name.value = gear?.name ?? "";
    const category = make("select");
    category.id = "gear-category";
    for (const c of GEAR_CATEGORIES) {
      const option = make("option", "", t(`gear.category.${c}`));
      option.value = c;
      category.append(option);
    }
    category.value = gear?.category ?? this.lastCategory;
    const grams = textInput("gear-weight", "gear-number");
    grams.inputMode = "numeric";
    grams.value = gear?.weight_g == null ? "" : String(gear.weight_g);
    const worn = check("gear-worn", t("gear.form.worn"));
    worn.input.checked = gear?.worn ?? false;

    const nameField = field(t("gear.form.name"), name);
    const weightField = field(t("gear.form.weight"), grams, make("span", "gear-unit", t("gear.form.grams")));
    const error = new FormError(make("p"));
    error.el.id = "gear-form-error";

    const actions = make("div", "gear-actions");
    const save = button("gear-save", t("gear.form.save"), "primary", "submit");
    const cancel = button("gear-cancel", t("gear.form.cancel"));
    actions.append(save, cancel);
    if (gear) {
      const remove = button("gear-delete", t("gear.form.delete"), "danger");
      remove.addEventListener("click", () => void this.remove(gear, remove));
      actions.append(remove);
    }
    cancel.addEventListener("click", () => this.close());
    form.addEventListener("keydown", (e) => {
      // Escape on a select closes its open list, not the form.
      if (e.key === "Escape" && !e.defaultPrevented && !(e.target instanceof HTMLSelectElement)) this.close();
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
      void this.save(gear?.id ?? null, input, (key) =>
        error.show(key, key === "error.pack_weight" ? weightField : nameField, key === "error.pack_weight" ? grams : name),
      ).finally(() => (save.disabled = false));
    });
    return form;
  }

  /** Saves; an input error of the core stays in the form, which stays open. */
  private async save(id: string | null, input: GearInput, inputError: (key: MessageKey) => void): Promise<void> {
    try {
      if (id === null) await pack.addGear(input);
      else await pack.updateGear(id, input);
    } catch (e) {
      const key = packErrorKey(e);
      if (key) inputError(key);
      else this.host.showError(e);
      return;
    }
    if (id === null) this.lastCategory = input.category;
    this.open = null;
    await this.host.refresh();
  }

  private async remove(gear: GearView, remove: HTMLButtonElement): Promise<void> {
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
      this.host.showError(e);
      return;
    }
    this.open = null;
    await this.host.refresh();
  }
}
