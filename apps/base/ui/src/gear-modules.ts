/**
 * The tab "Module" of "Ausrüstung": the modules with their conditions, gear
 * count and weight as the core sums them, and the form that opens in place of a row
 * (or above the list for a new module). Counts and elevation are read with
 * `parseWhole`; every other check is the core's.
 */
import {
  pack,
  type Conditions,
  type DurationCondition,
  type GearView,
  type ModuleInput,
  type ModuleItem,
  type ModuleView,
  type PackOverview,
  type PackSport,
} from "./api";
import { weight } from "./format";
import { button, check, field, FormError, make, textInput } from "./gear-form";
import type { GearHost } from "./gear-items";
import { byCategory, conditionParts, missingShown, PACK_SPORTS, packErrorKey, parseWhole } from "./gear-logic";
import { t, type MessageKey } from "./i18n";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

const DURATIONS: DurationCondition[] = ["any", "multi_day", "tent"];
/** Shown under a module row at most this many names of gear without a weight. */
const MISSING_NAMES = 3;

/** The conditions of a module as one line: "MTB · Mehrtagestour · ab 2000 m". */
function conditionText(c: Conditions): string {
  return conditionParts(c)
    .map(({ key, value }) => t(key, value !== undefined ? { value } : undefined))
    .join(" · ");
}

/** "ohne: a, b, c und 2 weitere"; `null` if every piece has a weight. */
function missingText(missing: string[]): string | null {
  if (missing.length === 0) return null;
  const { names, more } = missingShown(missing, MISSING_NAMES);
  const joined = names.join(", ");
  return more > 0 ? t("gear.modules.missing_more", { names: joined, more }) : t("gear.modules.missing", { names: joined });
}

/** The open form: for a new module (`id` null) or for the module `id`. */
interface OpenForm {
  id: string | null;
  form: HTMLFormElement;
  /** The gear its pick list offers. */
  gear: GearView[];
  /** Offers `gear` instead, keeping what is ticked and typed; gear that is gone drops out. */
  showGear(gear: GearView[]): void;
}

/** A piece of gear in the pick list of the form, with its box and count. */
interface Pick {
  gear: GearView;
  box: HTMLInputElement;
  count: HTMLInputElement;
}

export class GearModules {
  private overview: PackOverview = { gear: [], modules: [] };
  private open: OpenForm | null = null;
  /** The form that closed because its module was deleted elsewhere: its save or delete under way says nothing more. */
  private closedElsewhere: HTMLFormElement | null = null;

  constructor(private readonly host: GearHost) {
    $("module-add").addEventListener("click", () => this.openForm(null));
  }

  /**
   * Draws the list; an open form stays with what was typed, if its module is
   * still there, and offers the gear as it is now (a new one also none). A
   * module deleted on another device (one's own delete closes the form
   * before) closes its form with a notice; the focus it had goes to "Modul
   * hinzufügen", or to the tab if that is locked.
   */
  render(overview: PackOverview): void {
    this.overview = overview;
    const { gear, modules } = overview;
    let vanished: HTMLFormElement | null = null;
    if (this.open?.id != null && !modules.some((m) => m.id === this.open?.id)) {
      vanished = this.open.form;
      this.closedElsewhere = vanished;
      this.open = null;
    }
    const hadFocus = vanished !== null && vanished.contains(document.activeElement);
    if (this.open && this.open.gear !== gear) this.open.showGear(gear);
    $<HTMLButtonElement>("module-add").disabled = gear.length === 0;
    $("module-need-gear").hidden = gear.length > 0;
    $("modules-empty").hidden = modules.length > 0 || this.open !== null;
    $("module-new").replaceChildren(...(this.open?.id === null ? [this.open.form] : []));
    $("module-list").replaceChildren(...modules.map((m) => this.row(m)));
    if (vanished) {
      this.host.showMessage(t("gear.module.deleted_elsewhere"));
      if (hadFocus) {
        const add = $<HTMLButtonElement>("module-add");
        (add.disabled ? document.querySelector<HTMLElement>('#gear-tabs [data-tab="modules"]') : add)?.focus({
          preventScroll: true,
        });
      }
    }
  }

  /** Empties the list and closes the form (account switch). */
  clear(): void {
    this.overview = { gear: [], modules: [] };
    this.open = null;
    $<HTMLButtonElement>("module-add").disabled = true;
    $("module-need-gear").hidden = true;
    $("modules-empty").hidden = true;
    $("module-new").replaceChildren();
    $("module-list").replaceChildren();
  }

  private row(module: ModuleView): HTMLLIElement {
    const item = make("li", "zg-list-row");
    item.dataset.module = module.id;
    if (this.open?.id === module.id) {
      item.dataset.open = "";
      item.append(this.open.form);
      return item;
    }
    const head = make("button", "zg-list-head");
    head.type = "button";
    const text = make("span", "zg-list-text");
    const count = module.weight.gear_count;
    const gearCount = count === 1 ? t("gear.modules.piece") : t("gear.modules.pieces", { count });
    const facts = [conditionText(module.conditions), gearCount, weight(module.weight.total_g)].join(" · ");
    text.append(make("span", "zg-list-title", module.name), make("span", "zg-list-facts", facts));
    const missing = missingText(module.weight.missing);
    if (missing !== null) text.append(make("span", "zg-list-facts gear-missing", missing));
    head.append(text);
    head.addEventListener("click", () => this.openForm(module.id));
    item.append(head);
    return item;
  }

  /** Opens the form of `id` (or for a new module) in place; another open form closes without saving. */
  private openForm(id: string | null): void {
    const module = id === null ? null : (this.overview.modules.find((m) => m.id === id) ?? null);
    if (id !== null && module === null) return;
    if (id === null && this.overview.gear.length === 0) return;
    this.open = { id, ...this.buildForm(module) };
    this.render(this.overview);
    $<HTMLInputElement>("module-name").focus();
  }

  private close(): void {
    this.open = null;
    this.render(this.overview);
  }

  private buildForm(module: ModuleView | null): Omit<OpenForm, "id"> {
    const form = make("form", "gear-form");
    form.id = "module-form";
    form.noValidate = true;
    const c = module?.conditions;

    const name = textInput("module-name");
    name.value = module?.name ?? "";
    const nameField = field(t("gear.form.name"), name);

    // When it comes along: sports, duration, elevation, or only by hand.
    const when = make("fieldset", "gear-when");
    when.append(make("legend", "gear-field-label", t("gear.module.when")));
    const sports = make("div", "gear-sports");
    sports.setAttribute("role", "group");
    sports.setAttribute("aria-label", t("gear.module.sports"));
    const sportBoxes = new Map<PackSport, HTMLInputElement>();
    for (const sport of PACK_SPORTS) {
      const box = check(`module-sport-${sport}`, t(`gear.sport.${sport}`));
      box.input.checked = c?.sports.includes(sport) ?? false;
      sportBoxes.set(sport, box.input);
      sports.append(box.box);
    }
    const duration = make("select");
    duration.id = "module-duration";
    for (const d of DURATIONS) {
      const option = make("option", "", t(`gear.module.duration.${d}`));
      option.value = d;
      duration.append(option);
    }
    duration.value = c?.duration ?? "any";
    const ele = textInput("module-ele", "gear-number");
    ele.inputMode = "numeric";
    ele.placeholder = t("gear.module.ele.any");
    ele.value = c?.min_ele_m == null ? "" : String(c.min_ele_m);
    const eleField = field(
      t("gear.module.ele"),
      make("span", "gear-unit", t("gear.module.ele.from")),
      ele,
      make("span", "gear-unit", t("gear.module.ele.unit")),
    );
    const manual = check("module-manual", t("gear.module.manual"));
    manual.input.checked = c?.manual_only ?? false;
    const applyManual = () => {
      for (const box of sportBoxes.values()) box.disabled = manual.input.checked;
      duration.disabled = manual.input.checked;
      ele.disabled = manual.input.checked;
    };
    manual.input.addEventListener("change", applyManual);
    applyManual();
    // Without any condition the module is part of every list: say so, since it is easy to leave the fields empty.
    const always = make("p", "hint", t("gear.module.always"));
    always.id = "module-always";
    const applyAlways = () => {
      const none = ![...sportBoxes.values()].some((box) => box.checked) && duration.value === "any" && ele.value.trim() === "";
      always.hidden = manual.input.checked || !none;
    };
    when.addEventListener("change", applyAlways);
    when.addEventListener("input", applyAlways);
    applyAlways();
    when.append(sports, field(t("gear.module.duration"), duration), eleField, manual.box, always);

    // The gear by category: a box each, and its count once ticked.
    const picks = make("div", "gear-picks");
    let picked: Pick[] = [];
    /** Offers `offered`, each ticked with the count typed as in `typed`. */
    const fillPicks = (offered: GearView[], typed: Map<string, { checked: boolean; count: string }>) => {
      picks.replaceChildren(make("span", "gear-field-label", t("gear.module.gear")));
      picked = [];
      for (const group of byCategory(offered)) {
        picks.append(make("h3", "zg-group-title", t(`gear.category.${group.category}`)));
        for (const gear of group.gear) {
          const line = make("div", "gear-pick");
          const label = make("label", "check");
          const box = make("input");
          box.type = "checkbox";
          box.dataset.pick = gear.id;
          box.checked = typed.get(gear.id)?.checked ?? false;
          label.append(box, make("span", "", gear.name));
          const count = textInput("", "gear-number gear-count");
          count.dataset.count = gear.id;
          count.inputMode = "numeric";
          count.setAttribute("aria-label", t("gear.module.count", { name: gear.name }));
          count.value = typed.get(gear.id)?.count ?? "1";
          count.hidden = !box.checked;
          box.addEventListener("change", () => {
            count.hidden = !box.checked;
            if (box.checked && count.value.trim() === "") count.value = "1";
          });
          line.append(label, count);
          picks.append(line);
          picked.push({ gear, box, count });
        }
      }
    };
    fillPicks(
      this.overview.gear,
      new Map((module?.items ?? []).map((i) => [i.gear, { checked: true, count: String(i.count) }])),
    );

    const error = new FormError(make("p"));
    error.el.id = "module-form-error";
    const actions = make("div", "gear-actions");
    const save = button("module-save", t("gear.form.save"), "primary", "submit");
    const cancel = button("module-cancel", t("gear.form.cancel"));
    actions.append(save, cancel);
    if (module) {
      const remove = button("module-delete", t("gear.form.delete"), "danger");
      remove.addEventListener("click", () => void this.remove(module, remove, form));
      actions.append(remove);
    }
    cancel.addEventListener("click", () => this.close());
    form.addEventListener("keydown", (e) => {
      // Escape on a select closes its open list, not the form.
      if (e.key === "Escape" && !e.defaultPrevented && !(e.target instanceof HTMLSelectElement)) this.close();
    });
    form.append(nameField, when, picks, error.el, actions);

    /** Where the error of `key` stands and which field it marks. */
    const place = (key: MessageKey, invalid: HTMLElement | null = null) => {
      if (key === "error.pack_elevation") error.show(key, eleField, invalid ?? ele);
      else if (key === "error.pack_count" || key === "error.pack_too_many") error.show(key, picks, invalid);
      else error.show(key, nameField, name);
    };

    form.addEventListener("submit", (e) => {
      e.preventDefault();
      if (save.disabled) return;
      const items: ModuleItem[] = [];
      for (const p of picked) {
        if (!p.box.checked) continue;
        const count = parseWhole(p.count.value);
        if (count === null || count === "invalid") {
          place("error.pack_count", p.count);
          return;
        }
        items.push({ gear: p.gear.id, count });
      }
      let conditions: Conditions;
      if (manual.input.checked) {
        conditions = { sports: [], duration: "any", min_ele_m: null, manual_only: true };
      } else {
        const min_ele_m = parseWhole(ele.value);
        if (min_ele_m === "invalid") {
          place("error.pack_elevation");
          return;
        }
        conditions = {
          sports: PACK_SPORTS.filter((s) => sportBoxes.get(s)?.checked),
          duration: duration.value as DurationCondition,
          min_ele_m,
          manual_only: false,
        };
      }
      save.disabled = true;
      void this.save(module?.id ?? null, { name: name.value, conditions, items }, place, form).finally(
        () => (save.disabled = false),
      );
    });
    const open: Omit<OpenForm, "id"> = {
      form,
      gear: this.overview.gear,
      showGear: (gear) => {
        open.gear = gear;
        fillPicks(gear, new Map(picked.map((p) => [p.gear.id, { checked: p.box.checked, count: p.count.value }])));
      },
    };
    return open;
  }

  /** Saves; an input error of the core stays in the form, which stays open. */
  private async save(
    id: string | null,
    input: ModuleInput,
    inputError: (key: MessageKey) => void,
    form: HTMLFormElement,
  ): Promise<void> {
    try {
      if (id === null) await pack.addModule(input);
      else await pack.updateModule(id, input);
    } catch (e) {
      // The form closed meanwhile with the notice that the module is gone.
      if (this.closedElsewhere === form) return;
      const key = packErrorKey(e);
      if (key) inputError(key);
      else this.host.showError(e);
      return;
    }
    this.open = null;
    await this.host.refresh();
  }

  private async remove(module: ModuleView, remove: HTMLButtonElement, form: HTMLFormElement): Promise<void> {
    if (!(await this.host.confirm(t("gear.module.delete.confirm", { name: module.name })))) return;
    remove.disabled = true;
    try {
      await pack.deleteModule(module.id);
    } catch (e) {
      remove.disabled = false;
      if (this.closedElsewhere !== form) this.host.showError(e);
      return;
    }
    this.open = null;
    await this.host.refresh();
  }
}
