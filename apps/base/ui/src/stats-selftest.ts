/**
 * OUTDOOR_SELFTEST_STATS=<tour package>;<folder>: the page "Statistik", see
 * `statsSelfTest`. The package is `fixtures/tours/zugspitze-mini.zip`, the
 * folder `fixtures/flights`.
 */
import { emit } from "@tauri-apps/api/event";
import { api, type Activity } from "./api";
import { todayStartMs } from "./body-logic";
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
import { day, type ToursPanel } from "./tours";
import { beginOf } from "./tour-filter";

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

/**
 * Chooses in a select with real mouse events: a click on it, then the value
 * and `change`, as the list a select opens is no part of the page.
 */
function pick(select: HTMLSelectElement, value: string): void {
  clickElement(select);
  select.focus();
  select.value = value;
  select.dispatchEvent(new Event("input", { bubbles: true }));
  select.dispatchEvent(new Event("change", { bubbles: true }));
}

/** The text of a message before the part that `value` fills in, e.g. "davor: ". */
const textBefore = (text: (value: string) => string) => text("\u0000").split("\u0000")[0]!;
/** The text of a message after the part that `value` fills in, e.g. " Startwert". */
const textAfter = (text: (value: string) => string) => text("\u0000").split("\u0000")[1]!;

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
/** The distance in the line of a sport, in km; `null` without that line. */
const sportDistance = (activity: Activity): number | null => {
  const row = all("#stats-sports li").find((one) => one.querySelector(".stats-sport-name")?.textContent === t(`activity.${activity}`));
  if (!row) return null;
  // "{time} · {distance} · ↑ {ascent} · ↓ {descent}"
  const facts = (row.querySelector(".stats-sport-facts")?.textContent ?? "").split(" · ");
  const [number = "", unit = ""] = (facts[1] ?? "").split(" ");
  return unit === "km" ? parsed(number) : NaN;
};
/** The kcal in "ca. 1.200 kcal" as the page writes an energy, 0 for "unter 10 kcal"; `null` for anything else. */
function kcalOf(shown: string): number | null {
  if (shown === t("energy.below")) return 0;
  const before = textBefore((kcal) => t("energy.section", { kcal }));
  const after = textAfter((kcal) => t("energy.section", { kcal }));
  if (!shown.startsWith(before) || !shown.endsWith(after)) return null;
  const number = parsed(shown.slice(before.length, shown.length - after.length));
  return Number.isFinite(number) ? number : null;
}
/** The energy at the end of the line of a sport ("… · ca. 1.200 kcal"), in kcal; `null` without it. */
const sportEnergy = (row: Element): number | null =>
  kcalOf((row.querySelector(".stats-sport-facts")?.textContent ?? "").split(" · ").pop() ?? "");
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
    const first = all("#track-tiles .zg-tile").find(
      (one) => one.querySelector(".zg-tile-label")?.textContent === t("tours.tile.distance"),
    );
    const part = (selector: string) => first?.querySelector(selector)?.textContent ?? "";
    const shown = `${part(".zg-tile-value")} ${part(".zg-tile-unit")}`;
    const [, number = "", unit = ""] = /^(\S+)\s+(\S+)/.exec(shown.trim()) ?? [];
    out.push(unit === "km" ? parsed(number) : unit === "m" ? parsed(number) / 1000 : NaN);
  }
  await backToList();
  return out;
}

/**
 * The line "Energie" of each tour (not flight) as its open view shows it: the
 * kcal of "ca. 410 kcal · 1.720 kJ", `null` for a tour without a number.
 */
async function listedEnergies(tours: ToursPanel): Promise<(number | null)[]> {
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
  const out: (number | null)[] = [];
  for (const id of ids) {
    await openTour(id);
    await until("tour shown", () => tours.selected()?.record.id === id);
    await until("energy computed", () => text("energy-main") !== t("energy.waiting"), 30_000);
    const shown = el("energy-row").hidden || el("energy-main").hidden ? "" : text("energy-main");
    // "ca. 410 kcal · 1.720 kJ": the kcal are the first part.
    out.push(kcalOf(shown.split(" · ")[0] ?? ""));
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

    await run("energy_without_body", async () => {
      // Still "Gesamt": no body data saved yet.
      const shown = tileValue(t("statistics.tile.energy"));
      const notes = tileNotes(t("statistics.tile.energy"));
      const labels = tileLabels();
      const right =
        shown.value === "–" &&
        shown.unit === "" &&
        notes.join("|") === [t("energy.net"), t("energy.no_body")].join("|") &&
        labels.indexOf(t("statistics.tile.energy")) === labels.indexOf(t("statistics.tile.tours")) + 1 &&
        all("#stats-sports li").every((row) => sportEnergy(row) === null);
      return right || { shown, notes, labels };
    });

    await run("weeks", async () => {
      await answered(period("weeks"), "4 Wochen");
      const notes = tileNotes(t("statistics.tile.distance"));
      const right =
        columns() === 28 &&
        el("stats-year-prev").hidden === true &&
        notes.length === 1 &&
        notes[0]!.startsWith(textBefore((value) => t("statistics.previous.weeks", { value })));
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
        tileNotes(t("statistics.tile.distance"))[0]?.startsWith(
          textBefore((value) => t("statistics.previous.year", { year: 2023, value })),
        ) === true;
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

    // A tour of this summer with an energy well above 10 kcal: the package's tour lies after the bars of "Gesamt",
    // the tour of 2024 is too short. Imported only here, so that the counts of the steps before stay.
    await openView("tours");
    await tours.importPaths([zip.replace(/tours[\\/][^\\/]+$/, "gpx/real/tour_sylvensteinsee.gpx")]);
    await run("energy_with_body", async () => {
      // The values of the body data self-test; the weight is valid from today on.
      await api.bodySave(
        { sex: "unspecified", birth_year: 1985, height_cm: 168, bike_kg: 0, weight_kg: 64.5 },
        todayStartMs(new Date()),
      );
      const energies = await listedEnergies(tours);
      await wholeTours();
      await until("values computed", () => el("stats-waiting").hidden === true, 60_000);
      // "ca. 1.200": the tile has a number.
      const about = textBefore((value) => t("statistics.tile.energy.about", { value }));
      await until("energy shown", () => tileValue(t("statistics.tile.energy")).value.startsWith(about), 30_000);
      const shown = tileValue(t("statistics.tile.energy"));
      const known = energies.filter((one): one is number => one !== null);
      const sum = known.reduce((total, one) => total + one, 0);
      // Each tour and the sum are rounded by the core: one rounding step per further tour.
      const slack = 10 * Math.max(known.length - 1, 0);
      const missing = energies.length - known.length;
      const notes = tileNotes(t("statistics.tile.energy"));
      const right =
        period("all").getAttribute("aria-selected") === "true" &&
        known.length >= 1 &&
        shown.unit === "kcal" &&
        Math.abs(parsed(shown.value.slice(about.length)) - sum) <= slack &&
        notes[0] === t("energy.net") &&
        !notes.includes(t("energy.no_body")) &&
        (missing === 0
          ? notes.length === 1
          : notes[1] ===
            (missing === 1
              ? t("statistics.energy.missing.one")
              : t("statistics.energy.missing.many", { count: missing })));
      return right || { energies, shown, notes };
    });

    await run("metric_energy", async () => {
      const button = document.querySelector<HTMLElement>('#stats-metric button[data-metric="energy"]')!;
      await answered(button, "Energie");
      const chosen = all("#stats-metric button")
        .filter((one) => one.getAttribute("aria-selected") === "true")
        .map((one) => one.textContent);
      const rows = all("#stats-sports li").map((row) => ({
        name: row.querySelector(".stats-sport-name")?.textContent ?? "",
        kcal: sportEnergy(row),
      }));
      const highest = Math.max(...rows.map((row) => row.kcal ?? 0));
      const right =
        chosen.join() === t("statistics.metric.energy") &&
        filledBars() >= 1 &&
        rows.length > 0 &&
        rows[0]!.kcal !== null &&
        rows[0]!.kcal === highest;
      // Back to the distance, which the steps after it expect.
      await answered(document.querySelector<HTMLElement>('#stats-metric button[data-metric="distance"]')!, "Distanz");
      return right || { chosen, bars: filledBars(), rows };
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
      // A click on a measure of the tours meanwhile is ignored: it belongs to the numbers still shown.
      clickElement(document.querySelector<HTMLElement>('#stats-metric button[data-metric="time"]')!);
      // Until the answer is there, everything stays that of the tours.
      const meanwhile = {
        distance: document.querySelector('#stats-metric button[data-metric="distance"]')?.getAttribute("aria-selected"),
        marked: tab.getAttribute("aria-selected"),
        disclaimer: disclaimerShown(),
        metrics: metrics().length,
        same_tiles: el("stats-tiles").firstElementChild === before,
      };
      await until("Flüge", () => tileLabels().includes(t("statistics.tile.sites")));
      const after = { disclaimer: disclaimerShown(), metrics: metrics().length, labels: tileLabels() };
      const right =
        meanwhile.marked === "true" &&
        meanwhile.distance === "true" &&
        !meanwhile.disclaimer &&
        meanwhile.metrics === 4 &&
        meanwhile.same_tiles &&
        after.disclaimer &&
        text("stats-disclaimer") === t("statistics.flights.disclaimer") &&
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
      // "Startwert": what both notes of the start value say after their number.
      const mark = textAfter((count) => t("statistics.tile.start_flights", { count })).trim();
      const right =
        whole.tab === "true" &&
        whole.value === String(listed) &&
        whole.time.includes(t("statistics.tile.start_time", { value: "2:30 h" })) &&
        year.year === String(now.getFullYear()) &&
        !year.notes.includes(note) &&
        mark !== "" &&
        year.notes.every((one) => !one.includes(mark));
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
      const right = meanwhile.disclaimer && meanwhile.metrics === 2 && !after.disclaimer && after.metrics === 4;
      return right || { meanwhile, after };
    });

    await run("record_opens_flight", async () => {
      const { records } = await api.flightStatistics(recordsQuery);
      const altitude = records.find((one) => one.kind === "altitude");
      const expected = altitude?.flight;
      const button = record(t("statistics.record.altitude"));
      if (!button || !expected) return { button: button !== null, expected: expected ?? null };
      // The flight's day before its site, as the list has the day.
      const item = tours.item(expected);
      const date = item ? day(beginOf(item)) : "";
      const site = altitude.label.trim();
      const name = date && site ? t("statistics.record.flight_name", { date, site }) : date || site;
      const shown = button.querySelector(".stats-record-value")?.textContent ?? "";
      if (!name || !shown.endsWith(` · ${name}`)) return { shown, name };
      clickElement(button);
      await until("flight opened", () => !el("view-tours").hidden && tours.selected()?.record.id === expected);
      return !el("track-detail").hidden || "detail hidden";
    });

    await run("section_sport", () => sectionSport(tours));
    await run("tour_sport", () => tourSport(tours));
    await run("account_change_resets", accountChangeResets);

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

/**
 * An account change while the page shows "Flüge" of "Gesamt": the numbers go
 * at once, and the page comes back with "Touren" of this year. Without a
 * server the change is announced as Base does it, to the same entries.
 */
async function accountChangeResets(): Promise<unknown> {
  await openView("stats");
  await until("statistics shown", () => tileLabels().length > 0);
  if (el("stats-tab-flights").getAttribute("aria-selected") !== "true") {
    await answered(el("stats-tab-flights"), "Flüge");
  }
  if (period("all").getAttribute("aria-selected") !== "true") await answered(period("all"), "Gesamt");
  const shown = { labels: tileLabels(), tab: el("stats-tab-flights").getAttribute("aria-selected") };
  let hidden = false;
  // What the tile "Energie" shows while the numbers are gone: nothing of the last account may stay.
  const energyWhileHidden: string[] = [];
  const watch = new MutationObserver(() => {
    if (!el("stats-body").hidden) return;
    hidden = true;
    energyWhileHidden.push(tileValue(t("statistics.tile.energy")).value);
  });
  watch.observe(el("stats-body"), { attributes: true, attributeFilter: ["hidden"] });
  const before = el("stats-tiles").firstElementChild;
  try {
    await emit("account-changed", await api.accountOverview());
    await until("the numbers after the change", () => {
      const first = el("stats-tiles").firstElementChild;
      return first !== null && first !== before && !el("stats-body").hidden;
    });
  } finally {
    watch.disconnect();
  }
  const chosen = (selector: string) =>
    all(selector)
      .filter((one) => one.getAttribute("aria-selected") === "true")
      .map((one) => one.dataset.period ?? one.id);
  const after = {
    tabs: chosen("#stats-tabs button"),
    period: chosen("#stats-period button[data-period]"),
    year: shownYear(),
    labels: tileLabels(),
    metrics: all("#stats-metric button")
      .filter((one) => one.getAttribute("aria-selected") === "true")
      .map((one) => one.dataset.metric ?? ""),
  };
  const right =
    shown.tab === "true" &&
    shown.labels.includes(t("statistics.tile.sites")) &&
    hidden &&
    after.tabs.join() === "stats-tab-tours" &&
    after.period.join() === "year" &&
    after.year === String(new Date().getFullYear()) &&
    after.labels.includes(t("statistics.tile.distance")) &&
    energyWhileHidden.every((value) => value === "") &&
    // The measure of the tours stays one of its four.
    after.metrics.length === 1 &&
    ["time", "distance", "ascent", "energy"].includes(after.metrics[0]!);
  return right || { shown, hidden, energyWhileHidden, after };
}

/** The id of the package's tour, which has a rest between two sections. */
function packageTour(tours: ToursPanel): string | null {
  const row = all("#track-list li[data-id]").find((one) => tours.item(one.dataset.id!)?.record.name === "Zugspitze mini");
  return row?.dataset.id ?? null;
}

/** The choices of sport of the sections, by index. */
const sectionChoices = () => all<HTMLSelectElement>("#tab-sections select");
const chosenText = (select: HTMLSelectElement | null | undefined) => select?.selectedOptions[0]?.textContent ?? "";

/** "Gesamt" of "Touren" on the page "Statistik", as it is drawn after the answer. */
async function wholeTours(): Promise<void> {
  await openView("stats");
  await until("statistics shown", () => tile(t("statistics.tile.distance")) !== null || tileLabels().length > 0);
  if (el("stats-tab-tours").getAttribute("aria-selected") !== "true") await answered(el("stats-tab-tours"), "Touren");
  if (period("all").getAttribute("aria-selected") !== "true") await answered(period("all"), "Gesamt");
  await until("tours shown", () => tileLabels().includes(t("statistics.tile.distance")));
}

/**
 * The last section of the package's tour becomes "Rad" in the tab
 * "Abschnitte"; the statistics then have its distance under "Rad" and less
 * under "Wandern".
 */
async function sectionSport(tours: ToursPanel): Promise<unknown> {
  await wholeTours();
  const hikeBefore = sportDistance("hike");
  // The bike tour imported for the energy is there already.
  const bikeBefore = sportDistance("bike") ?? 0;
  await openView("tours");
  await backToList();
  choose("tour-kind", "all");
  choose("tour-period", "all");
  const id = packageTour(tours);
  if (!id) return "package tour not listed";
  await openTour(id);
  await until("tour shown", () => tours.selected()?.record.id === id);
  clickElement(el("tab-button-sections"));
  await until("sections shown", () => !el("tab-sections").hidden && sectionChoices().length > 0);
  const detail = tours.selected()!;
  const last = detail.sections[detail.sections.length - 1]!;
  const rests = all("#tab-sections li .name").filter((name) => !(name instanceof HTMLSelectElement));
  const choice = () => el("tab-sections").querySelector<HTMLSelectElement>(`select[data-index="${last.index}"]`);
  const start = {
    choices: sectionChoices().length,
    rests: rests.map((rest) => rest.textContent),
    head: chosenText(el<HTMLSelectElement>("track-activity")),
    enabled: !choice()?.disabled,
  };
  pick(choice()!, "bike");
  const locked = sectionChoices().every((one) => one.disabled) && el<HTMLSelectElement>("track-activity").disabled;
  await until("section changed", () => tours.selected()?.sections.find((one) => one.index === last.index)?.activity === "bike");
  await until("choices free again", () => sectionChoices().every((one) => !one.disabled));
  const shown = {
    section: chosenText(choice()),
    head: chosenText(el<HTMLSelectElement>("track-activity")),
    first: chosenText(sectionChoices()[0]),
  };
  await wholeTours();
  const distance = last.stats.distance_m / 1000;
  await until("bike in the sports", () => (sportDistance("bike") ?? 0) > bikeBefore);
  const bikeAll = sportDistance("bike");
  const bike = bikeAll === null ? null : bikeAll - bikeBefore;
  const hike = sportDistance("hike");
  const right =
    start.choices === 2 &&
    start.rests.join() === t("tours.rest") &&
    start.head === t("activity.hike") &&
    start.enabled &&
    locked &&
    shown.section === t("activity.bike") &&
    // Sections of two sports: the tour's choice shows that, so that choosing any sport is a change.
    shown.head === t("tours.activity_mixed") &&
    shown.first === t("activity.hike") &&
    hikeBefore !== null &&
    bike !== null &&
    // Two rounded numbers apart: up to 0.05 km each.
    Math.abs(bike - distance) <= 0.1 &&
    (hike === null || Math.abs(hike - (hikeBefore - distance)) <= 0.1);
  return right || { start, locked, shown, distance, hikeBefore, bikeBefore, bike, hike };
}

/** The whole tour becomes "Skitour" with the choice in its head: every section but the rest has it. */
async function tourSport(tours: ToursPanel): Promise<unknown> {
  await openView("tours");
  const id = packageTour(tours) ?? tours.selected()?.record.id;
  if (!id) return "package tour not listed";
  if (tours.selected()?.record.id !== id) await openTour(id);
  await until("tour shown", () => tours.selected()?.record.id === id);
  clickElement(el("tab-button-sections"));
  pick(el<HTMLSelectElement>("track-activity"), "ski_tour");
  await until("tour changed", () => tours.selected()?.record.activity === "ski_tour");
  await until("choices free again", () => !el<HTMLSelectElement>("track-activity").disabled);
  const detail = tours.selected()!;
  const shown = {
    head: chosenText(el<HTMLSelectElement>("track-activity")),
    sections: sectionChoices().map(chosenText),
    stored: detail.sections.map((section) => (section.reason === "rest" ? "rest" : section.activity)),
    hint: el("track-activity-hint").hidden,
  };
  const right =
    shown.head === t("activity.ski_tour") &&
    shown.sections.length === 2 &&
    shown.sections.every((one) => one === t("activity.ski_tour")) &&
    shown.stored.join() === "ski_tour,rest,ski_tour" &&
    shown.hint;
  return right || shown;
}
