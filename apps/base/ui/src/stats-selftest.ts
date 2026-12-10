/**
 * OUTDOOR_SELFTEST_STATS=<tour package>;<folder>: the page "Statistik", see
 * `statsSelfTest`. The package is `fixtures/tours/zugspitze-mini.zip`, the
 * folder `fixtures/flights`.
 */
import { api } from "./api";
import {
  backToList,
  checksInto,
  clickElement,
  layoutProblems,
  openTour,
  openView,
  text,
  until,
  untilCore,
} from "./diagnostics";
import { t } from "./i18n";
import { queryFor } from "./stats-periods";
import type { ToursPanel } from "./tours";

const FILES = ["damaged.igc", "gaggle.igc", "second.igc", "sky.igc", "sky-no-takeoff.igc"];

const el = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const all = <T extends Element = HTMLElement>(selector: string) => [...document.querySelectorAll<T>(selector)];

/** Chooses a value as the user does; the list of a select is no part of the page. */
function choose(id: string, value: string): void {
  const field = el<HTMLInputElement | HTMLSelectElement>(id);
  field.value = value;
  field.dispatchEvent(new Event("input", { bubbles: true }));
  field.dispatchEvent(new Event("change", { bubbles: true }));
}

/** A number as the page writes it ("1.640", "12,3"); `NaN` if it is none. */
function parsed(value: string): number {
  return Number(value.replace(/\./g, "").replace(",", ".").replace("–", "0"));
}

const tile = (label: string) =>
  all("#stats-tiles .zg-tile").find((one) => one.querySelector(".zg-tile-label")?.textContent === label) ?? null;
/** Number and unit of a tile as shown, apart. */
const tileValue = (label: string) => ({
  value: tile(label)?.querySelector(".zg-tile-value")?.textContent ?? "",
  unit: tile(label)?.querySelector(".zg-tile-unit")?.textContent ?? "",
});
const tileNotes = (label: string) =>
  all(".stats-tile-note")
    .filter((note) => tile(label)?.contains(note))
    .map((note) => note.textContent ?? "");
const tileLabels = () => all("#stats-tiles .zg-tile-label").map((label) => label.textContent ?? "");
/** Columns of the chart, and the bars in them higher than 0. */
const columns = () => all<SVGGElement>("#stats-chart > g").length;
const filledBars = () =>
  all<SVGRectElement>("#stats-chart rect.zg-bars-bar").filter((bar) => Number(bar.getAttribute("height")) > 0).length;
const sports = () => all("#stats-sports .stats-sport-name").map((name) => name.textContent ?? "");
const metrics = () => all<HTMLButtonElement>("#stats-metric button").map((button) => button.textContent ?? "");
const period = (kind: string) => document.querySelector<HTMLElement>(`#stats-period button[data-period="${kind}"]`)!;
const record = (label: string) =>
  all("#stats-records button.stats-record").find((one) => one.querySelector(".stats-record-label")?.textContent === label) ?? null;
const shownYear = () => text("stats-period-year");
const disclaimerShown = () => !el("stats-disclaimer").hidden;

/** Clicks and waits until the numbers of the answer are drawn (the tiles are made anew). */
async function answered(target: HTMLElement, what: string): Promise<void> {
  const before = el("stats-tiles").firstElementChild;
  clickElement(target);
  await until(what, () => {
    const first = el("stats-tiles").firstElementChild;
    return first !== null && first !== before;
  });
}

/** The distance of each tour (not flight) as its open view shows it, in km. */
async function listedDistances(tours: ToursPanel): Promise<number[]> {
  await openView("tours");
  choose("tour-kind", "all");
  choose("tour-period", "all");
  await backToList();
  const ids = all("#track-list li[data-id]")
    .map((row) => row.dataset.id!)
    .filter((id) => {
      const item = tours.item(id);
      return item !== null && item.flight === null && item.record.activity !== "flight";
    });
  const out: number[] = [];
  for (const id of ids) {
    await openTour(id);
    await until("tour shown", () => tours.selected()?.record.id === id);
    const first = document.querySelector<HTMLElement>("#track-tiles .zg-tile");
    const part = (selector: string) => first?.querySelector(selector)?.textContent ?? "";
    const shown = `${part(".zg-tile-value")} ${part(".zg-tile-unit")}`;
    const [, number = "", unit = ""] = /^(\S+)\s+(\S+)/.exec(shown.trim()) ?? [];
    out.push(unit === "km" ? parsed(number) : unit === "m" ? parsed(number) / 1000 : NaN);
  }
  await backToList();
  return out;
}

/** The flights of the total line of the list (filter "Flüge", period "Alle"). */
async function listedFlights(): Promise<number> {
  await openView("tours");
  await backToList();
  choose("tour-kind", "flight");
  choose("tour-period", "all");
  await until("total line", () => !el("flight-total").hidden);
  return parseInt(text("flight-total-text"), 10);
}

/**
 * Imports the package, a GPX file of an earlier year and the flights, opens
 * "Statistik" with a click in the rail, and goes with real mouse events
 * through periods, measures, records and the tab "Flüge", comparing with what
 * "Touren" shows. `true` for every check, or what was found.
 */
export async function statsSelfTest(tours: ToursPanel, spec: string): Promise<void> {
  const report: Record<string, unknown> = {};
  const run = checksInto(report);
  const [zip = "", dir = ""] = spec.split(";");
  // A tour of 2024 next to that of the package (15 January 2027): a year of its own before this one.
  const gpx = zip.replace(/tours[\\/][^\\/]+$/, "gpx/synthetic_two_segments.gpx");
  const asked: string[] = [];
  tours.autoConfirm = (question) => {
    asked.push(question);
    return false;
  };
  const now = new Date();
  const recordsQuery = queryFor({ kind: "all" }, "time", now, now.getFullYear());
  try {
    await openView("tours");
    await tours.importPaths([zip]);
    await tours.importPaths([gpx]);
    await tours.importPaths(FILES.map((name) => `${dir}/${name}`));
    report.imported = asked.length === 0 || asked;
    const distances = await listedDistances(tours);

    await openView("stats");
    await until("statistics shown", () => tile(t("statistics.tile.distance")) !== null);
    // Values of the terrain come in the background.
    await until("values computed", () => el("stats-waiting").hidden === true, 60_000);

    await run("opened", async () => {
      const chosen = all("#stats-tabs button")
        .filter((one) => one.getAttribute("aria-selected") === "true")
        .map((one) => one.id);
      const right =
        chosen.join() === "stats-tab-tours" &&
        period("year").getAttribute("aria-selected") === "true" &&
        shownYear() === String(now.getFullYear()) &&
        !el("stats-tab-flights").hidden &&
        !disclaimerShown();
      return right || { chosen, year: shownYear(), disclaimer: disclaimerShown() };
    });

    await run("all_filled", async () => {
      await answered(period("all"), "Gesamt");
      const distance = tileValue(t("statistics.tile.distance"));
      const sum = distances.reduce((total, one) => total + one, 0);
      // The tile rounds to 0.1 km (whole from 100 km), each tour to 0.01 km.
      const slack = (sum < 100 ? 0.05 : 0.5) + 0.005 * distances.length;
      const years = now.getFullYear() - 2024 + 1;
      const right =
        distances.length === 2 &&
        distances.every((one) => Number.isFinite(one) && one > 0) &&
        distance.unit === "km" &&
        Math.abs(parsed(distance.value) - sum) <= slack &&
        tileValue(t("statistics.tile.tours")).value === "2" &&
        tileValue(t("statistics.tile.tours")).unit === "" &&
        tileValue(t("statistics.tile.moving")).unit === "h" &&
        tileValue(t("statistics.tile.ascent")).unit === "m" &&
        // "Gesamt" has no period before it.
        tileNotes(t("statistics.tile.distance")).length === 0 &&
        el("stats-year-prev").hidden === true &&
        columns() === years &&
        filledBars() >= 1 &&
        sports().includes(t("activity.hike")) &&
        record(t("statistics.record.longest_tour")) !== null;
      return right || { distances, distance, columns: columns(), bars: filledBars(), sports: sports() };
    });

    await run("weeks", async () => {
      await answered(period("weeks"), "4 Wochen");
      const right = columns() === 28 && el("stats-year-prev").hidden === true && tileNotes(t("statistics.tile.distance")).length === 1;
      return right || { columns: columns(), notes: tileNotes(t("statistics.tile.distance")) };
    });

    await run("year_of_the_tour", async () => {
      await answered(period("year"), "this year");
      const prev = el<HTMLButtonElement>("stats-year-prev");
      const steps: string[] = [];
      while (shownYear() !== "2024" && !prev.disabled && steps.length < 10) {
        await answered(prev, "year before");
        steps.push(shownYear());
      }
      const right =
        shownYear() === "2024" &&
        prev.disabled &&
        !el<HTMLButtonElement>("stats-year-next").disabled &&
        columns() === 12 &&
        filledBars() >= 1 &&
        sports().includes(t("activity.hike")) &&
        tileValue(t("statistics.tile.tours")).value === "1" &&
        tileNotes(t("statistics.tile.distance"))[0]?.startsWith("2023: ") === true;
      return right || { steps, bars: filledBars(), sports: sports(), notes: tileNotes(t("statistics.tile.distance")) };
    });

    await run("metric_distance", async () => {
      const before = sports();
      const button = document.querySelector<HTMLElement>('#stats-metric button[data-metric="distance"]')!;
      await answered(button, "Distanz");
      const chosen = all("#stats-metric button")
        .filter((one) => one.getAttribute("aria-selected") === "true")
        .map((one) => one.textContent);
      const right =
        chosen.join() === t("statistics.metric.distance") &&
        [...sports()].sort().join() === [...before].sort().join() &&
        sports().length > 0 &&
        filledBars() >= 1 &&
        shownYear() === "2024";
      return right || { chosen, before, after: sports(), bars: filledBars() };
    });

    await run("layout", async () => {
      const problems = layoutProblems();
      return problems.length === 0 || problems;
    });

    await run("record_opens_tour", async () => {
      const { records } = await api.tourStatistics(recordsQuery);
      const expected = records.find((one) => one.kind === "longest_tour" && one.activity === null)?.tour;
      const button = record(t("statistics.record.longest_tour"));
      if (!button || !expected) return { button: button !== null, expected: expected ?? null };
      clickElement(button);
      await until("tour opened", () => !el("view-tours").hidden && tours.selected()?.record.id === expected);
      return !el("track-detail").hidden || "detail hidden";
    });

    const flightsBefore = await listedFlights();
    await openView("stats");
    await until("statistics shown", () => tile(t("statistics.tile.distance")) !== null);

    await run("tab_change_at_once", async () => {
      // The page kept the year 2024; "Gesamt" for the flights.
      await answered(period("all"), "Gesamt");
      const tab = el("stats-tab-flights");
      const before = el("stats-tiles").firstElementChild;
      clickElement(tab);
      // Until the answer is there, everything stays that of the tours.
      const meanwhile = {
        marked: tab.getAttribute("aria-selected"),
        disclaimer: disclaimerShown(),
        metrics: metrics().length,
        same_tiles: el("stats-tiles").firstElementChild === before,
      };
      await until("Flüge", () => tileLabels().includes(t("statistics.tile.sites")));
      const after = { disclaimer: disclaimerShown(), metrics: metrics().length, labels: tileLabels() };
      const right =
        meanwhile.marked === "true" &&
        !meanwhile.disclaimer &&
        meanwhile.metrics === 3 &&
        meanwhile.same_tiles &&
        after.disclaimer &&
        text("stats-disclaimer") === "Eigene Auswertung, kein amtlicher Flugnachweis" &&
        after.metrics === 2 &&
        el("stats-sports-block").hidden === true;
      return right || { meanwhile, after };
    });

    await run("flights_as_listed", async () => {
      const shown = tileValue(t("statistics.tile.flights"));
      const right =
        Number.isFinite(flightsBefore) && flightsBefore > 0 && shown.value === String(flightsBefore) && shown.unit === "";
      return right || { listed: flightsBefore, shown };
    });

    await run("start_value", async () => {
      await listedFlights();
      clickElement(el("flight-start-edit"));
      choose("flight-start-count", "10");
      choose("flight-start-time", "2:30");
      clickElement(el("flight-start-save"));
      await until("starting value saved", () => parseInt(text("flight-total-text"), 10) === flightsBefore + 10);
      await until("form closed", () => el("flight-start").hidden === true);
      const listed = parseInt(text("flight-total-text"), 10);
      await openView("stats");
      const note = t("statistics.tile.start_flights", { count: "10" });
      await until("start value shown", () => tileNotes(t("statistics.tile.flights")).includes(note));
      const whole = {
        tab: el("stats-tab-flights").getAttribute("aria-selected"),
        value: tileValue(t("statistics.tile.flights")).value,
        notes: tileNotes(t("statistics.tile.flights")),
        time: tileNotes(t("statistics.tile.flight_time")),
      };
      await answered(period("year"), "this year");
      const year = { year: shownYear(), notes: tileNotes(t("statistics.tile.flights")) };
      const right =
        whole.tab === "true" &&
        whole.value === String(listed) &&
        whole.time.includes(t("statistics.tile.start_time", { value: "2:30 h" })) &&
        year.year === String(now.getFullYear()) &&
        !year.notes.includes(note) &&
        year.notes.every((one) => !one.includes("Startwert"));
      return right || { listed, whole, year };
    });

    await run("back_to_tours_at_once", async () => {
      const tab = el("stats-tab-tours");
      clickElement(tab);
      const meanwhile = { disclaimer: disclaimerShown(), metrics: metrics().length };
      await until("Touren", () => tileLabels().includes(t("statistics.tile.distance")));
      const after = { disclaimer: disclaimerShown(), metrics: metrics().length };
      clickElement(el("stats-tab-flights"));
      await until("Flüge", () => tileLabels().includes(t("statistics.tile.sites")));
      const right = meanwhile.disclaimer && meanwhile.metrics === 2 && !after.disclaimer && after.metrics === 3;
      return right || { meanwhile, after };
    });

    await run("record_opens_flight", async () => {
      const { records } = await api.flightStatistics(recordsQuery);
      const expected = records.find((one) => one.kind === "altitude")?.flight;
      const button = record(t("statistics.record.altitude"));
      if (!button || !expected) return { button: button !== null, expected: expected ?? null };
      clickElement(button);
      await until("flight opened", () => !el("view-tours").hidden && tours.selected()?.record.id === expected);
      return !el("track-detail").hidden || "detail hidden";
    });

    // Nothing that was asked stays open in the core.
    await untilCore("start value stored", async () => (await api.toursOverview()).start_value.flights === 10);
    report.ok = Object.values(report).every((value) => value === true);
  } catch (e) {
    report.ok = false;
    report.error = String(e);
    report.message = text("message");
  }
  await api.probeReport(report);
}
