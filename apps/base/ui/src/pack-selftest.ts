/**
 * OUTDOOR_SELFTEST_PACK=1: the subpage "Packliste" of a saved route in a fresh
 * data folder, see `packSelfTest`.
 */
import { invoke } from "@tauri-apps/api/core";
import { api, pack, packList, type ModuleInput, type PackSport, type DurationCondition } from "./api";
import {
  barAction,
  checksInto,
  clickElement,
  elementPng,
  layoutProblems,
  openView,
  selectRow,
  sleep,
  text,
  until,
  untilCore,
  visiblePrimaries,
} from "./diagnostics";
import { modulesTab, moduleRow, openRow, pick, pickGear, saveModule, typeInto } from "./gear-selftest";
import { t } from "./i18n";
import { de } from "./i18n/de";
import type { MapView } from "./map";
import type { PackListPage } from "./pack-list";

const el = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const all = <T extends Element = HTMLElement>(selector: string) => [...document.querySelectorAll<T>(selector)];
const shown = (id: string) => document.getElementById(id) !== null && el(id).getClientRects().length > 0;

/** What the Rust side tells the self-test. */
export interface PackSelftestSetup {
  /** The state the picture of `OUTDOOR_SNAPSHOT` shows; `null` without a picture. */
  shot: string | null;
}

/** A row of the packing list as it reads. */
interface Row {
  id: string;
  title: string;
  facts: string;
  value: string;
  checked: boolean;
}

const rows = (): Row[] =>
  all("#pack-items li[data-item]").map((item) => ({
    id: item.dataset.item!,
    title: item.querySelector(".zg-list-title")?.textContent ?? "",
    facts: item.querySelector(".zg-list-facts")?.textContent ?? "",
    value: item.querySelector(".zg-list-value")?.textContent ?? "",
    checked: item.querySelector<HTMLInputElement>("input[type=checkbox]")?.checked ?? false,
  }));
/** The row of `name`, also as "2 × name". */
const row = (name: string) => rows().find((r) => r.title === name || r.title.endsWith(` × ${name}`)) ?? null;
const titles = () => rows().map((r) => r.title);
const itemBox = (gear: string) => el<HTMLInputElement>(`pack-item-${gear}`);
/** The box of the module `name` in "Module". */
const moduleBox = (name: string) =>
  all<HTMLInputElement>("#pack-modules input[data-module]").find((input) => input.closest("label")?.textContent === name) ??
  null;
const modulesOn = () =>
  all<HTMLInputElement>("#pack-modules input[data-module]")
    .filter((input) => input.checked)
    .map((input) => input.closest("label")?.textContent ?? "");
const packShown = () => !el("view-plan-pack").hidden;
const errorShown = () => el("message").className === "error" && text("message") !== "";

/** A module with these conditions and `items` as `[gear id, count]`. */
function moduleInput(
  name: string,
  items: [string, number][],
  conditions: { sports?: PackSport[]; duration?: DurationCondition; manual?: boolean } = {},
): ModuleInput {
  return {
    name,
    conditions: {
      sports: conditions.sports ?? [],
      duration: conditions.duration ?? "any",
      min_ele_m: null,
      manual_only: conditions.manual ?? false,
    },
    items: items.map(([gear, count]) => ({ gear, count })),
  };
}

/** Clicks the map with real mouse events at this place. */
function clickMap(view: MapView, lat: number, lon: number): void {
  const canvas = view.map.getCanvas();
  const box = canvas.getBoundingClientRect();
  const { x, y } = view.map.project([lon, lat]);
  const mouse = { clientX: box.left + x, clientY: box.top + y, bubbles: true, button: 0 };
  canvas.dispatchEvent(new MouseEvent("mousedown", { ...mouse, buttons: 1 }));
  canvas.dispatchEvent(new MouseEvent("mouseup", mouse));
  canvas.dispatchEvent(new MouseEvent("click", mouse));
}

/** Clicks the map with real mouse events this many pixels from the middle of its canvas. */
function clickMapAt(view: MapView, dx: number, dy: number): void {
  const canvas = view.map.getCanvas();
  const { lat, lng } = view.map.unproject([canvas.clientWidth / 2 + dx, canvas.clientHeight / 2 + dy]);
  clickMap(view, lat, lng);
}

/**
 * Plans a route of two points through the page and saves it as `name`. With a
 * region that can compute "MTB", by mountain bike in its middle; without one,
 * with "Manuell" (straight lines) where the map stands.
 */
async function planRoute(
  view: MapView,
  name: string,
): Promise<{ id: string; way: "mtb" | "manual"; straight: boolean }> {
  await openView("plan");
  const select = el<HTMLSelectElement>("route-profile");
  const mtb = select.querySelector<HTMLOptionElement>("option[value=mtb]");
  // The profiles are offered whenever routing is built in; only a region can compute them.
  const bounds = (await api.regionsOverview()).installed_bounds;
  const way = bounds && mtb && !mtb.disabled ? "mtb" : "manual";
  pick(select, way);
  let lat = view.map.getCenter().lat;
  let lon = view.map.getCenter().lng;
  if (bounds) {
    const [west, south, east, north] = bounds;
    lat = (south + north) / 2;
    lon = (west + east) / 2;
  }
  view.map.jumpTo({ center: [lon, lat], zoom: 14 });
  await sleep(300);
  clickElement(el("route-edit"));
  clickMap(view, lat, lon);
  await sleep(150);
  clickMap(view, lat + 0.004, lon + 0.004);
  await until("route planned", () => !el("route-result").hidden);
  // A leg the region could not compute is drawn straight, with a hint.
  const straight = !el("route-straight").hidden;
  clickElement(el("route-edit"));
  typeInto(el<HTMLInputElement>("route-name"), name);
  const before = all("#route-list > li[data-id]").map((item) => item.dataset.id!);
  clickElement(el("route-save"));
  await until("route saved", () => all("#route-list > li[data-id]").length > before.length);
  const id = all("#route-list > li[data-id]")
    .map((item) => item.dataset.id!)
    .find((one) => !before.includes(one));
  if (!id) throw new Error("saved route not listed");
  return { id, way, straight };
}

/** From "Planen": selects the route and opens its "Packliste" from the bar. */
async function openPackList(route: string, name: string): Promise<void> {
  if (packShown()) clickElement(document.querySelector<HTMLElement>("#view-plan-pack [data-back]")!);
  if (el("view-plan").hidden) await openView("plan");
  await selectRow("route-list", route);
  await barAction("pack");
  await until("packing list shown", () => packShown() && text("pack-route") === name);
}

/** Waits until the list shows `name` (also "n × name"), or until it shows none if `there` is false. */
async function untilRow(name: string, there = true): Promise<void> {
  await until(`${name} ${there ? "listed" : "gone"}`, () => (row(name) !== null) === there);
}

/**
 * Plans and saves a route, then goes through its "Packliste" with real mouse
 * events and typed input: the hint without modules, the modules a route turns
 * on, the list with counts, sources, weight, "ohne: …" and the progress, the
 * length with tent, a module by hand, ticking (also ten quick clicks on one
 * box), striking and bringing back (where the focus goes), adding from the
 * gear and a new item, a module changed in "Ausrüstung" (the ticks stay),
 * "Haken zurücksetzen", "Packliste entfernen", a map click while the list is
 * open, a damaged list and a route deleted while the list is open. Each
 * check is `true` or what was found.
 */
export async function packSelfTest(view: MapView, page: PackListPage, setup: PackSelftestSetup): Promise<void> {
  const report: Record<string, unknown> = {};
  const run = checksInto(report);
  const asked: string[] = [];
  page.autoConfirm = (question) => {
    asked.push(question);
    return true;
  };
  let png: number[] = [];
  const shoot = async (state: string) => {
    if (setup.shot === state) png = await elementPng("sidebar");
  };
  const name = "Packrunde";
  try {
    const { id: route, way, straight } = await planRoute(view, name);
    const fromRoute = way === "mtb";

    await run("pack_intro", async () => {
      await openPackList(route, name);
      await until("hint without modules", () => !el("pack-intro").hidden);
      const found = { intro: shown("pack-intro"), body: shown("pack-body"), delete: shown("pack-delete") };
      clickElement(el("pack-to-gear"));
      await until("area Ausrüstung", () => !el("view-gear").hidden);
      const right = found.intro && !found.body && !found.delete;
      return right || found;
    });

    // Gear and modules through the core, as milestone 1 checks their forms.
    const gear = {
      jacket: await pack.addGear({ name: "Regenjacke", category: "clothing", weight_g: 310, worn: false }),
      helmet: await pack.addGear({ name: "Helm", category: "safety", weight_g: 300, worn: true }),
      tube: await pack.addGear({ name: "Schlauch", category: "tools", weight_g: null, worn: false }),
      down: await pack.addGear({ name: "Daunenjacke", category: "clothing", weight_g: 420, worn: false }),
      tent: await pack.addGear({ name: "Zelt", category: "overnight", weight_g: 1500, worn: false }),
    };
    const modules = {
      base: await pack.addModule(moduleInput("Basis", [[gear.jacket, 1], [gear.tube, 1]])),
      mtb: await pack.addModule(moduleInput("MTB", [[gear.helmet, 1], [gear.tube, 2]], { sports: ["mtb"] })),
      cold: await pack.addModule(moduleInput("Kälte", [[gear.down, 1]], { manual: true })),
      tent: await pack.addModule(moduleInput("Zelt", [[gear.tent, 1]], { duration: "tent" })),
    };

    await run("pack_fresh", async () => {
      await openPackList(route, name);
      await until("list drawn", () => !el("pack-body").hidden && rows().length > 0);
      const stored = await packList.get(route);
      const expected = fromRoute ? ["Basis", "MTB"] : ["Basis"];
      const found = {
        on: modulesOn(),
        automatic: all<HTMLInputElement>("#pack-modules input[data-automatic]").map((i) => i.closest("label")?.textContent),
        exists: stored.exists,
        intro: shown("pack-intro"),
        delete: shown("pack-delete"),
        mtb_from_route: el<HTMLInputElement>("pack-sport-mtb").hasAttribute("data-route"),
      };
      await shoot("fresh");
      const right =
        JSON.stringify(found.on) === JSON.stringify(expected) &&
        JSON.stringify(found.automatic) === JSON.stringify(expected) &&
        !found.exists &&
        !found.intro &&
        !found.delete &&
        found.mtb_from_route === fromRoute;
      return right || found;
    });

    await run("pack_mtb", async () => {
      if (!fromRoute) {
        clickElement(el("pack-sport-mtb"));
        await until("MTB on", () => modulesOn().includes("MTB"));
      }
      await untilRow("Helm");
      const tube = rows().filter((r) => r.title.endsWith("Schlauch"));
      const found = {
        titles: titles(),
        tube,
        weight: text("pack-weight"),
        missing: text("pack-missing"),
        progress: text("pack-progress"),
      };
      const right =
        JSON.stringify(found.titles) === JSON.stringify(["Regenjacke", "Helm", "2 × Schlauch"]) &&
        tube.length === 1 &&
        tube[0]!.facts === "Basis, MTB" &&
        found.weight === "Rucksack 310 g · gesamt 610 g" &&
        found.missing === "ohne: Schlauch" &&
        found.progress === "0 von 3 gepackt";
      return right || found;
    });

    await run("pack_tent", async () => {
      clickElement(el("pack-length-multi_day_tent"));
      await untilRow("Zelt");
      const box = moduleBox("Zelt");
      const withTent = { on: box?.checked, automatic: box?.hasAttribute("data-automatic"), titles: titles() };
      clickElement(el("pack-length-day"));
      await untilRow("Zelt", false);
      const after = { titles: titles(), day: el<HTMLInputElement>("pack-length-day").checked };
      const right = withTent.on === true && withTent.automatic === true && after.day && row("Zelt") === null;
      return right || { withTent, after };
    });

    await run("pack_manual_module", async () => {
      clickElement(moduleBox("Kälte")!);
      await untilRow("Daunenjacke");
      const down = row("Daunenjacke");
      const right = down?.facts === "Kälte" && moduleBox("Kälte")?.checked === true && !moduleBox("Kälte")?.hasAttribute("data-automatic");
      return right || { down, on: modulesOn() };
    });
    await shoot("modules");

    await run("pack_ticks", async () => {
      clickElement(itemBox(gear.jacket));
      await until("Regenjacke ticked", () => row("Regenjacke")?.checked === true);
      clickElement(itemBox(gear.helmet));
      await until("2 von 4", () => text("pack-progress") === "2 von 4 gepackt");
      // Ten quick clicks on one box, each on the box shown at that moment.
      for (let i = 0; i < 10; i++) {
        clickElement(itemBox(gear.down));
        await sleep((i % 3) * 15);
      }
      await untilCore("ten clicks stored", async () => {
        const stored = await packList.get(route);
        return stored.list.packed === 2;
      });
      await until("ten clicks drawn", () => row("Daunenjacke")?.checked === false && text("pack-progress") === "2 von 4 gepackt");
      // Nothing late changes it afterwards.
      await sleep(500);
      const stored = await packList.get(route);
      const found = {
        down: row("Daunenjacke")?.checked,
        progress: text("pack-progress"),
        stored_packed: stored.list.packed,
        jacket: row("Regenjacke")?.checked,
        helmet: row("Helm")?.checked,
        reset_enabled: !el<HTMLButtonElement>("pack-reset").disabled,
        exists: stored.exists,
      };
      await shoot("ticked");
      const right =
        found.down === false &&
        found.progress === "2 von 4 gepackt" &&
        found.stored_packed === 2 &&
        found.jacket === true &&
        found.helmet === true &&
        found.reset_enabled &&
        found.exists;
      return right || found;
    });

    await run("pack_strike_restore", async () => {
      clickElement(document.querySelector<HTMLElement>(`#pack-items [data-remove="${gear.tube}"]`)!);
      await untilRow("Schlauch", false);
      const toggle = { shown: shown("pack-removed-toggle"), text: text("pack-removed-toggle") };
      clickElement(el("pack-removed-toggle"));
      await until("struck gear shown", () => shown("pack-removed"));
      const struck = all("#pack-removed .zg-list-title").map((title) => title.textContent);
      await shoot("removed");
      clickElement(el(`pack-restore-${gear.tube}`));
      await untilRow("Schlauch");
      const back = { title: row("Schlauch")?.title, toggle: shown("pack-removed-toggle"), progress: text("pack-progress") };
      const right =
        toggle.shown &&
        toggle.text === "Gestrichene zeigen (1)" &&
        struck.join() === "Schlauch" &&
        back.title === "2 × Schlauch" &&
        !back.toggle &&
        back.progress === "2 von 4 gepackt";
      return right || { toggle, struck, back };
    });

    await run("pack_remove_focus", async () => {
      // Strikes with "×" and brings back: the focus goes to the "×" of the next
      // row, else of the one before. Only unticked rows, so the ticks stay.
      const strike = async (gear: string) => {
        const button = el(`pack-remove-${gear}`);
        button.focus();
        clickElement(button);
        await until("row struck", () => rows().every((r) => r.id !== gear));
        await sleep(100);
        return document.activeElement?.id ?? "";
      };
      const restore = async (gear: string) => {
        if (!shown("pack-removed")) clickElement(el("pack-removed-toggle"));
        await until("struck gear shown", () => document.getElementById(`pack-restore-${gear}`) !== null && shown("pack-removed"));
        clickElement(el(`pack-restore-${gear}`));
        await until("brought back", () => rows().some((r) => r.id === gear));
      };
      const order = rows().map((r) => r.id);
      const ids = all("#pack-items [data-remove]").map((button) => button.id);
      const first = order[0]!;
      const last = order[order.length - 1]!;
      const unticked = rows()[0]?.checked === false && rows()[order.length - 1]?.checked === false;
      const afterFirst = await strike(first);
      await restore(first);
      const afterLast = await strike(last);
      await restore(last);
      const found = {
        ids,
        afterFirst,
        afterLast,
        unticked,
        titles: titles(),
        progress: text("pack-progress"),
      };
      const right =
        JSON.stringify(ids) === JSON.stringify(order.map((id) => `pack-remove-${id}`)) &&
        unticked &&
        afterFirst === `pack-remove-${order[1]}` &&
        afterLast === `pack-remove-${order[order.length - 2]}` &&
        JSON.stringify(found.titles) === JSON.stringify(["Daunenjacke", "Regenjacke", "Helm", "2 × Schlauch"]) &&
        found.progress === "2 von 4 gepackt";
      return right || found;
    });

    await run("pack_add", async () => {
      clickElement(el("pack-add"));
      await until("tent offered", () => document.getElementById(`pack-add-${gear.tent}`) !== null);
      const count = el<HTMLInputElement>("pack-add-count").value;
      const offered = all("#pack-add-gear [data-add]").map((button) => button.querySelector(".zg-list-title")?.textContent);
      clickElement(el(`pack-add-${gear.tent}`));
      await untilRow("Zelt");
      const tent = row("Zelt");
      clickElement(el("pack-add-new"));
      typeInto(el<HTMLInputElement>("pack-gear-name"), "Stirnlampe");
      pick(el<HTMLSelectElement>("pack-gear-category"), "tech");
      typeInto(el<HTMLInputElement>("pack-gear-weight"), "");
      clickElement(el("pack-gear-save"));
      await untilRow("Stirnlampe");
      const lamp = row("Stirnlampe");
      const missing = text("pack-missing");
      const found = {
        count,
        offered,
        tent,
        lamp,
        missing,
        form_closed: document.getElementById("pack-gear-form") === null,
        panel_open: shown("pack-add-panel"),
        error: errorShown() ? text("message") : null,
      };
      const right =
        count === "1" &&
        offered.join() === "Zelt" &&
        tent?.facts === t("pack.by_hand") &&
        tent.title === "Zelt" &&
        lamp?.facts === t("pack.by_hand") &&
        missing.includes("Schlauch") &&
        missing.includes("Stirnlampe") &&
        found.form_closed &&
        found.panel_open &&
        found.error === null;
      return right || found;
    });

    // Gear deleted behind the page's back while the panel offers it: the
    // click finds it gone (`not_found`), the panel reads the gear again, no message.
    await run("pack_add_gone", async () => {
      const bivy = await pack.addGear({ name: "Biwaksack", category: "overnight", weight_g: 800, worn: false });
      clickElement(el("pack-add-close"));
      clickElement(el("pack-add"));
      await until("bivy offered", () => document.getElementById(`pack-add-${bivy}`) !== null);
      await pack.deleteGear(bivy);
      const before = titles();
      clickElement(el(`pack-add-${bivy}`));
      await until("bivy no longer offered", () => document.getElementById(`pack-add-${bivy}`) === null);
      await sleep(300);
      const found = {
        titles: titles(),
        panel_open: shown("pack-add-panel"),
        page: packShown(),
        error: errorShown() ? text("message") : null,
      };
      const right =
        JSON.stringify(found.titles) === JSON.stringify(before) && found.panel_open && found.page && found.error === null;
      return right || found;
    });

    await run("pack_layout", async () => {
      // The panel open with the form of a new item: the fullest the page gets.
      clickElement(el("pack-add-new"));
      await until("form shown", () => document.getElementById("pack-gear-form") !== null);
      const withForm = layoutProblems();
      const primaries = visiblePrimaries().length;
      clickElement(el("pack-gear-cancel"));
      await until("form closed", () => document.getElementById("pack-gear-form") === null);
      await shoot("add");
      const withPanel = layoutProblems();
      clickElement(el("pack-add-close"));
      await until("panel closed", () => !shown("pack-add-panel"));
      const list = layoutProblems();
      await shoot("list");
      const right = withForm.length === 0 && withPanel.length === 0 && list.length === 0 && primaries === 1;
      return right || { withForm, withPanel, list, primaries };
    });

    const lampId = (await pack.overview()).gear.find((g) => g.name === "Stirnlampe")?.id ?? "";

    await run("pack_module_changed", async () => {
      await openView("gear");
      await modulesTab();
      await until("modules listed", () => moduleRow("MTB") !== null);
      openRow("module-list", modules.mtb);
      pickGear(lampId);
      await saveModule("MTB");
      await until("MTB with four pieces", () => moduleRow("MTB")?.facts[0]?.includes(t("gear.modules.pieces", { count: 3 })) === true);
      await openView("plan");
      await openPackList(route, name);
      await until("lamp from MTB", () => row("Stirnlampe")?.facts.startsWith("MTB") === true);
      const found = {
        lamp: row("Stirnlampe"),
        jacket: row("Regenjacke")?.checked,
        helmet: row("Helm")?.checked,
        progress: text("pack-progress"),
      };
      const right =
        found.lamp?.facts === `MTB, ${t("pack.by_hand")}` &&
        found.jacket === true &&
        found.helmet === true &&
        found.progress === "2 von 6 gepackt";
      return right || found;
    });

    await run("pack_reset", async () => {
      const before = asked.length;
      clickElement(el("pack-reset"));
      await until("ticks reset", () => text("pack-progress") === "0 von 6 gepackt");
      const found = { asked: asked.slice(before), progress: text("pack-progress"), disabled: el<HTMLButtonElement>("pack-reset").disabled };
      const right =
        found.asked.length === 1 && found.asked[0] === t("pack.reset.ask", { n: 2 }) && found.disabled && rows().every((r) => !r.checked);
      return right || found;
    });

    await run("pack_delete_list", async () => {
      const before = asked.length;
      clickElement(el("pack-delete"));
      await untilCore("list removed", async () => !(await packList.get(route)).exists);
      await until("drawn without list", () => !shown("pack-delete") && row("Daunenjacke") === null);
      const found = {
        asked: asked.slice(before),
        day: el<HTMLInputElement>("pack-length-day").checked,
        cold: moduleBox("Kälte")?.checked,
        on: modulesOn(),
        titles: titles(),
      };
      const right =
        found.asked.length === 1 &&
        found.asked[0] === t("pack.delete.ask", { name }) &&
        found.day &&
        found.cold === false &&
        JSON.stringify(found.on) === JSON.stringify(fromRoute ? ["Basis", "MTB"] : ["Basis"]);
      return right || found;
    });

    await run("pack_map_locked", async () => {
      // Waypoint picking on in "Planen", then the list opened: a real map click
      // changes nothing on the route, and back in "Planen" picking has ended.
      clickElement(document.querySelector<HTMLElement>("#view-plan-pack [data-back]")!);
      await until("back in Planen", () => !packShown() && !el("view-plan").hidden);
      clickElement(el("route-edit"));
      await selectRow("route-list", route);
      const pickingBefore = text("route-edit") === t("route.edit.stop");
      await barAction("pack");
      await until("packing list shown", () => packShown() && text("pack-route") === name);
      const before = view.waypointPositions().length;
      const routeRev = async () => (await api.routesList()).find((r) => r.id === route)?.rev;
      const revBefore = await routeRev();
      clickMapAt(view, -120, 90);
      await sleep(800);
      const found = {
        pickingBefore,
        before,
        after: view.waypointPositions().length,
        draggable: view.waypointsDraggable(),
        cursor: view.map.getCanvas().style.cursor,
        rev: [revBefore, await routeRev()],
        picking_back: false,
      };
      clickElement(document.querySelector<HTMLElement>("#view-plan-pack [data-back]")!);
      await until("back in Planen", () => !packShown() && !el("view-plan").hidden);
      found.picking_back = text("route-edit") === t("route.edit.stop");
      await openPackList(route, name);
      const right =
        found.pickingBefore &&
        before > 0 &&
        found.after === before &&
        found.draggable.every((d) => !d) &&
        found.cursor === "" &&
        found.rev[0] !== undefined &&
        found.rev[0] === found.rev[1] &&
        !found.picking_back;
      return right || found;
    });

    await run("pack_unreadable", async () => {
      await invoke("selftest_pack_damage", { route });
      await openPackList(route, name);
      await until("unreadable shown", () => shown("pack-unreadable"));
      const damaged = {
        text: text("pack-unreadable"),
        body: shown("pack-body"),
        intro: shown("pack-intro"),
        delete: shown("pack-delete"),
        error: errorShown() ? text("message") : null,
      };
      const before = asked.length;
      clickElement(el("pack-delete"));
      // The damaged list refuses to be read until it is removed.
      await untilCore("damaged list removed", () =>
        packList.get(route).then(
          (stored) => !stored.exists,
          () => false,
        ),
      );
      await until("fresh list drawn", () => shown("pack-body") && !shown("pack-unreadable") && rows().length > 0);
      const first = rows()[0]!;
      clickElement(itemBox(first.id));
      await until("fresh list ticks", () => text("pack-progress").startsWith("1 von "));
      const stored = await packList.get(route);
      const found = {
        damaged,
        asked: asked.slice(before),
        exists: stored.exists,
        packed: stored.list.packed,
        delete: shown("pack-delete"),
      };
      const right =
        damaged.text === de["error.pack_list_unreadable"] &&
        !damaged.body &&
        !damaged.intro &&
        damaged.delete &&
        damaged.error === null &&
        found.asked.length === 1 &&
        found.asked[0] === t("pack.delete.ask", { name }) &&
        found.exists &&
        found.packed === 1 &&
        found.delete;
      return right || found;
    });

    await run("pack_route_deleted", async () => {
      const errorBefore = errorShown();
      await api.routeDelete(route);
      const box = all<HTMLInputElement>("#pack-items input[type=checkbox]")[0];
      if (!box) throw new Error("no box to click");
      clickElement(box);
      await until("back in Planen", () => !packShown() && !el("view-plan").hidden);
      await sleep(500);
      const found = { errorBefore, error: errorShown() ? text("message") : null, plan: !el("view-plan").hidden };
      return (!errorBefore && found.error === null && found.plan) || found;
    });

    report.ok = Object.values(report).every((value) => value === true);
    // Not checks, for the reader of the report.
    report.pack_route_way =
      way === "manual"
        ? "planned with Manuell (no region)"
        : `planned by MTB in an installed region${straight ? ", drawn straight (not computed)" : ", computed"}`;
    report.pack_questions = asked;
  } catch (e) {
    report.ok = false;
    report.error = String(e);
    report.message = text("message");
  }
  if (setup.shot) {
    api.log("info", JSON.stringify(report));
    await api.snapshotSave(png);
  } else {
    await api.probeReport(report);
  }
}
