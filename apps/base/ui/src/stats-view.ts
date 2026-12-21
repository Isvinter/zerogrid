/**
 * The page "Statistik": the tabs "Touren" and "Flüge", the choice of period
 * and the blocks of the design ("Was gezeigt wird" in
 * `docs/superpowers/specs/2026-12-10-statistik-design.md`). The core computes
 * every number; this page only asks, formats and draws, in the order the
 * core returns.
 */
import {
  api,
  type FlightRecord,
  type FlightStatistics,
  type FlightSums,
  type Ladder,
  type Milestone,
  type SportRow,
  type StatisticsExtent,
  type TourBar,
  type TourRecord,
  type TourStatistics,
  type TourSums,
} from "./api";
import { statsEnergyNotes, statsEnergyText, statsEnergyValue } from "./body-logic";
import {
  bodyWords,
  climb,
  elevation,
  elevationAmount,
  hours,
  hoursAmount,
  kilometres,
  speed,
  totalKilometres,
  totalKilometresAmount,
  whole,
  type Amount,
} from "./format";
import { t, type MessageKey } from "./i18n";
import { barHeights, renderBars } from "./stats-chart";
import { barLabels, queryFor, type Metric, type PeriodChoice } from "./stats-periods";
import { day } from "./tours";

/** What the page needs from the page around it. */
export interface StatsHost {
  /** Opens a tour in "Touren", as "Anzeigen" of a received tour does. */
  openTour(id: string): Promise<void>;
  /** Opens a flight in "Touren", as "Anzeigen" of a received flight does. */
  openFlight(id: string): Promise<void>;
  showError(e: unknown): void;
  /** The day of a tour or flight as the list has it; `null` if the list does not have it. */
  tourDay(id: string): string | null;
}

type Tab = "tours" | "flights";
/** Which value of a flight bar is drawn. */
type FlightMetric = "seconds" | "flights";

const TOUR_METRICS: [Metric, MessageKey][] = [
  ["time", "statistics.metric.time"],
  ["distance", "statistics.metric.distance"],
  ["ascent", "statistics.metric.ascent"],
  ["energy", "statistics.metric.energy"],
];
const FLIGHT_METRICS: [FlightMetric, MessageKey][] = [
  ["seconds", "statistics.metric.flight_time"],
  ["flights", "statistics.metric.flights"],
];

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** A tile: its label, its value with the unit apart, small lines under it. */
interface Tile {
  label: MessageKey;
  value: Amount;
  notes: string[];
}

/** A count as the value of a tile: no unit. */
const count = (value: number): Amount => ({ value: whole(value), unit: "" });

/** The answer of one load, with what it was asked for. */
type Loaded =
  | { tab: "tours"; stats: TourStatistics; labels: string[]; extent: StatisticsExtent }
  | { tab: "flights"; stats: FlightStatistics; labels: string[]; extent: StatisticsExtent };

export class StatsView {
  private active = false;
  private tab: Tab = "tours";
  private period: PeriodChoice = { kind: "year", year: new Date().getFullYear() };
  private metric: Metric = "time";
  private flightMetric: FlightMetric = "seconds";
  /** Counts the loads: only the answer of the newest one is shown. */
  private loads = 0;
  /** The last answer shown, for switching the drawn value of the flights without asking again. */
  private shown: Loaded | null = null;
  /** The bounds of the year steps of the last answer. */
  private years = { first: new Date().getFullYear(), current: new Date().getFullYear() };

  constructor(private readonly host: StatsHost) {
    for (const button of $("stats-tabs").querySelectorAll<HTMLButtonElement>("button[data-tab]")) {
      button.addEventListener("click", () => this.choose(() => (this.tab = button.dataset.tab as Tab)));
    }
    $("stats-period").setAttribute("aria-label", t("statistics.period.label"));
    for (const button of $("stats-period").querySelectorAll<HTMLButtonElement>("button[data-period]")) {
      button.addEventListener("click", () =>
        this.choose(() => {
          const kind = button.dataset.period;
          if (kind === "weeks") this.period = { kind: "weeks" };
          else if (kind === "all") this.period = { kind: "all" };
          else this.period = { kind: "year", year: this.years.current };
        }),
      );
    }
    const prev = $<HTMLButtonElement>("stats-year-prev");
    const next = $<HTMLButtonElement>("stats-year-next");
    prev.setAttribute("aria-label", t("statistics.year.previous"));
    prev.title = t("statistics.year.previous");
    next.setAttribute("aria-label", t("statistics.year.next"));
    next.title = t("statistics.year.next");
    prev.addEventListener("click", () => this.stepYear(-1));
    next.addEventListener("click", () => this.stepYear(1));
    $("stats-metric").setAttribute("aria-label", t("statistics.metric.label"));
    $("stats-chart").setAttribute("aria-label", t("statistics.chart"));
    this.renderControls();
  }

  /** Loads when it comes into sight. */
  setActive(active: boolean): void {
    this.active = active;
    if (active) void this.load();
  }

  /** After "stats:changed", a sync round or an account switch: loads now if in sight, else when it comes into sight. */
  async refresh(): Promise<void> {
    if (this.active) await this.load();
  }

  /**
   * Whose entries are shown changed (sign in, switch, lock, sign out): forgets
   * everything shown and every running load, so that nothing of the last
   * account stays in sight, and goes back to "Touren" of this year. Call it
   * before `refresh`.
   */
  reset(): void {
    this.loads++;
    this.shown = null;
    const year = new Date().getFullYear();
    this.tab = "tours";
    this.period = { kind: "year", year };
    this.years = { first: year, current: year };
    this.hideNumbers();
    for (const id of ["stats-tiles", "stats-chart", "stats-sports", "stats-records", "stats-milestones"]) {
      $(id).replaceChildren();
    }
    this.renderControls();
  }

  /** Neither numbers nor the sentence instead of them, nor the line of the waiting tours. */
  private hideNumbers(): void {
    for (const id of ["stats-body", "stats-empty", "stats-waiting"]) {
      $(id).hidden = true;
      if (id !== "stats-body") $(id).textContent = "";
    }
  }

  /**
   * A change of tab, period or metric: the switch marks the choice at once;
   * everything else that belongs to the choice (the metric switch and the
   * disclaimer of a tab, the year and its ‹ ›) changes together with the
   * numbers when the answer is there, so that nothing of the new choice stands
   * over the old numbers.
   */
  private choose(change: () => void): void {
    change();
    this.renderChoice();
    void this.load();
  }

  /** Only the marks of the chosen buttons. */
  private renderChoice(): void {
    const mark = (buttons: Iterable<HTMLButtonElement>, chosen: (button: HTMLButtonElement) => boolean) => {
      for (const button of buttons) button.setAttribute("aria-selected", String(chosen(button)));
    };
    mark($("stats-tabs").querySelectorAll("button[data-tab]"), (button) => button.dataset.tab === this.tab);
    const kind = this.period.kind;
    mark($("stats-period").querySelectorAll("button[data-period]"), (button) => button.dataset.period === kind);
    // The metric switch shown is that of the tab of the numbers shown.
    if (this.shown?.tab === "tours" && this.tab === "tours") {
      const metric = this.metric;
      mark($("stats-metric").querySelectorAll("button[data-metric]"), (button) => button.dataset.metric === metric);
    }
  }

  private stepYear(by: number): void {
    if (this.period.kind !== "year") return;
    const year = this.period.year + by;
    if (year < this.years.first || year > this.years.current) return;
    this.choose(() => (this.period = { kind: "year", year }));
  }

  /** Asks the core for what is chosen; of overlapping loads only the newest is shown. */
  private async load(): Promise<void> {
    const number = ++this.loads;
    try {
      const extent = await api.statisticsExtent();
      if (number !== this.loads) return;
      // The flights may have gone with an account switch.
      if (!extent.has_flights) this.tab = "tours";
      const now = new Date();
      const first = firstYear(extent, this.tab, now);
      this.years = { first, current: now.getFullYear() };
      if (this.period.kind === "year") {
        this.period = { kind: "year", year: Math.min(Math.max(this.period.year, first), now.getFullYear()) };
      }
      const query = queryFor(this.period, this.metric, now, first);
      const months = Array.from({ length: 12 }, (_, i) => t(`statistics.month.${i + 1}` as MessageKey));
      const labels = barLabels(this.period, now, first, months);
      const tab = this.tab;
      const loaded: Loaded =
        tab === "tours"
          ? { tab, stats: await api.tourStatistics(query), labels, extent }
          : { tab, stats: await api.flightStatistics(query), labels, extent };
      if (number !== this.loads) return;
      this.shown = loaded;
      this.renderControls();
      this.render(loaded);
    } catch (e) {
      if (number !== this.loads) return;
      // No numbers under the error: they may be of another choice or account.
      this.shown = null;
      this.hideNumbers();
      this.host.showError(e);
    }
  }

  // --- controls --------------------------------------------------------------

  /** Tabs, period and metric as chosen; the flights tab only with flights. */
  private renderControls(): void {
    const hasFlights = this.shown?.extent.has_flights ?? false;
    $("stats-tab-flights").hidden = !hasFlights;
    for (const button of $("stats-tabs").querySelectorAll<HTMLButtonElement>("button[data-tab]")) {
      button.setAttribute("aria-selected", String(button.dataset.tab === this.tab));
    }
    const year = this.period.kind === "year" ? this.period.year : this.years.current;
    $("stats-period-year").textContent = String(year);
    for (const button of $("stats-period").querySelectorAll<HTMLButtonElement>("button[data-period]")) {
      button.setAttribute("aria-selected", String(button.dataset.period === this.period.kind));
    }
    const stepping = this.period.kind === "year";
    $("stats-year-prev").hidden = !stepping;
    $("stats-year-next").hidden = !stepping;
    $<HTMLButtonElement>("stats-year-prev").disabled = year <= this.years.first;
    $<HTMLButtonElement>("stats-year-next").disabled = year >= this.years.current;
    $("stats-disclaimer").hidden = this.tab !== "flights";
    this.renderMetrics();
  }

  /** The switch of the measure: four for the tours (asks again), two for the flights (draws only). */
  private renderMetrics(): void {
    const options: [string, MessageKey][] = this.tab === "tours" ? TOUR_METRICS : FLIGHT_METRICS;
    const chosen = this.tab === "tours" ? this.metric : this.flightMetric;
    $("stats-metric").replaceChildren(
      ...options.map(([value, key]) => {
        const button = document.createElement("button");
        button.type = "button";
        button.setAttribute("role", "tab");
        button.setAttribute("aria-selected", String(value === chosen));
        button.dataset.metric = value;
        button.textContent = t(key);
        button.addEventListener("click", () => {
          // A tab change waits for its answer: these buttons belong to the numbers still shown.
          if (this.shown?.tab !== this.tab) return;
          if (this.tab === "tours") {
            this.choose(() => (this.metric = value as Metric));
          } else {
            this.flightMetric = value as FlightMetric;
            this.renderMetrics();
            if (this.shown?.tab === "flights") this.renderFlightChart(this.shown.stats, this.shown.labels);
          }
        });
        return button;
      }),
    );
  }

  // --- blocks ----------------------------------------------------------------

  private render(loaded: Loaded): void {
    if (loaded.tab === "tours") this.renderTours(loaded.stats, loaded.labels, loaded.extent);
    else this.renderFlights(loaded.stats, loaded.labels, loaded.extent);
  }

  private renderTours(stats: TourStatistics, labels: string[], extent: StatisticsExtent): void {
    const waiting = stats.waiting;
    $("stats-waiting").hidden = waiting === 0;
    $("stats-waiting").textContent =
      waiting === 1 ? t("statistics.waiting.one") : t("statistics.waiting.many", { count: waiting });
    const empty =
      extent.first_tour_ms === null && stats.sums.tours === 0 && stats.records.length === 0 && waiting === 0;
    if (this.showEmpty(empty, "statistics.empty.tours")) return;
    const { sums, previous } = stats;
    const before = (value: (sums: TourSums) => string) => this.previousNote(previous, value);
    renderTiles([
      {
        label: "statistics.tile.distance",
        value: totalKilometresAmount(sums.distance_m),
        notes: before((s) => totalKilometres(s.distance_m)),
      },
      {
        label: "statistics.tile.ascent",
        value: elevationAmount(sums.ascent_m),
        notes: [
          t("statistics.tile.descent", { value: elevation(sums.descent_m) }),
          ...before((s) => elevation(s.ascent_m)),
        ],
      },
      {
        label: "statistics.tile.moving",
        value: hoursAmount(sums.moving_s),
        notes: [t("statistics.tile.pause", { value: hours(sums.pause_s) }), ...before((s) => hours(s.moving_s))],
      },
      { label: "statistics.tile.tours", value: count(sums.tours), notes: before((s) => whole(s.tours)) },
      {
        label: "statistics.tile.energy",
        value: statsEnergyValue(sums.energy_kcal, bodyWords()),
        notes: [
          ...statsEnergyNotes(sums, stats.body, bodyWords()),
          ...before((s) => energyText(s.energy_kcal)),
        ],
      },
    ]);
    const pick = TOUR_BAR_VALUES[this.metric];
    const values = stats.bars.map(pick.value);
    renderBars($("stats-chart") as unknown as SVGSVGElement, values, labels, (i) =>
      t("statistics.bar", { label: labels[i] ?? "", value: pick.text(values[i] ?? 0) }),
    );
    $("stats-sports-block").hidden = false;
    this.renderSports(stats);
    $("stats-records-title").textContent = t("statistics.records.tours");
    this.renderRecords(stats.records.map((record) => this.tourRecordRow(record)));
    this.renderMilestones(stats.milestones);
  }

  private renderFlights(stats: FlightStatistics, labels: string[], extent: StatisticsExtent): void {
    $("stats-waiting").hidden = true;
    if (this.showEmpty(!extent.has_flights, "statistics.empty.flights")) return;
    const { sums, previous, before: start } = stats;
    const before = (value: (sums: FlightSums) => string) => this.previousNote(previous, value);
    const time = (s: FlightSums) =>
      s.at_least ? t("statistics.tile.at_least", { value: hours(s.seconds) }) : hours(s.seconds);
    const startFlights = start ? [t("statistics.tile.start_flights", { count: whole(start.flights) })] : [];
    const startTime =
      start && start.minutes !== null ? [t("statistics.tile.start_time", { value: hours(start.minutes * 60) })] : [];
    const longest = (s: FlightSums) => (s.longest_s === null ? "–" : hours(s.longest_s));
    const flightTime = hoursAmount(sums.seconds);
    renderTiles([
      {
        label: "statistics.tile.flights",
        value: count(sums.flights),
        notes: [...startFlights, ...before((s) => whole(s.flights))],
      },
      {
        label: "statistics.tile.flight_time",
        value: sums.at_least
          ? { ...flightTime, value: t("statistics.tile.at_least", { value: flightTime.value }) }
          : flightTime,
        notes: [...startTime, ...before(time)],
      },
      {
        label: "statistics.tile.longest",
        value: sums.longest_s === null ? { value: "–", unit: "" } : hoursAmount(sums.longest_s),
        notes: before(longest),
      },
      { label: "statistics.tile.sites", value: count(sums.sites), notes: before((s) => whole(s.sites)) },
    ]);
    this.renderFlightChart(stats, labels);
    $("stats-sports-block").hidden = true;
    $("stats-records-title").textContent = t("statistics.records.flights");
    this.renderRecords(stats.records.map((record) => this.flightRecordRow(record)));
    this.renderMilestones(stats.milestones);
  }

  private renderFlightChart(stats: FlightStatistics, labels: string[]): void {
    const value = (i: number) => {
      const bar = stats.bars[i];
      if (!bar) return 0;
      return this.flightMetric === "seconds" ? bar.seconds : bar.flights;
    };
    const text = (v: number) => (this.flightMetric === "seconds" ? hours(v) : whole(v));
    renderBars(
      $("stats-chart") as unknown as SVGSVGElement,
      stats.bars.map((_, i) => value(i)),
      labels,
      (i) => t("statistics.bar", { label: labels[i] ?? "", value: text(value(i)) }),
    );
  }

  /** One sentence instead of the blocks; `true` if it is shown. */
  private showEmpty(empty: boolean, key: MessageKey): boolean {
    $("stats-empty").hidden = !empty;
    $("stats-empty").textContent = empty ? t(key) : "";
    $("stats-body").hidden = empty;
    return empty;
  }

  /** The small line of the period before: "2025: …" for a year, "davor: …" for four weeks, none for "Gesamt". */
  private previousNote<S>(previous: S | null, value: (sums: S) => string): string[] {
    if (previous === null || this.period.kind === "all") return [];
    return this.period.kind === "year"
      ? [t("statistics.previous.year", { year: this.period.year - 1, value: value(previous) })]
      : [t("statistics.previous.weeks", { value: value(previous) })];
  }

  /** The sports, the largest first as the core orders them; each bar after the chosen measure. */
  private renderSports(stats: TourStatistics): void {
    const pick = SPORT_VALUES[this.metric];
    const widths = barHeights(stats.sports.map(pick));
    $("stats-sports").replaceChildren(
      ...stats.sports.map((sport, i) => {
        const item = document.createElement("li");
        const name = document.createElement("span");
        name.className = "stats-sport-name";
        name.textContent = t(`activity.${sport.activity}`);
        const track = document.createElement("span");
        track.className = "stats-meter";
        const bar = document.createElement("span");
        bar.style.width = `${((widths[i] ?? 0) * 100).toFixed(1)}%`;
        track.append(bar);
        const facts = document.createElement("span");
        facts.className = "stats-sport-facts";
        const energy = statsEnergyText(sport.energy_kcal, bodyWords());
        const text = t("statistics.sport.facts", {
          time: hours(sport.moving_s),
          distance: totalKilometres(sport.distance_m),
          ascent: elevation(sport.ascent_m),
          descent: elevation(sport.descent_m),
        });
        facts.textContent = energy === null ? text : `${text} · ${energy}`;
        item.append(name, track, facts);
        return item;
      }),
    );
    $("stats-sports-block").hidden = stats.sports.length === 0;
  }

  private tourRecordRow(record: TourRecord): RecordRow {
    const label =
      record.activity === null
        ? t(`statistics.record.${record.kind}`)
        : t(`statistics.record.sport.${record.kind}`, { sport: t(`activity.${record.activity}`) });
    const name = record.name ?? this.host.tourDay(record.tour) ?? t("statistics.record.tour");
    return {
      label,
      value: TOUR_RECORD_VALUES[record.kind](record.value),
      name,
      open: () => this.host.openTour(record.tour),
    };
  }

  private flightRecordRow(record: FlightRecord): RecordRow {
    // "14.08.2026 Hochries": the day first, as the sites repeat.
    const date = this.host.tourDay(record.flight);
    const site = record.label.trim();
    const name = date && site ? t("statistics.record.flight_name", { date, site }) : date || site;
    return {
      label: t(`statistics.record.${record.kind}`),
      value: FLIGHT_RECORD_VALUES[record.kind](record.value),
      name: name || t("statistics.record.flight"),
      open: () => this.host.openFlight(record.flight),
    };
  }

  /** The records, each a button that opens its tour or flight. */
  private renderRecords(rows: RecordRow[]): void {
    $("stats-records").replaceChildren(
      ...rows.map((row) => {
        const item = document.createElement("li");
        const button = document.createElement("button");
        button.type = "button";
        button.className = "stats-record";
        const label = document.createElement("span");
        label.className = "stats-record-label";
        label.textContent = row.label;
        const value = document.createElement("span");
        value.className = "stats-record-value";
        value.textContent = t("statistics.record.value", { value: row.value, name: row.name });
        button.append(label, value);
        button.title = t("statistics.record.open", { record: row.name });
        button.addEventListener("click", () => {
          row.open().catch((e: unknown) => this.host.showError(e));
        });
        item.append(button);
        return item;
      }),
    );
    $("stats-records-block").hidden = rows.length === 0;
  }

  /** Per ladder the highest step reached (with its date) and the next one; ladders with neither are left out. */
  private renderMilestones(milestones: Milestone[]): void {
    const chips: HTMLLIElement[] = [];
    for (const milestone of milestones) {
      if (milestone.reached !== null) {
        const what = ladderText(milestone.ladder, milestone.reached);
        chips.push(
          chip(
            milestone.reached_at_ms === null
              ? t("statistics.milestone.reached", { milestone: what })
              : t("statistics.milestone.reached_at", { milestone: what, date: day(milestone.reached_at_ms) }),
            true,
          ),
        );
      }
      if (milestone.next !== null && milestone.remaining !== null) {
        const rest = restText(milestone.ladder, milestone.remaining);
        const what = ladderText(milestone.ladder, milestone.next);
        chips.push(chip(t("statistics.milestone.next", { milestone: what, rest }), false));
      }
    }
    $("stats-milestones").replaceChildren(...chips);
    $("stats-milestones-block").hidden = chips.length === 0;
  }
}

interface RecordRow {
  label: string;
  value: string;
  name: string;
  open(): Promise<void>;
}

/** The first year the periods go back to: that of the first tour or flight of the tab, else this one. */
function firstYear(extent: StatisticsExtent, tab: Tab, now: Date): number {
  const years: number[] = [];
  if (tab === "tours") {
    if (extent.first_tour_ms !== null) years.push(new Date(extent.first_tour_ms).getFullYear());
  } else {
    if (extent.first_flight_ms !== null) years.push(new Date(extent.first_flight_ms).getFullYear());
    const day = Number(extent.first_flight_day?.slice(0, 4));
    if (extent.first_flight_day !== null && Number.isFinite(day)) years.push(day);
  }
  return Math.min(now.getFullYear(), ...years);
}

/** The value of a bar of the tours for a measure, and its text. */
const TOUR_BAR_VALUES: Record<Metric, { value: (bar: TourBar) => number; text: (value: number) => string }> = {
  time: { value: (bar) => bar.moving_s, text: hours },
  distance: { value: (bar) => bar.distance_m, text: totalKilometres },
  ascent: { value: (bar) => bar.ascent_m, text: elevation },
  // Contract: the core rounds the energy of a bar and gives 0 for "no value"; a bar under 5 kcal rounds to 0
  // as well and shows "–" too.
  energy: { value: (bar) => bar.energy_kcal, text: (kcal) => energyText(kcal > 0 ? kcal : null) },
};

/** The energy of a period or a bar as text; "–" without a value, never "ca. 0 kcal". */
function energyText(kcal: number | null): string {
  return statsEnergyText(kcal, bodyWords()) ?? "–";
}

/** The value of a sport for a measure. */
const SPORT_VALUES: Record<Metric, (sport: SportRow) => number> = {
  time: (sport) => sport.moving_s,
  distance: (sport) => sport.distance_m,
  ascent: (sport) => sport.ascent_m,
  energy: (sport) => sport.energy_kcal ?? 0,
};

const TOUR_RECORD_VALUES: Record<TourRecord["kind"], (value: number) => string> = {
  longest_tour: kilometres,
  most_ascent: elevation,
  longest_moving: hours,
  highest_point: elevation,
  top_speed: speed,
};

const FLIGHT_RECORD_VALUES: Record<FlightRecord["kind"], (value: number) => string> = {
  longest: hours,
  path: kilometres,
  altitude: elevation,
  climb,
  sink: climb,
};

/** A step of a ladder, such as "50.000 Höhenmeter" or "2.500 km MTB". */
function ladderText(ladder: Ladder, step: number): string {
  if (typeof ladder === "object") {
    const sport = t(`activity.${ladder.distance_of}`);
    return t("statistics.ladder.distance_of", { value: whole(step / 1000), sport });
  }
  switch (ladder) {
    case "ascent":
      return t("statistics.ladder.ascent", { value: whole(step) });
    case "distance":
      return t("statistics.ladder.distance", { value: whole(step / 1000) });
    case "flights":
      return t("statistics.ladder.flights", { value: whole(step) });
    case "flight_hours":
      return t("statistics.ladder.flight_hours", { value: whole(step) });
  }
}

/** What is still missing to the next step, in the unit of the ladder. */
function restText(ladder: Ladder, rest: number): string {
  if (typeof ladder === "object" || ladder === "distance") return totalKilometres(rest);
  switch (ladder) {
    case "ascent":
      return elevation(rest);
    case "flights":
      return whole(rest);
    case "flight_hours":
      return hours(rest * 3600);
  }
}

function chip(text: string, reached: boolean): HTMLLIElement {
  const item = document.createElement("li");
  item.className = reached ? "stats-chip reached" : "stats-chip";
  item.textContent = text;
  return item;
}

/** Tiles of a label, a number with its unit small behind it, and small lines under it. */
function renderTiles(tiles: Tile[]): void {
  $("stats-tiles").replaceChildren(
    ...tiles.map(({ label, value, notes }) => {
      const tile = document.createElement("div");
      tile.className = "zg-tile stats-tile";
      const name = document.createElement("span");
      name.className = "zg-tile-label";
      name.textContent = t(label);
      // As the tiles of a tour: the number large, its unit small ("1.640 km", "mind. 3:10 h").
      const big = document.createElement("span");
      big.className = "zg-tile-value";
      big.textContent = value.value;
      tile.append(name, big);
      if (value.unit) {
        const small = document.createElement("span");
        small.className = "zg-tile-unit";
        small.textContent = value.unit;
        tile.append(small);
      }
      for (const note of notes) {
        const line = document.createElement("span");
        line.className = "stats-tile-note";
        line.textContent = note;
        tile.append(line);
      }
      return tile;
    }),
  );
}
