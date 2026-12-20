/**
 * OUTDOOR_SELFTEST_BODY=<tour package>: the body data and the energy of a
 * tour without an account, see `bodySelfTest`. The package is
 * `fixtures/tours/zugspitze-mini.zip`.
 */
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
      const result = {
        link: shown("energy-body") ? text("energy-body") : null,
        number: shown("energy-main"),
        load_row: shown("energy-load-row"),
        load_label: el<HTMLInputElement>("energy-load").labels?.[0]?.textContent ?? null,
      };
      const right =
        result.link === t("energy.no_body") &&
        !result.number &&
        result.load_row &&
        result.load_label === t("energy.load");
      return right || result;
    });

    await run("link_opens_body", async () => {
      clickElement(el("energy-body"));
      await until("body page", () => !el("view-body").hidden);
      const result = {
        title: text("view-title"),
        in_page: el("view-body").contains(el("body-block")),
        focus: document.activeElement?.id ?? null,
        sync: text("body-sync"),
        bike: value("body-bike"),
        primaries: visiblePrimaries().map((button) => button.id),
      };
      const right =
        result.title === t("title.body") &&
        result.in_page &&
        result.focus === "body-sex" &&
        result.sync === t("body.sync.device_only") &&
        result.bike === "14" &&
        result.primaries.join() === "body-save";
      return right || result;
    });

    await run("height_30_refused", async () => {
      saveBody({ "body-birth-year": "1985", "body-height": "30", "body-weight": "64,5" });
      await until("error shown", () => shown("body-error"));
      const height = el<HTMLInputElement>("body-height");
      const state = await api.bodyState();
      const result = {
        error: text("body-error"),
        kept: height.value,
        invalid: height.getAttribute("aria-invalid"),
        described: height.getAttribute("aria-describedby"),
        labelled: height.labels?.length ?? 0,
        stored: state.fields,
      };
      const right =
        result.error === t("error.body_height") &&
        !result.error.includes("30") &&
        result.kept === "30" &&
        result.invalid === "true" &&
        result.described === "body-error" &&
        result.labelled === 1 &&
        result.stored === null;
      return right || result;
    });

    await run("saved_device_only", async () => {
      saveBody({ "body-height": "168" });
      await untilCore("body data stored", async () => (await api.bodyState()).complete);
      await until("error gone", () => !shown("body-error"));
      const result = {
        sync: text("body-sync"),
        invalid: el("body-height").getAttribute("aria-invalid"),
        row: text("settings-body-value"),
        layout: layoutProblems(),
      };
      const right =
        result.sync === t("body.sync.device_only") &&
        result.invalid === null &&
        result.row === t("body.sync.device_only") &&
        result.layout.length === 0;
      return right || result;
    });

    id = await openPackageTour(tours);
    let kcal: number | null = null;
    let line: string | null = null;
    await run("energy_shown", async () => {
      await until("energy number", () => shownKcal() !== null, 60_000);
      kcal = shownKcal();
      line = shownLine();
      const result = { main: text("energy-main"), sub: text("energy-sub"), link: shown("energy-body") };
      const right =
        kcal !== null &&
        kcal > 0 &&
        kcal % 10 === 0 &&
        result.sub.startsWith(t("energy.net")) &&
        result.sub.includes(t("energy.gross", { kcal: "\u0000" }).split("\u0000")[0]!) &&
        !result.link;
      return right || result;
    });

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
      const right =
        before !== null && after !== null && after.kj > before.kj && after.kcal >= before.kcal && after.kcal % 10 === 0;
      return right || { before, after };
    });

    await run("load_empty_restores", async () => {
      const field = el<HTMLInputElement>("energy-load");
      typeInto(field, "");
      // Leaving the field stores it, as Enter does; the event comes as the browser sends it on leaving.
      el("track-name").focus();
      field.dispatchEvent(new Event("change", { bubbles: true }));
      await until("load gone", () => tours.selected()?.record.extra_load_g === null);
      await until("number back", () => shownLine() === line);
      return (shownLine() === line && field.value === "") || { line, now: shownLine() };
    });

    await run("load_101_refused", async () => {
      const field = el<HTMLInputElement>("energy-load");
      typeInto(field, "101");
      pressKey("Enter");
      await until("error shown", () => shown("energy-load-error"));
      const stored = (await api.trackDetail(id)).record.extra_load_g;
      const result = {
        error: text("energy-load-error"),
        kept: field.value,
        invalid: field.getAttribute("aria-invalid"),
        described: field.getAttribute("aria-describedby"),
        stored,
        number: shownLine(),
      };
      const right =
        result.error === t("error.body_extra_load") &&
        result.kept === "101" &&
        result.invalid === "true" &&
        result.described?.split(" ").includes("energy-load-error") === true &&
        result.stored === null &&
        result.number === line;
      return right || result;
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
      const result = { before: loaded, core: coreLine, shown: shownLine(), weight: value("body-weight") };
      return (result.core === loaded && result.shown === loaded && result.weight === "70") || result;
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
      const fields = {
        birth: value("body-birth-year"),
        height: value("body-height"),
        weight: value("body-weight"),
        bike: value("body-bike"),
        sync: text("body-sync"),
      };
      await openPackageTour(tours);
      await until("energy number", () => shownKcal() !== null, 30_000);
      const tour = { load: value("energy-load"), line: shownLine() };
      const right =
        fields.birth === "1985" &&
        fields.height === "168" &&
        fields.weight === "70" &&
        fields.bike === "14" &&
        fields.sync === t("body.sync.device_only") &&
        tour.load === "10" &&
        tour.line === kept.line;
      return right || { fields, tour, expected: kept.line };
    });
    report.ok = Object.entries(report).every(([, one]) => one === true);
  } catch (e) {
    report.ok = false;
    report.error = String(e);
    report.message = text("message");
  }
  await api.probeReport(report);
}
