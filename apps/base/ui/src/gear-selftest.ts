/**
 * OUTDOOR_SELFTEST_GEAR=1: the page "Ausrüstung" in a fresh data folder, see
 * `gearSelfTest`.
 */
import { emit } from "@tauri-apps/api/event";
import { api, pack } from "./api";
import { checksInto, clickElement, layoutProblems, openView, text, until, untilCore } from "./diagnostics";
import type { GearView } from "./gear-view";
import { t } from "./i18n";

const el = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const all = <T extends Element = HTMLElement>(selector: string) => [...document.querySelectorAll<T>(selector)];
const shown = (id: string) => document.getElementById(id) !== null && el(id).getClientRects().length > 0;

/** Types like a person: into the field, as one input. */
export function typeInto(input: HTMLInputElement, value: string): void {
  input.focus();
  input.select();
  document.execCommand(value === "" ? "delete" : "insertText", false, value);
}

/**
 * Chooses in a select with real mouse events: a click on it, then the value
 * and `change`, as the list a select opens is no part of the page.
 */
export function pick(select: HTMLSelectElement, value: string): void {
  clickElement(select);
  select.focus();
  select.value = value;
  select.dispatchEvent(new Event("input", { bubbles: true }));
  select.dispatchEvent(new Event("change", { bubbles: true }));
}

/** Presses Escape on `target`, as the key goes to the focused element. */
function escapeOn(target: HTMLElement): void {
  target.focus();
  target.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
}

/** A row of the gear list or of the modules list as it reads. */
interface Row {
  id: string;
  title: string;
  facts: string[];
  value: string;
}

function rowOf(item: HTMLElement, id: string): Row {
  return {
    id,
    title: item.querySelector(".zg-list-title")?.textContent ?? "",
    facts: [...item.querySelectorAll(".zg-list-facts")].map((one) => one.textContent ?? ""),
    value: item.querySelector(".zg-list-value")?.textContent ?? "",
  };
}

const gearRows = () => all("#gear-list li[data-gear]").map((item) => rowOf(item, item.dataset.gear!));
const moduleRows = () => all("#module-list li[data-module]").map((item) => rowOf(item, item.dataset.module!));
const gearRow = (name: string) => gearRows().find((row) => row.title === name) ?? null;
export const moduleRow = (name: string) => moduleRows().find((row) => row.title === name) ?? null;
/** The category titles of the gear list, each with the names under it. */
const groups = () =>
  all("#gear-list h2.zg-group-title").map((title) => ({
    category: title.textContent ?? "",
    names: [...(title.nextElementSibling?.querySelectorAll(".zg-list-title") ?? [])].map((name) => name.textContent ?? ""),
  }));
const formOpen = (id: string) => document.getElementById(id) !== null;
const tabSelected = () =>
  all("#gear-tabs button[data-tab]")
    .filter((tab) => tab.getAttribute("aria-selected") === "true")
    .map((tab) => tab.dataset.tab);

async function itemsTab(): Promise<void> {
  clickElement(el("gear-tab-items"));
  await until("tab Gegenstände", () => !el("gear-items").hidden);
}

export async function modulesTab(): Promise<void> {
  clickElement(el("gear-tab-modules"));
  await until("tab Module", () => !el("gear-modules").hidden);
}

/** Opens the form for a new item and fills it in; `weight` as typed. */
function fillNewItem(name: string, category: string, weight: string, worn = false): void {
  clickElement(el("gear-add"));
  typeInto(el<HTMLInputElement>("gear-name"), name);
  pick(el<HTMLSelectElement>("gear-category"), category);
  typeInto(el<HTMLInputElement>("gear-weight"), weight);
  if (worn !== el<HTMLInputElement>("gear-worn").checked) clickElement(el("gear-worn"));
}

/** Saves the open item form with a click and waits until the item is listed. */
async function saveItem(name: string): Promise<void> {
  clickElement(el("gear-save"));
  await until(`${name} listed`, () => !formOpen("gear-form") && gearRow(name) !== null);
}

/** Ticks the gear `id` in the open module form and types `count` if given. */
export function pickGear(id: string, count?: string): void {
  const box = document.querySelector<HTMLInputElement>(`#module-form input[data-pick="${id}"]`)!;
  if (!box.checked) clickElement(box);
  if (count !== undefined) typeInto(document.querySelector<HTMLInputElement>(`#module-form input[data-count="${id}"]`)!, count);
}

export async function saveModule(name: string): Promise<void> {
  clickElement(el("module-save"));
  await until(`${name} listed`, () => !formOpen("module-form") && moduleRow(name) !== null);
}

/** Opens the form of a listed row with a click on its head. */
export function openRow(list: "gear-list" | "module-list", id: string): void {
  const attribute = list === "gear-list" ? "data-gear" : "data-module";
  clickElement(document.querySelector<HTMLElement>(`#${list} li[${attribute}="${id}"] .zg-list-head`)!);
}

/**
 * Goes through "Ausrüstung" with real mouse events and typed input: the empty
 * page, three items in three categories, a weight and a name the core
 * refuses, two modules (one only by hand), deleting an item that two modules
 * name and deleting a module; Escape on a select leaves its form open, and an
 * open module form offers an item added meanwhile. Each
 * check is `true` or what was found.
 */
export async function gearSelfTest(gear: GearView): Promise<void> {
  const report: Record<string, unknown> = {};
  const run = checksInto(report);
  const asked: string[] = [];
  gear.autoConfirm = (question) => {
    asked.push(question);
    return true;
  };
  try {
    await openView("gear");
    await until("gear loaded", () => !el("gear-empty").hidden);

    await run("gear_empty", async () => {
      const items = { empty: !el("gear-empty").hidden, rows: gearRows().length, tabs: tabSelected() };
      await modulesTab();
      const modules = {
        add_disabled: el<HTMLButtonElement>("module-add").disabled,
        need_gear: shown("module-need-gear"),
        empty: !el("modules-empty").hidden,
      };
      await itemsTab();
      const right =
        items.empty && items.rows === 0 && items.tabs.join() === "items" && modules.add_disabled && modules.need_gear;
      return right || { items, modules };
    });

    await run("gear_first_item", async () => {
      fillNewItem("Regenjacke", "clothing", "310");
      await saveItem("Regenjacke");
      const right =
        JSON.stringify(groups()) === JSON.stringify([{ category: t("gear.category.clothing"), names: ["Regenjacke"] }]) &&
        gearRow("Regenjacke")?.value === "310 g" &&
        el("gear-empty").hidden;
      return right || { groups: groups(), rows: gearRows() };
    });

    await run("gear_three_categories", async () => {
      // A new item starts in the category of the last one.
      clickElement(el("gear-add"));
      const remembered = el<HTMLSelectElement>("gear-category").value;
      escapeOn(el("gear-name"));
      fillNewItem("Helm", "safety", "300", true);
      await saveItem("Helm");
      fillNewItem("Schlauch", "tools", "");
      await saveItem("Schlauch");
      const order = [t("gear.category.clothing"), t("gear.category.safety"), t("gear.category.tools")];
      const helm = gearRow("Helm");
      const right =
        remembered === "clothing" &&
        JSON.stringify(groups().map((group) => group.category)) === JSON.stringify(order) &&
        groups().every((group) => group.names.length === 1) &&
        gearRow("Schlauch")?.value === t("gear.weight.none") &&
        helm?.value === "300 g" &&
        helm.facts.join() === t("gear.fact.worn");
      return right || { remembered, groups: groups(), rows: gearRows() };
    });

    await run("gear_escape_on_select", async () => {
      clickElement(el("gear-add"));
      // Escape closes the list of an open select; the form stays.
      clickElement(el("gear-category"));
      escapeOn(el("gear-category"));
      const afterSelect = formOpen("gear-form");
      escapeOn(el("gear-name"));
      const afterName = formOpen("gear-form");
      return (afterSelect && !afterName) || { afterSelect, afterName };
    });

    await run("gear_weight_error", async () => {
      fillNewItem("Stirnlampe", "tech", "1,2 kg");
      clickElement(el("gear-save"));
      await until("weight refused", () => shown("gear-form-error"));
      const shownError = {
        text: text("gear-form-error"),
        invalid: el("gear-weight").getAttribute("aria-invalid"),
        open: formOpen("gear-form"),
        rows: gearRows().length,
      };
      const right =
        shownError.text === t("error.pack_weight") && shownError.invalid === "true" && shownError.open && shownError.rows === 3;
      return right || shownError;
    });

    await run("gear_name_error", async () => {
      // The same form: the core refuses the empty name.
      typeInto(el<HTMLInputElement>("gear-weight"), "");
      typeInto(el<HTMLInputElement>("gear-name"), "");
      clickElement(el("gear-save"));
      await until("name refused", () => text("gear-form-error") === t("error.pack_name_empty"));
      const found = {
        invalid: el("gear-name").getAttribute("aria-invalid"),
        weight_marked: el("gear-weight").hasAttribute("aria-invalid"),
        open: formOpen("gear-form"),
        rows: gearRows().length,
      };
      escapeOn(el("gear-name"));
      const closed = !formOpen("gear-form");
      const right = found.invalid === "true" && !found.weight_marked && found.open && found.rows === 3 && closed;
      return right || { ...found, closed };
    });

    const ids = Object.fromEntries(gearRows().map((row) => [row.title, row.id]));

    await run("gear_module_mtb", async () => {
      await modulesTab();
      const before = { add_disabled: el<HTMLButtonElement>("module-add").disabled, need_gear: shown("module-need-gear") };
      clickElement(el("module-add"));
      typeInto(el<HTMLInputElement>("module-name"), "MTB");
      // Without a condition the form says that the module is always part of a list.
      const always = { empty: shown("module-always"), sport: true };
      clickElement(el("module-sport-mtb"));
      always.sport = shown("module-always");
      pickGear(ids.Regenjacke!);
      pickGear(ids.Helm!);
      pickGear(ids.Schlauch!, "2");
      clickElement(el("module-duration"));
      escapeOn(el("module-duration"));
      const openAfterEscape = formOpen("module-form");
      await saveModule("MTB");
      const row = moduleRow("MTB");
      const facts = row?.facts[0]?.split(" · ") ?? [];
      const right =
        !before.add_disabled &&
        !before.need_gear &&
        openAfterEscape &&
        always.empty &&
        !always.sport &&
        facts.join() === [t("gear.sport.mtb"), t("gear.modules.pieces", { count: 3 }), "610 g"].join() &&
        row?.facts[1] === t("gear.modules.missing", { names: "Schlauch" });
      return right || { before, openAfterEscape, always, row };
    });

    await run("gear_module_manual", async () => {
      clickElement(el("module-add"));
      typeInto(el<HTMLInputElement>("module-name"), "Kälte");
      clickElement(el("module-manual"));
      const locked = {
        always: shown("module-always"),
        sports: all<HTMLInputElement>("#module-form input[id^='module-sport-']").map((box) => box.disabled),
        duration: el<HTMLSelectElement>("module-duration").disabled,
        elevation: el<HTMLInputElement>("module-ele").disabled,
      };
      pickGear(ids.Regenjacke!);
      await saveModule("Kälte");
      const row = moduleRow("Kälte");
      await itemsTab();
      const jacket = gearRow("Regenjacke");
      const right =
        locked.sports.length === 6 &&
        locked.sports.every(Boolean) &&
        locked.duration &&
        locked.elevation &&
        !locked.always &&
        row?.facts[0]?.split(" · ")[0] === t("gear.condition.manual") &&
        jacket?.facts.join() === t("gear.fact.modules", { count: 2 });
      return right || { locked, row, jacket };
    });

    await run("gear_delete_item", async () => {
      openRow("gear-list", ids.Regenjacke!);
      clickElement(el("gear-delete"));
      await until("Regenjacke gone", () => gearRow("Regenjacke") === null && !formOpen("gear-form"));
      const rows = gearRows().length;
      await modulesTab();
      const mtb = moduleRow("MTB")?.facts[0]?.split(" · ") ?? [];
      const cold = moduleRow("Kälte")?.facts[0]?.split(" · ") ?? [];
      const right =
        asked.length === 1 &&
        asked[0]!.includes("2 Modulen") &&
        rows === 2 &&
        mtb.join() === [t("gear.sport.mtb"), t("gear.modules.pieces", { count: 2 }), "300 g"].join() &&
        cold[1] === t("gear.modules.pieces", { count: 0 });
      return right || { asked, rows, mtb, cold };
    });

    await run("gear_layout", async () => {
      // The modules tab with an open form, then the items tab.
      openRow("module-list", moduleRow("MTB")!.id);
      const modules = layoutProblems();
      const primaries = all("#view-gear .primary").filter((button) => button.getClientRects().length > 0).length;
      escapeOn(el("module-name"));
      await itemsTab();
      const items = layoutProblems();
      await modulesTab();
      const right = modules.length === 0 && items.length === 0 && primaries === 1;
      return right || { modules, items, primaries };
    });

    await run("gear_delete_module", async () => {
      openRow("module-list", moduleRow("Kälte")!.id);
      clickElement(el("module-delete"));
      await until("Kälte gone", () => moduleRow("Kälte") === null && !formOpen("module-form"));
      const modules = moduleRows().map((row) => row.title);
      await itemsTab();
      const gearLeft = gearRows().map((row) => row.title);
      const right =
        asked.length === 2 &&
        asked[1] === t("gear.module.delete.confirm", { name: "Kälte" }) &&
        modules.join() === "MTB" &&
        gearLeft.length === 2;
      return right || { asked, modules, gearLeft };
    });

    // An open module form offers gear added meanwhile on the other tab and
    // keeps what was typed and ticked.
    await run("gear_module_form_follows", async () => {
      await modulesTab();
      clickElement(el("module-add"));
      typeInto(el<HTMLInputElement>("module-name"), "Zelten");
      pickGear(ids.Schlauch!, "3");
      await itemsTab();
      fillNewItem("Zelt", "overnight", "1200");
      await saveItem("Zelt");
      const tent = gearRow("Zelt")!.id;
      await modulesTab();
      const box = (id: string) => document.querySelector<HTMLInputElement>(`#module-form input[data-pick="${id}"]`);
      const count = (id: string) => document.querySelector<HTMLInputElement>(`#module-form input[data-count="${id}"]`);
      const found = {
        open: formOpen("module-form"),
        name: el<HTMLInputElement>("module-name").value,
        tube: { checked: box(ids.Schlauch!)?.checked, count: count(ids.Schlauch!)?.value },
        helmet: box(ids.Helm!)?.checked,
        tent: box(tent)?.checked,
        offered: all<HTMLInputElement>("#module-form input[data-pick]").length,
      };
      escapeOn(el("module-name"));
      await itemsTab();
      const right =
        found.open &&
        found.name === "Zelten" &&
        found.tube.checked === true &&
        found.tube.count === "3" &&
        found.helmet === false &&
        found.tent === false &&
        found.offered === 3 &&
        !formOpen("module-form");
      return right || found;
    });

    // A change of account: the page closes an open form, goes back to
    // "Gegenstände" and reads again. Without a server the change is announced
    // as Base does it, to the same account; that another account sees none of
    // this gear is the test `overview_is_per_account` of core-app.
    await run("gear_account_change", async () => {
      await modulesTab();
      openRow("module-list", moduleRow("MTB")!.id);
      let emptied = false;
      const watch = new MutationObserver(() => {
        if (el("gear-list").childElementCount === 0) emptied = true;
      });
      watch.observe(el("gear-list"), { childList: true });
      try {
        await emit("account-changed", await api.accountOverview());
        await until("read again", () => emptied && gearRows().length === 3);
      } finally {
        watch.disconnect();
      }
      const after = { tabs: tabSelected(), form: formOpen("module-form"), modules: moduleRows().length };
      const right = after.tabs.join() === "items" && !after.form && after.modules === 1;
      return right || after;
    });

    await run("gear_stored", async () => {
      await untilCore("stored", async () => {
        const overview = await pack.overview();
        return overview.gear.length === 3 && overview.modules.length === 1;
      });
      return true;
    });
    report.ok = Object.values(report).every((value) => value === true);
    // Not checks, for the reader of the report.
    report.gear_account_other = "covered by the core-app test overview_is_per_account (Task 4)";
    report.gear_rail_label = el("rail-gear").querySelector(".rail-label")?.textContent ?? "";
  } catch (e) {
    report.ok = false;
    report.error = String(e);
    report.message = text("message");
  }
  await api.probeReport(report);
}
