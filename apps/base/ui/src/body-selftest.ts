/**
 * OUTDOOR_SELFTEST_BODY=<tour package>: the body data and the energy of a
 * tour without an account, see `bodySelfTest`. The package is
 * `fixtures/tours/zugspitze-mini.zip`.
 */
import { emit } from "@tauri-apps/api/event";
import { api } from "./api";
import type { BodyForm } from "./body-form";
import {
  checksInto,
  clickElement,
  layoutProblems,
  openSection,
  openTour,
  openView,
  pressKey,
  text,
  until,
  untilCore,
  visiblePrimaries,
} from "./diagnostics";
import { whole } from "./format";
import { typeInto } from "./gear-selftest";
import { t } from "./i18n";
import type { ToursPanel } from "./tours";

/** Where the self-test keeps its report while the page is loaded again. */
const RELOAD_KEY = "zerogrid.selftest.body";
const TOUR_NAME = "Zugspitze mini";

interface Kept {
  report: Record<string, unknown>;
  id: string;
  /** The energy line of the tour with its extra load. */
  line: string;
}

const el = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const shown = (id: string) => document.getElementById(id) !== null && el(id).getClientRects().length > 0;
const value = (id: string) => el<HTMLInputElement>(id).value;

/** kcal and kJ of "ca. 410 kcal · 1.720 kJ" as the tour shows them; `null` without such a line. */
function shownEnergy(): { kcal: number; kj: number } | null {
  if (!shown("energy-main")) return null;
  const match = /^ca\. ([\d.]+) kcal · ([\d.]+) kJ$/.exec(text("energy-main"));
  const number = (part: string) => Number(part.replace(/\./g, ""));
  return match ? { kcal: number(match[1]!), kj: number(match[2]!) } : null;
}
const shownKcal = () => shownEnergy()?.kcal ?? null;
/** The whole line, to compare. */
const shownLine = () => (shownEnergy() === null ? null : text("energy-main"));

/**
 * `true` if every condition holds, else the names of those that fail: no
 * body data and no energy number go into the report.
 */
function verdict(conditions: Record<string, boolean>): true | string[] {
  const failed = Object.entries(conditions)
    .filter(([, holds]) => !holds)
    .map(([name]) => name);
  return failed.length === 0 || failed;
}

/**
 * The tab "Abschnitte": each section that is no rest ends with the energy the
 * core has for it at the same position, a rest has none.
 */
async function sectionsEnergy(tours: ToursPanel, id: string): Promise<unknown> {
  clickElement(el("tab-button-sections"));
  await until("sections shown", () => !el("tab-sections").hidden);
  const detail = await api.trackDetail(id);
  const rows = [...document.querySelectorAll<HTMLElement>("#tab-sections li")];
  const kcal = t("energy.section", { kcal: "\u0000" }).split("\u0000")[1]!;
  const lined = detail.sections.map((section, position) => {
    const meta = rows[position]?.querySelector(".meta")?.textContent ?? "";
    const value = detail.energy.sections[position];
    if (section.reason === "rest") return value === null && !meta.includes(kcal);
    return (
      rows[position]?.dataset.index === String(section.index) &&
      value !== null &&
      value !== undefined &&
      meta.endsWith(` · ${t("energy.section", { kcal: whole(value) })}`)
    );
  });
  const result = verdict({
    same_count: rows.length === detail.sections.length && detail.energy.sections.length === detail.sections.length,
    has_rest: detail.sections.some((section) => section.reason === "rest"),
    ...Object.fromEntries(lined.map((holds, position) => [`section_${position}`, holds])),
  });
  clickElement(el("tab-button-photos"));
  await until("tour shown", () => tours.selected()?.record.id === id);
  return result;
}

/**
 * Values computed in the background end with `stats:changed`: the open tour is
 * read again, so that one waiting with "wird berechnet" gets its number
 * without being opened anew. Told as Base tells it, to the same listeners.
 */
async function statsChangedRereads(tours: ToursPanel, id: string): Promise<unknown> {
  const before = tours.selected();
  await emit("stats:changed", null);
  await until("tour read again", () => tours.selected() !== before && tours.selected()?.record.id === id);
  return verdict({ same_tour: tours.selected()?.record.id === id, number: shownKcal() !== null });
}

/** The package's tour, open, with "Alle Werte" unfolded by a click. */
async function openPackageTour(tours: ToursPanel): Promise<string> {
  await openView("tours");
  await until("tour listed", () =>
    [...document.querySelectorAll<HTMLElement>("#track-list li[data-id]")].some(
      (row) => tours.item(row.dataset.id!)?.record.name === TOUR_NAME,
    ),
  );
  const row = [...document.querySelectorAll<HTMLElement>("#track-list li[data-id]")].find(
    (one) => tours.item(one.dataset.id!)?.record.name === TOUR_NAME,
  )!;
  const id = row.dataset.id!;
  if (tours.selected()?.record.id !== id || el("track-detail").hidden) await openTour(id);
  await until("tour shown", () => tours.selected()?.record.id === id);
  const all = el<HTMLDetailsElement>("track-all");
  if (!all.open) clickElement(all.querySelector("summary")!);
  await until("all values open", () => all.open);
  return id;
}

/** The page "Körperdaten" through its row in "Einstellungen", as a user opens it. */
async function openBodyPage(): Promise<void> {
  await openSection("body");
  await until("body block on its page", () => el("view-body").contains(el("body-block")) && shown("body-save"));
}

/** Types into the fields of the block and clicks "Speichern". */
function saveBody(values: Partial<Record<"body-birth-year" | "body-height" | "body-weight", string>>): void {
  for (const [id, typed] of Object.entries(values)) typeInto(el<HTMLInputElement>(id), typed);
  clickElement(el("body-save"));
}

/**
 * Imports the package and goes with real mouse and keyboard events through
 * the body data and the energy of its tour: missing, a refused height, the
 * number with "ca.", the extra load up, back and refused, a later weight that
 * leaves the tour alone, and after loading the page again what was stored.
 */
export async function bodySelfTest(tours: ToursPanel, body: BodyForm, zip: string): Promise<void> {
  const kept = sessionStorage.getItem(RELOAD_KEY);
  if (kept !== null) {
    sessionStorage.removeItem(RELOAD_KEY);
    await afterReload(tours, JSON.parse(kept) as Kept);
    return;
  }
  const report: Record<string, unknown> = {};
  const run = checksInto(report);
  const asked: string[] = [];
  tours.autoConfirm = (question) => {
    asked.push(question);
    return false;
  };
  try {
    await openView("tours");
    await tours.importPaths([zip]);
    report.imported = asked.length === 0 || asked;
    let id = await openPackageTour(tours);

    await run("no_body", async () => {
      await until("energy line", () => shown("energy-row"));
      return verdict({
        link: shown("energy-body") && text("energy-body") === t("energy.no_body"),
        no_number: !shown("energy-main"),
        load_row: shown("energy-load-row"),
        load_label: el<HTMLInputElement>("energy-load").labels?.[0]?.textContent === t("energy.load"),
      });
    });

    await run("link_opens_body", async () => {
      clickElement(el("energy-body"));
      await until("body page", () => !el("view-body").hidden);
      return verdict({
        title: text("view-title") === t("title.body"),
        in_page: el("view-body").contains(el("body-block")),
        focus: document.activeElement?.id === "body-sex",
        sync: text("body-sync") === t("body.sync.device_only"),
        bike_default: value("body-bike") === "14",
        one_primary: visiblePrimaries().map((button) => button.id).join() === "body-save",
      });
    });

    await run("height_30_refused", async () => {
      saveBody({ "body-birth-year": "1985", "body-height": "30", "body-weight": "64,5" });
      await until("error shown", () => shown("body-error"));
      const height = el<HTMLInputElement>("body-height");
      const state = await api.bodyState();
      return verdict({
        error_text: text("body-error") === t("error.body_height"),
        value_not_named: !text("body-error").includes("30"),
        kept: height.value === "30",
        invalid: height.getAttribute("aria-invalid") === "true",
        described: height.getAttribute("aria-describedby") === "body-error",
        labelled: height.labels?.length === 1,
        nothing_stored: state.fields === null,
      });
    });

    await run("saved_device_only", async () => {
      saveBody({ "body-height": "168" });
      await untilCore("body data stored", async () => (await api.bodyState()).complete);
      await until("error gone", () => !shown("body-error"));
      return verdict({
        sync: text("body-sync") === t("body.sync.device_only"),
        valid: el("body-height").getAttribute("aria-invalid") === null,
        row: text("settings-body-value") === t("body.sync.device_only"),
        layout: layoutProblems().length === 0,
      });
    });

    id = await openPackageTour(tours);
    let line: string | null = null;
    await run("energy_shown", async () => {
      await until("energy number", () => shownKcal() !== null, 60_000);
      const kcal = shownKcal();
      line = shownLine();
      const sub = text("energy-sub");
      return verdict({
        number: kcal !== null && kcal > 0,
        rounded_to_10: kcal !== null && kcal % 10 === 0,
        net: sub.startsWith(t("energy.net")),
        gross: sub.includes(t("energy.gross", { kcal: "\u0000" }).split("\u0000")[0]!),
        no_link: !shown("energy-body"),
      });
    });

    await run("sections_energy", () => sectionsEnergy(tours, id));

    await run("stats_changed_rereads", () => statsChangedRereads(tours, id));

    // kcal are rounded to 10, kJ finer: on this short tour 10 kg may leave the kcal as they are, never the kJ.
    let loaded: string | null = null;
    await run("load_raises", async () => {
      const before = shownEnergy();
      typeInto(el<HTMLInputElement>("energy-load"), "10");
      pressKey("Enter");
      await until("load stored", () => tours.selected()?.record.extra_load_g === 10_000);
      await until("number changed", () => shownLine() !== line);
      loaded = shownLine();
      const after = shownEnergy();
      return verdict({
        shown: before !== null && after !== null,
        kj_up: before !== null && after !== null && after.kj > before.kj,
        kcal_not_down: before !== null && after !== null && after.kcal >= before.kcal,
        rounded_to_10: after !== null && after.kcal % 10 === 0,
      });
    });

    await run("load_empty_restores", async () => {
      const field = el<HTMLInputElement>("energy-load");
      typeInto(field, "");
      // Leaving the field stores it, as Enter does; the event comes as the browser sends it on leaving.
      el("track-name").focus();
      field.dispatchEvent(new Event("change", { bubbles: true }));
      await until("load gone", () => tours.selected()?.record.extra_load_g === null);
      await until("number back", () => shownLine() === line);
      return verdict({ number_back: shownLine() === line, field_empty: field.value === "" });
    });

    await run("load_101_refused", async () => {
      const field = el<HTMLInputElement>("energy-load");
      typeInto(field, "101");
      pressKey("Enter");
      await until("error shown", () => shown("energy-load-error"));
      const stored = (await api.trackDetail(id)).record.extra_load_g;
      return verdict({
        error_text: text("energy-load-error") === t("error.body_extra_load"),
        kept: field.value === "101",
        invalid: field.getAttribute("aria-invalid") === "true",
        described: field.getAttribute("aria-describedby")?.split(" ").includes("energy-load-error") === true,
        nothing_stored: stored === null,
        number_unchanged: shownLine() === line,
      });
    });

    // Back to 10 kg for the reload at the end.
    typeInto(el<HTMLInputElement>("energy-load"), "10");
    pressKey("Enter");
    await until("load stored again", () => tours.selected()?.record.extra_load_g === 10_000);
    await until("error gone", () => !shown("energy-load-error"));
    await until("number with the load", () => shownLine() === loaded);

    await run("later_weight_leaves_tour", async () => {
      // The package's tour lies after today: a weight from the day after it is one "today" for a tour older than today.
      const start = tours.selected()!.record.started_at_ms!;
      const later = new Date(start + 2 * 86_400_000);
      body.now = () => later;
      await openBodyPage();
      saveBody({ "body-weight": "70" });
      await untilCore("weight 70 stored", async () => (await api.bodyState()).fields?.weight_kg === 70);
      body.now = () => new Date();
      await openPackageTour(tours);
      // The page reads the tour again after `body:changed`; the core's number is the one to match.
      const core = (await api.trackDetail(id)).energy;
      const coreLine = t("energy.value", { kcal: whole(core.net_kcal ?? 0), kj: whole(core.net_kj ?? 0) });
      await until("tour read again", () => shownLine() === coreLine);
      return verdict({
        core_unchanged: coreLine === loaded,
        shown_unchanged: shownLine() === loaded,
        weight_shown: value("body-weight") === "70",
      });
    });

    report.ok_before_reload = Object.values(report).every((one) => one === true);
    sessionStorage.setItem(RELOAD_KEY, JSON.stringify({ report, id, line: loaded ?? "" } satisfies Kept));
    location.reload();
    return;
  } catch (e) {
    report.ok = false;
    report.error = String(e);
    report.message = text("message");
  }
  await api.probeReport(report);
}

/** After loading the page again: the body data and the extra load are still there. */
async function afterReload(tours: ToursPanel, kept: Kept): Promise<void> {
  const { report } = kept;
  const run = checksInto(report);
  try {
    await run("kept_after_reload", async () => {
      await openBodyPage();
      await until("body data read", () => value("body-birth-year") !== "");
      const fields = verdict({
        birth: value("body-birth-year") === "1985",
        height: value("body-height") === "168",
        weight: value("body-weight") === "70",
        bike: value("body-bike") === "14",
        sync: text("body-sync") === t("body.sync.device_only"),
      });
      await openPackageTour(tours);
      await until("energy number", () => shownKcal() !== null, 30_000);
      const tour = verdict({ load: value("energy-load") === "10", line: shownLine() === kept.line });
      return (fields === true && tour === true) || { fields, tour };
    });
    report.ok = Object.entries(report).every(([, one]) => one === true);
  } catch (e) {
    report.ok = false;
    report.error = String(e);
    report.message = text("message");
  }
  await api.probeReport(report);
}
