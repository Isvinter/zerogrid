/**
 * OUTDOOR_SELFTEST_FLIGHTS=<folder>: the flights in the "Touren" section, see
 * `flightSelfTest`. The folder is `fixtures/flights` of the repository.
 */
import { invoke } from "@tauri-apps/api/core";
import { emit } from "@tauri-apps/api/event";
import { LngLat, LngLatBounds } from "maplibre-gl";
import {
  api,
  type Activity,
  type FlightChange,
  type FlightData,
  type FlightDetail,
  type FlightEntry,
  type FlightProfilePoint,
  type RecordingInfo,
  type ToursOverview,
  type TrackRecord,
} from "./api";
import {
  backToList,
  checksInto,
  clickElement,
  deleteInMenu,
  gate,
  layoutProblems,
  openTour,
  openView,
  sleep,
  text,
  until,
  untilCore,
  visiblePrimaries,
} from "./diagnostics";
import { FlightEdits } from "./flight-edits";
import { correctedTimes, type FlightLog } from "./flight-log";
import { isCollapsed, PANE_KEY } from "./flight-pane";
import { climb, distance, elevation, hours, localInstant, localTime, speed } from "./format";
import { t } from "./i18n";
import type { MapView } from "./map";
import { beginOf, dayOf, localDay, matches, totals, type KindFilter, type Period, type TourItem } from "./tour-filter";
import { clock, igcName, type ToursPanel } from "./tours";

/** Where the report is kept while the page is loaded again. */
const KEY = "zerogrid.selftest.flights";
/** The height of the map before that, with the pane below it open. */
const HEIGHT_KEY = "zerogrid.selftest.flights.map";
const TODAY = "2026-12-01";
const ALL: Period = { kind: "all" };
const FILES = ["damaged.igc", "gaggle.igc", "second.igc", "sky.igc", "sky-no-takeoff.igc"];

const el = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const rows = () => [...document.querySelectorAll<HTMLElement>("#track-list li[data-id]")];
const rowIds = () => rows().map((row) => row.dataset.id!);
const row = (id: string) => rows().find((one) => one.dataset.id === id)!;
const tick = (id: string) => row(id).querySelector<HTMLInputElement>("input");
const questions = () => [...document.querySelectorAll<HTMLElement>("#flight-questions li")];
const buttons = (item: HTMLElement) => [...item.querySelectorAll<HTMLButtonElement>("button")];
const failure = { code: "storage", message: "self-test" };

/** Chooses a value as the user does; the list of a select is no part of the page. */
function choose(id: string, value: string): void {
  const field = el<HTMLInputElement | HTMLSelectElement>(id);
  field.value = value;
  field.dispatchEvent(new Event("input", { bubbles: true }));
  field.dispatchEvent(new Event("change", { bubbles: true }));
}

function trackOf(id: string, activity: Activity, started_at_ms: number | null): TrackRecord {
  return {
    id,
    name: null,
    activity,
    state: "finished",
    started_at_ms,
    ended_at_ms: null,
    stats: null,
    created_at_ms: new Date(2026, 5, 15, 12).getTime(),
    updated_at_ms: 0,
    taken_from: null,
    counts: true,
    extra_load_g: null,
  };
}

function entryOf(id: string, change: Partial<FlightEntry> = {}): FlightEntry {
  return {
    id,
    confirmed: true,
    has_track: true,
    start_ms: null,
    date: null,
    duration_s: null,
    takeoff_site: null,
    ...change,
  };
}

/** A flight of the pure checks. */
function flightItem(change: Partial<FlightEntry>): TourItem {
  return { record: trackOf("f", "flight", null), activities: ["flight"], flight: entryOf("f", change) };
}

function filterRules(): unknown {
  const on = (date: string) => flightItem({ date, has_track: false });
  const at = (date: string, kind: KindFilter, period: Period) => matches(on(date), kind, period, TODAY);
  const range = (from: string, to: string): Period => ({ kind: "range", from, to });
  const tour: TourItem = {
    record: trackOf("t", "hike", new Date(2026, 0, 1, 0, 0, 0).getTime()),
    activities: ["hike", "mtb"],
    flight: null,
  };
  const late = { ...tour, record: trackOf("t", "hike", new Date(2025, 11, 31, 23, 59, 59).getTime()) };
  const fits = (item: TourItem, kind: KindFilter, period = ALL) => matches(item, kind, period, TODAY);
  const damaged = [
    flightItem({}),
    flightItem({ start_ms: 9e18, date: "2026-02-31" }),
    flightItem({ start_ms: -9e18, date: "gestern" }),
    { ...flightItem({}), flight: null },
  ];
  const results = {
    this_year: at("2026-01-01", "all", { kind: "this_year" }) && !at("2025-12-31", "all", { kind: "this_year" }),
    last_year:
      at("2025-12-31", "all", { kind: "last_year" }) &&
      at("2025-01-01", "all", { kind: "last_year" }) &&
      !at("2026-01-01", "all", { kind: "last_year" }) &&
      !at("2024-12-31", "all", { kind: "last_year" }),
    range:
      ["2026-11-08", "2026-11-09", "2026-11-10"].every((day) => at(day, "all", range("2026-11-08", "2026-11-10"))) &&
      !["2026-11-07", "2026-11-11"].some((day) => at(day, "all", range("2026-11-08", "2026-11-10"))),
    open_range:
      at("1999-01-01", "all", range("", "2026-11-10")) &&
      !at("2026-11-11", "all", range("", "2026-11-10")) &&
      at("2099-01-01", "all", range("2026-11-08", "")) &&
      !at("2026-11-07", "all", range("2026-11-08", "")) &&
      at("2026-11-07", "all", range("", "")),
    // Local days, also at their very beginning and end.
    local_day:
      fits(tour, "all", { kind: "this_year" }) &&
      !fits(tour, "all", { kind: "last_year" }) &&
      fits(late, "all", { kind: "last_year" }) &&
      !fits(late, "all", { kind: "this_year" }),
    several_kinds: fits(tour, "hike") && fits(tour, "mtb") && fits(tour, "all") && !fits(tour, "flight") && !fits(tour, "bike"),
    longboard_is_its_own_kind:
      fits({ ...tour, activities: ["longboard"] }, "longboard") &&
      !fits({ ...tour, activities: ["longboard"] }, "bike") &&
      !fits(tour, "longboard"),
    flight_is_by_its_record:
      fits({ ...flightItem({}), activities: ["hike"], flight: null }, "flight") &&
      !fits({ ...flightItem({}), activities: ["hike"] }, "hike") &&
      !fits({ ...tour, activities: ["flight"] }, "flight"),
    date_keeps_its_day:
      dayOf(on("2026-11-08")) === "2026-11-08" && beginOf(on("2026-11-08")) === new Date(2026, 10, 8).getTime(),
    time_before_date: dayOf(flightItem({ start_ms: new Date(2026, 10, 9, 8).getTime(), date: "2026-11-08" })) === "2026-11-09",
    // What cannot be used falls back to the record.
    damaged: damaged.every((item) => dayOf(item) === "2026-06-15" && beginOf(item) === item.record.created_at_ms),
    record_start: dayOf({ ...flightItem({}), record: trackOf("f", "flight", new Date(2026, 3, 2, 9).getTime()) }) === "2026-04-02",
    nothing_usable: Number.isFinite(
      beginOf({ ...flightItem({}), record: { ...trackOf("f", "flight", 9e18), created_at_ms: -9e18 } }),
    ),
  };
  return Object.values(results).every((ok) => ok) || results;
}

function totalRules(): unknown {
  const start = { flights: 10, minutes: 150 };
  const two = [
    flightItem({ date: "2026-11-08", duration_s: 600 }),
    flightItem({ date: "2026-11-14", duration_s: 900 }),
  ];
  const sum = (items: TourItem[], period = ALL, value: { flights: number; minutes: number | null } = start) =>
    JSON.stringify(Object.values(totals(items, period, TODAY, value)));
  const is = (flights: number, seconds: number, atLeast: boolean, before: object | null) =>
    JSON.stringify([flights, seconds, atLeast, before]);
  const unknown = { flights: 10, minutes: null };
  const tour: TourItem = { record: trackOf("t", "hike", Date.now()), activities: ["hike"], flight: null };
  const results = {
    all: sum(two) === is(12, 10500, false, start),
    this_year: sum(two, { kind: "this_year" }) === is(2, 1500, false, null),
    open_range: sum(two, { kind: "range", from: "", to: "" }) === is(2, 1500, false, null),
    no_minutes: sum(two, ALL, unknown) === is(12, 1500, true, unknown),
    no_minutes_this_year: sum(two, { kind: "this_year" }, unknown) === is(2, 1500, false, null),
    no_duration: sum([...two, flightItem({ date: "2026-11-15" })]) === is(13, 10500, true, start),
    unconfirmed: sum([...two, flightItem({ date: "2026-11-15", confirmed: false })]) === is(12, 10500, false, start),
    no_entry: sum([...two, { ...flightItem({}), flight: null }, tour]) === is(12, 10500, false, start),
    no_start: sum(two, ALL, { flights: 0, minutes: 30 }) === is(2, 1500, false, null),
    nothing: sum([], ALL, { flights: 0, minutes: null }) === is(0, 0, false, null),
  };
  return Object.values(results).every((ok) => ok) || results;
}

/** The class alone, with saves that are held back, fail or hang. */
async function editsRules(): Promise<unknown> {
  let calls: string[] = [];
  let changed: string[] = [];
  let store: (id: string, change: FlightChange) => Promise<void> = () => Promise.resolve();
  const edits = new FlightEdits(
    (id, change) => {
      calls.push(`${id}.${change.field}=${JSON.stringify(change.value)}`);
      return store(id, change);
    },
    (id) => changed.push(id),
  );
  const pilot = (value: string): FlightChange => ({ field: "pilot", value });
  const glider = (value: string): FlightChange => ({ field: "glider", value });
  const value = (id: string, field: FlightChange["field"] = "pilot") => edits.pending(id, field)?.value;
  const results: Record<string, unknown> = {};
  /** Every part begins with nothing pending. */
  const part = async (name: string, work: () => Promise<boolean>) => {
    calls = [];
    changed = [];
    store = () => Promise.resolve();
    results[name] = (await work()) || { calls, changed };
  };

  await part("newest_value_wins", async () => {
    const held = gate();
    store = () => held.opened;
    const before = edits.newEdits();
    for (const name of ["A", "B", "C"]) edits.set("f", pilot(name));
    edits.set("f", glider("G"));
    edits.set("other", pilot("O"));
    const open = [value("f"), value("f", "glider"), value("other")].join();
    const first = calls.join();
    held.open();
    await edits.settled("f");
    await sleep(0);
    return (
      open === "C,G,O" &&
      // Another flight does not wait.
      first === 'f.pilot="A",other.pilot="O"' &&
      calls.filter((call) => call.startsWith("f.")).join() === 'f.pilot="A",f.pilot="C",f.glider="G"' &&
      value("f") === undefined &&
      changed.includes("f") &&
      changed.includes("other") &&
      edits.newEdits() - before === 5 &&
      (await edits.flush(1000)) === "saved"
    );
  });

  await part("failed_is_kept_and_tried_again", async () => {
    store = (_id, change) => (change.field === "pilot" ? Promise.reject(failure) : Promise.resolve());
    const before = edits.newEdits();
    edits.set("f", pilot("A"));
    edits.set("f", glider("G"));
    await edits.settled("f");
    await sleep(0);
    const kept = value("f") === "A" && value("f", "glider") === undefined && changed.join() === "f";
    const failed = (await edits.flush(1000)) === "failed" && value("f") === "A";
    // The same value again is another try, but no new edit.
    edits.set("f", pilot("A"));
    await edits.settled("f");
    const same = calls.filter((call) => call.startsWith("f.pilot")).length === 3 && edits.newEdits() - before === 2;
    store = () => Promise.resolve();
    return kept && failed && same && (await edits.flush(1000)) === "saved" && value("f") === undefined;
  });

  await part("newer_value_wins_against_a_failed_one", async () => {
    const held = gate();
    store = async (_id, change) => {
      if (change.value !== "old") return;
      await held.opened;
      throw failure;
    };
    edits.set("f", pilot("old"));
    const flushed = edits.flush(1000);
    edits.set("f", pilot("new"));
    held.open();
    const result = await flushed;
    // Back to what is being stored just now is a new value as well.
    const second = gate();
    store = () => second.opened;
    edits.set("f", pilot("x"));
    edits.set("f", pilot("y"));
    edits.set("f", pilot("x"));
    second.open();
    await edits.settled("f");
    return result === "saved" && calls.join() === 'f.pilot="old",f.pilot="new",f.pilot="x",f.pilot="x"';
  });

  await part("hanging_is_a_timeout", async () => {
    const held = gate();
    store = () => held.opened;
    edits.set("f", pilot("A"));
    const alone = await edits.flush(50);
    store = (id) => (id === "other" ? Promise.reject(failure) : Promise.resolve());
    edits.set("other", pilot("O"));
    // What failed counts more than what still runs.
    const both = await edits.flush(50);
    held.open();
    store = () => Promise.resolve();
    return alone === "timeout" && both === "failed" && (await edits.flush(1000)) === "saved";
  });

  await part("forgotten_is_never_sent", async () => {
    const held = gate();
    store = async () => {
      await held.opened;
      throw failure;
    };
    edits.set("gone", pilot("A"));
    edits.set("gone", glider("G"));
    const waiting = edits.flush(200);
    edits.forget("gone");
    edits.set("gone", pilot("B"));
    const now = await edits.flush(1000);
    held.open();
    const during = await waiting;
    await sleep(10);
    return (
      calls.join() === 'gone.pilot="A"' &&
      changed.length === 0 &&
      value("gone") === undefined &&
      value("gone", "glider") === undefined &&
      now === "saved" &&
      during === "saved"
    );
  });
  return Object.values(results).every((ok) => ok === true) || results;
}

/** Local times, also around the changes of the clock, if this time zone has any in 2026. */
function localTimeRules(): unknown {
  const at = (h: number, m: number, s = 0, ms = 0, day = 14) => new Date(2026, 10, day, h, m, s, ms).getTime();
  const recording = (start: number, end: number): RecordingInfo => ({
    id: "r",
    label: "R",
    active: true,
    start_ms: start,
    end_ms: end,
    first_ms: start - 600_000,
    last_ms: end + 600_000,
    corrected: false,
    note: "detected",
    damaged: 0,
  });
  const day = recording(at(13, 0, 5, 678), at(13, 30, 0, 123));
  const night = recording(at(23, 50, 0, 5), at(0, 20, 0, 7, 15));
  const is = (times: unknown, start: number | null, end: number | null) =>
    JSON.stringify(times) === JSON.stringify([start, end]);
  const results: Record<string, boolean> = {
    round_trip: localTime(day.start_ms, true) === "13:00:05" && localInstant("2026-11-14", "13:00:05") === at(13, 0, 5),
    minutes_only: localTime(day.start_ms, false) === "13:00" && localInstant("2026-11-14", "13:00") === at(13, 0),
    no_time: ["", "24:00", "13", "x"].every((time) => localInstant("2026-11-14", time) === null),
    no_day: ["", "2026-02-30", "heute"].every((date) => localInstant(date, "13:00") === null),
    unchanged_is_exact: is(correctedTimes(day, "13:00:05", "13:30:00"), day.start_ms, day.end_ms),
    one_changed: is(correctedTimes(day, "13:00:35", "13:30:00"), at(13, 0, 35), day.end_ms),
    over_midnight: is(correctedTimes(night, "23:50:00", "00:25:30"), night.start_ms, at(0, 25, 30, 0, 15)),
    landing_of_the_next_day: is(correctedTimes(day, "13:00:05", "12:00:00"), day.start_ms, at(12, 0, 0, 0, 15)),
    start_after_midnight: is(correctedTimes(night, "00:05:00", "00:20:00"), at(0, 5, 0, 0, 15), night.end_ms),
    incomplete: is(correctedTimes(day, "", "13:30:00"), null, day.end_ms) && is(correctedTimes(day, "13:00:05", ""), day.start_ms, null),
  };
  for (let hour = Date.UTC(2026, 0, 1); hour < Date.UTC(2027, 0, 1); hour += 3_600_000) {
    const shift = new Date(hour - 1).getTimezoneOffset() - new Date(hour).getTimezoneOffset();
    if (Math.abs(shift) !== 60) continue;
    if (shift > 0) {
      // 02:30 is left out, if the clock goes from 02:00 to 03:00.
      const missing = localTime(hour - 1_800_000, false).replace(/^\d\d/, (h) => String(Number(h) + 1).padStart(2, "0"));
      results.missing_time = localInstant(localDay(hour), missing) === null;
    } else {
      const [first, second] = [hour - 1_800_000, hour + 1_800_000];
      const shown = localTime(second, true);
      const twice = recording(second + 5, second + 1_200_000);
      results.time_that_exists_twice =
        shown === localTime(first, true) &&
        localInstant(localDay(second), shown) === first &&
        is(correctedTimes(twice, shown, localTime(twice.end_ms, true)), second + 5, twice.end_ms);
    }
  }
  return Object.values(results).every((ok) => ok) || results;
}

function climbTexts(): unknown {
  const found = [1.44, -2.06, 0, -0, 0.04, -0.04, 12].map(climb).join();
  return found === "+1,4 m/s,−2,1 m/s,0,0 m/s,0,0 m/s,0,0 m/s,0,0 m/s,+12,0 m/s" || found;
}

/** Open unless it was collapsed, whatever is stored or not readable. */
function collapsedRules(): unknown {
  const stored = localStorage.getItem(PANE_KEY);
  const found: boolean[] = [];
  for (const value of [null, "open", "", "?", "collapsed"]) {
    if (value === null) localStorage.removeItem(PANE_KEY);
    else localStorage.setItem(PANE_KEY, value);
    found.push(isCollapsed());
  }
  const read = Storage.prototype.getItem;
  Storage.prototype.getItem = () => {
    throw new Error("locked");
  };
  try {
    found.push(isCollapsed());
  } finally {
    Storage.prototype.getItem = read;
  }
  if (stored === null) localStorage.removeItem(PANE_KEY);
  else localStorage.setItem(PANE_KEY, stored);
  return found.join() === "false,false,false,false,true,false" || found;
}

function igcNames(): unknown {
  const names = [
    igcName("Flymaster,Test", "Flug"),
    igcName("2026-11-14.IGC", "Flug"),
    igcName("../../etc/x", "Flug"),
    igcName(" .igc", "Flug vom 14.11.2026"),
    igcName(null, "Über / alles"),
    igcName(" ", ".."),
  ];
  const long = new TextEncoder().encode(igcName("ä".repeat(500), "Flug")).length;
  const right = ["Flymaster_Test", "2026-11-14", "_.._etc_x", "Flug vom 14.11.2026", "Über _ alles", "Flug"];
  return (names.join("|") === right.map((name) => `${name}.igc`).join("|") && long < 255) || { names, long };
}

/** An invented recording of `minutes` at one place in the Atlantic on 2026-11-14, marked by Sky as without a takeoff. */
function markedWithoutTakeoff(hour: number, minutes: number): string {
  const two = (n: number) => String(n).padStart(2, "0");
  const points = Array.from({ length: minutes * 60 }, (_, s) => {
    return `B${two(hour)}${two(Math.floor(s / 60))}${two(s % 60)}4530000N02000000WA0052400600`;
  });
  const head = ["AXXXZGS", "HFDTEDATE:141126,02", "HFFTYFRTYPE:ZeroGrid,Sky", "LXZG NO TAKEOFF DETECTED"];
  return [...head, ...points, ""].join("\r\n");
}

/**
 * Imports the flights of the folder and goes through the list, filters, total,
 * starting value and the question whether two recordings are one flight. The
 * page is loaded again in between. `true` for every check, or what was found.
 */
export async function flightSelfTest(
  view: MapView,
  tours: ToursPanel,
  flightLog: FlightLog,
  dir: string,
): Promise<void> {
  const kept = sessionStorage.getItem(KEY);
  const report: Record<string, unknown> = kept === null ? {} : (JSON.parse(kept) as Record<string, unknown>);
  const run = checksInto(report);
  const real = { ...api };
  const realSetTours = view.setTours.bind(view);
  let drawn: { id: string; color: string }[] = [];
  view.setTours = (lines) => {
    drawn = lines;
    realSetTours(lines);
  };
  const drawnIds = () => drawn.map((line) => line.id).sort().join();
  let asked: string[] = [];
  const answer = (yes: boolean) => {
    asked = [];
    tours.autoConfirm = (question) => {
      asked.push(question);
      return yes;
    };
  };
  /** Runs a check; whatever it replaced and filtered is as before afterwards. */
  const check = async (name: string, work: () => Promise<unknown>) => {
    answer(true);
    el("message").textContent = "";
    await run(name, work);
    Object.assign(api, real);
    choose("tour-kind", "all");
    choose("tour-period", "all");
    await tours.refresh().catch((e) => api.log("error", String(e)));
  };
  const file = (name: string) => `${dir}/${name}`;
  const photo = file("../tours/src/a.jpg");
  const write = (name: string, content: string) => invoke<string>("selftest_flight_file", { name, text: content });
  /** What an import must not change if it has nothing new. */
  const stored = async () => {
    const { tracks, flights, questions: open, start_value } = await real.toursOverview();
    return JSON.stringify({ tracks, flights, open, start_value });
  };
  /** The flight that began at this hour (UTC) of November `day`, 2026. */
  const flightAt = async (day: number, hour: number) => {
    const from = Date.UTC(2026, 10, day, hour);
    const { flights } = await real.toursOverview();
    return flights.find((one) => one.start_ms !== null && one.start_ms >= from && one.start_ms < from + 3_600_000)!.id;
  };
  const open = async (id: string) => {
    await openTour(id);
    await until("flight shown", () => tours.selected()?.record.id === id);
  };
  /** Overviews from now on are changed like this. */
  const changeOverview = (change: (overview: ToursOverview) => void) => {
    api.toursOverview = async () => {
      const overview = await real.toursOverview();
      change(overview);
      return overview;
    };
  };

  /** Questions take answers again a while after they changed. */
  const ready = () => until("questions ready", () => el("flight-questions").getAttribute("aria-busy") !== "true");
  const pressAt = (x: number, y: number, detail: number, type: "mousedown" | "mouseup" | "click") => {
    const target = document.elementFromPoint(x, y);
    target?.dispatchEvent(new MouseEvent(type, { clientX: x, clientY: y, bubbles: true, cancelable: true, detail }));
    return target;
  };
  /** Clicks whatever is at this point now; returns it. */
  const clickPoint = (x: number, y: number, detail: number) => {
    pressAt(x, y, detail, "mousedown");
    pressAt(x, y, detail, "mouseup");
    return pressAt(x, y, detail, "click");
  };
  const middle = (one: Element): [number, number] => {
    one.scrollIntoView({ block: "center" });
    const box = one.getBoundingClientRect();
    return [box.left + box.width / 2, box.top + box.height / 2];
  };

  const box = (id: string) => el(id).getBoundingClientRect();
  /** Also if it is out of view. */
  const visible = (id: string) => el(id).getClientRects().length > 0;
  const values = () => [...el("flight-values").children].map((one) => one.querySelector("dd")!.textContent ?? "");
  /** The point of the profile on the map. */
  const cursor = () => document.querySelector<HTMLElement>(".profile-cursor");
  /** Moves the mouse over the profile or, with `null`, away from it. */
  const pointAt = (part: number | null) => {
    const svg = el("flight-chart").querySelector("svg")!;
    if (part === null) {
      svg.dispatchEvent(new PointerEvent("pointerleave"));
      return;
    }
    svg.scrollIntoView({ block: "center" });
    const { left, top, width, height } = svg.getBoundingClientRect();
    const at = { clientX: left + width * part, clientY: top + height / 2, bubbles: true };
    document.elementFromPoint(at.clientX, at.clientY)!.dispatchEvent(new PointerEvent("pointermove", at));
  };
  /** The flight open now is loaded again with these changes. */
  const reloadWith = async (change: (flight: FlightDetail) => void) => {
    const { id } = tours.selected()!.record;
    api.trackDetail = async (one) => {
      const detail = await real.trackDetail(one);
      if (one === id) change(detail.flight!);
      return detail;
    };
    await tours.received(id);
  };
  const input = (id: string) => el<HTMLInputElement>(id);
  const flightOf = async (id: string) => (await real.trackDetail(id)).flight!;
  /** Types without leaving the field. */
  const type = (id: string, value: string) => {
    input(id).focus();
    input(id).value = value;
    input(id).dispatchEvent(new Event("input", { bubbles: true }));
  };
  const leave = (id: string) => {
    input(id).blur();
    // The blur of a window in the background may not say so.
    input(id).dispatchEvent(new FocusEvent("focusout", { bubbles: true }));
  };
  const fill = (id: string, value: string) => {
    type(id, value);
    leave(id);
  };
  const FIELDS = ["flight-pilot", "flight-glider", "flight-launch", "flight-takeoff-site", "flight-landing-site"];
  const HAND = ["flight-date", "flight-start-at", "flight-duration"];
  /**
   * As if only a part of a date or time were typed, which events from here
   * cannot do: no value, and `badInput` until something sets one.
   */
  const halfType = (id: string) => {
    const field = input(id);
    field.focus();
    field.value = "";
    const end = () => ["validity", "value"].forEach((key) => Reflect.deleteProperty(field, key));
    Object.defineProperty(field, "validity", { configurable: true, get: () => ({ badInput: true }) });
    Object.defineProperty(field, "value", {
      configurable: true,
      get: () => "",
      set: (value: string) => {
        end();
        field.value = value;
      },
    });
    field.dispatchEvent(new Event("input", { bubbles: true }));
  };
  const TIMES = ["recording-start", "recording-end"];
  const recordings = () => [...document.querySelectorAll<HTMLElement>("#recording-list li")];
  const radio = (i: number) => recordings()[i]!.querySelector<HTMLInputElement>('input[type="radio"]')!;
  const detach = (i: number) => buttons(recordings()[i]!)[0]!;
  /** Clicks count again a while after an action. */
  const click = async (one: HTMLElement) => {
    await sleep(800);
    clickElement(one);
  };
  const settled = () => until("action done", () => !input("recording-start").disabled);
  const add = async (date = "2026-11-08") => {
    const id = await real.flightAdd({ date, start_ms: null, duration_s: 600 });
    await tours.refresh();
    return id;
  };
  const remove = async (id: string) => {
    await real.trackDelete(id);
    await tours.refresh();
  };

  try {
    await openView("tours");
    if (kept === null) {
      await run("filter_rules", async () => filterRules());
      await run("total_rules", async () => totalRules());
      await run("edits_rules", editsRules);
      await run("local_time_rules", async () => localTimeRules());
      await run("igc_names", async () => igcNames());
      await run("climb_texts", async () => climbTexts());
      await run("collapsed_rules", async () => collapsedRules());

      await check("start_value_first", async () => {
        const before = [el("flight-total").hidden, text("track-list")].join();
        choose("tour-kind", "flight");
        const shown = [el("flight-total").hidden, text("flight-total-text"), text("track-list")].join();
        await backToList();
        clickElement(el("flight-start-edit"));
        const form = el("flight-start").hidden === false;
        choose("flight-start-count", "10");
        choose("flight-start-time", "2:30");
        clickElement(el("flight-start-save"));
        await until("starting value saved", () => text("flight-total-text") === "10 Flüge · 2:30 h");
        await until("form closed", () => el("flight-start").hidden === true);
        const right =
          before === `true,${t("tracks.empty")}` &&
          shown === `false,0 Flüge · 0:00 h,${t("tracks.empty")}` &&
          t("tracks.empty") === "Noch keine Touren" &&
          !el<HTMLButtonElement>("flight-add").disabled &&
          form &&
          text("flight-total-before") === "davon 10 Flüge · 2:30 h vor dem Flugbuch" &&
          JSON.stringify((await real.toursOverview()).start_value) === JSON.stringify({ flights: 10, minutes: 150 });
        return right || { before, shown, form, total: text("flight-total") };
      });

      await check("start_value_errors", async () => {
        const calls: string[] = [];
        api.flightSetStartValue = async (value) => {
          calls.push(JSON.stringify(value));
          throw failure;
        };
        const [count, time] = [el<HTMLInputElement>("flight-start-count"), el<HTMLInputElement>("flight-start-time")];
        choose("tour-kind", "flight");
        await backToList();
        clickElement(el("flight-start-edit"));
        const filled = `${count.value},${time.value}`;
        const refused: string[] = [];
        for (const [flights, hm] of [["", "2:30"], ["-1", ""], ["1.5", ""], ["zehn", ""], ["12345678", ""], ["10", "2:60"], ["10", "150"], ["10", "2:3"], ["10", "-1:30"]] as const) {
          choose("flight-start-count", flights);
          choose("flight-start-time", hm);
          el("message").textContent = "";
          clickElement(el("flight-start-save"));
          const stays = !el("flight-start").hidden && count.value === flights && time.value === hm;
          if (stays && text("message") !== "" && calls.length === 0) refused.push(flights);
        }
        // Now a value that can be sent, but is not stored: one call for two clicks, and it stays.
        choose("flight-start-count", "12");
        choose("flight-start-time", "");
        const save = el<HTMLButtonElement>("flight-start-save");
        clickElement(save);
        clickElement(save);
        await until("failure shown", () => text("message").includes("self-test"));
        await until("button released", () => !save.disabled);
        // A new list does not touch what is typed.
        await tours.refresh();
        const kept = !el("flight-start").hidden && count.value === "12" && time.value === "";
        // The core refuses what is too large; that stays as well.
        api.flightSetStartValue = real.flightSetStartValue;
        choose("flight-start-count", "999999");
        clickElement(save);
        await until("refused by the core", () => text("message").startsWith(t("error.flight_invalid")));
        await until("button released again", () => !save.disabled);
        const large = !el("flight-start").hidden && count.value === "999999";
        await backToList();
        clickElement(el("flight-start-edit"));
        const closed = el("flight-start").hidden && text("flight-total-text") === "10 Flüge · 2:30 h";
        const right = filled === "10,2:30" && refused.length === 9 && calls.join() === '{"flights":12,"minutes":null}';
        return (right && kept && large && closed) || { filled, refused, calls, kept, large, closed };
      });

      await check("start_value_without_minutes", async () => {
        choose("tour-kind", "flight");
        await backToList();
        clickElement(el("flight-start-edit"));
        choose("flight-start-time", "");
        clickElement(el("flight-start-save"));
        await until("starting value saved", () => text("flight-total-text") === "10 Flüge · mindestens 0:00 h");
        const before = text("flight-total-before");
        choose("tour-period", "this_year");
        const year = [text("flight-total-text"), el("flight-total-before").hidden];
        await real.flightSetStartValue({ flights: 10, minutes: 150 });
        return (before === "davon 10 Flüge vor dem Flugbuch" && year.join() === "0 Flüge · 0:00 h,true") || { before, year };
      });

      await check("import_all", async () => {
        await tours.importPaths(FILES.map(file));
        const first = text("message");
        const unconfirmed = rows().filter((one) => one.textContent!.includes("Kein Start erkannt"));
        choose("tour-kind", "flight");
        const total = text("flight-total-text");
        const before = await stored();
        const asks = [rows().length, unconfirmed.length, questions().length];
        choose("tour-kind", "all");
        const selected = tours.selected()?.record.id;
        await tours.importPaths(FILES.map(file));
        const second = text("message");
        const right =
          asks.join() === "4,1,1" &&
          total.startsWith("13 Flüge · ") &&
          !total.includes("mindestens") &&
          first === "4 Flüge importiert · 1 Flug wartet auf eine Antwort" &&
          second === "5 Flüge schon vorhanden" &&
          asked.length === 0 &&
          selected === (await flightAt(14, 17)) &&
          tours.selected()?.record.id === selected &&
          rows().length === 4;
        return (right && (await stored()) === before) || { asks, total, first, second, asked };
      });

      await check("second_line", async () => {
        const sky = await flightAt(14, 15);
        const meta = row(sky).querySelector(".zg-list-facts")!.textContent;
        const unconfirmed = row(await flightAt(14, 17)).querySelector(".zg-list-facts")!.textContent;
        // Hand entries, with and without a time and a duration, and a tour.
        changeOverview((overview) => {
          const tour = trackOf("tour", "hike", new Date(2026, 4, 3, 9).getTime());
          tour.stats = { ...overview.tracks.find((one) => one.stats !== null)!.stats!, total_time_s: 3900 };
          overview.tracks.push(
            trackOf("hand", "flight", null),
            trackOf("timed", "flight", null),
            trackOf("later", "flight", null),
            tour,
          );
          overview.flights.push(
            entryOf("hand", { has_track: false, date: "2026-11-08", takeoff_site: "Lindenberg" }),
            entryOf("timed", { has_track: false, date: "2026-11-08", duration_s: 540 }),
            entryOf("later", { start_ms: new Date(2026, 10, 8, 0, 0, 1).getTime() }),
          );
        });
        await tours.refresh();
        const lines = ["hand", "timed", "tour"].map((id) => [...row(id).querySelectorAll(".zg-list-title, .zg-list-facts")].map((one) => one.textContent).join("|"));
        const boxes = ["hand", "timed", "later", "tour"].map((id) => tick(id) !== null);
        const order = rowIds().filter((id) => ["hand", "timed", "later", "tour"].includes(id));
        const right =
          meta === "14.11.2026 · 0:10 h" &&
          /^14\.11\.2026 · \d+:\d\d h · Kein Start erkannt$/.test(unconfirmed ?? "") &&
          row(sky).querySelector(".zg-list-title")!.textContent === "Flug vom 14.11.2026" &&
          lines[0] === "Lindenberg|08.11.2026 · ohne Track" &&
          lines[1] === "Flug vom 08.11.2026|08.11.2026 · 0:09 h · ohne Track" &&
          lines[2]!.endsWith("|03.05.2026 · 1:05 h") &&
          boxes.join() === "false,false,true,true" &&
          // Without a time at the beginning of its day, so below the one with a time.
          order.join() === "later,hand,timed,tour";
        return right || { meta, unconfirmed, lines, boxes, order };
      });

      await run("collapse", async () => {
        await open(await flightAt(14, 15));
        const before = box("map").height;
        sessionStorage.setItem(HEIGHT_KEY, String(before));
        clickElement(el("flight-pane-toggle"));
        return box("map").height > before + 100 || { before, after: box("map").height };
      });
      sessionStorage.setItem(KEY, JSON.stringify(report));
      location.reload();
      return;
    }
    sessionStorage.removeItem(KEY);

    await check("collapse_is_kept", async () => {
      const before = Number(sessionStorage.getItem(HEIGHT_KEY));
      await open(await flightAt(14, 15));
      const toggle = el("flight-pane-toggle");
      const state = () =>
        [toggle.ariaExpanded, visible("flight-pane"), visible("flight-values"), visible("flight-chart")].join();
      const collapsed = state();
      // Only the header line.
      const line = box("flight-pane").height - el("flight-pane").querySelector("header")!.offsetHeight;
      const higher = box("map").height;
      const canvas = view.map.getCanvas().clientHeight;
      await sleep(800); // The map glides to the flight.
      const camera = JSON.stringify(view.camera());
      clickElement(toggle);
      const open2 = state();
      const back = box("map").height;
      const right =
        collapsed === "false,true,false,false" &&
        line <= 2 &&
        higher > before + 100 &&
        Math.abs(canvas - higher) < 2 &&
        open2 === "true,true,true,true" &&
        Math.abs(back - before) < 2 &&
        JSON.stringify(view.camera()) === camera;
      await tours.select(null);
      return right || { before, collapsed, line, higher, canvas, open2, back };
    });

    await check("question_survives_reload_and_focus", async () => {
      await until("question shown", () => questions().length === 1);
      const [question] = (await real.toursOverview()).questions;
      const wanted =
        `Ist „Flymaster,Test“ (14.11.2026, ${clock(question!.start_ms)}–${clock(question!.end_ms)}) ` +
        "derselbe Flug wie „Flug vom 14.11.2026“?";
      const item = questions()[0]!;
      const shown = item.querySelector(".text")!.textContent;
      const labels = buttons(item).map((button) => button.textContent);
      const filters = [el<HTMLSelectElement>("tour-kind").value, el<HTMLSelectElement>("tour-period").value, el("tour-range").hidden];
      choose("tour-period", "range");
      const from = el<HTMLInputElement>("tour-from");
      clickElement(from);
      from.focus();
      await tours.refresh();
      const date = document.activeElement === from && !el("tour-range").hidden && from.type === "date";
      const yes = buttons(item)[0]!;
      yes.focus();
      await tours.refresh();
      const button = document.activeElement === yes && questions()[0] === item;
      const right =
        shown === wanted && labels.join() === "Ja, derselbe Flug,Nein, eigener Flug" && filters.join() === "all,all,true";
      return (right && date && button) || { shown, wanted, labels, filters, date, button };
    });

    await check("date_filter_in_the_page", async () => {
      choose("tour-period", "range");
      choose("tour-from", "2026-11-15");
      const fromOnly = rows().length;
      choose("tour-kind", "bike");
      const none = text("track-list");
      choose("tour-kind", "all");
      choose("tour-from", "");
      choose("tour-to", "2026-11-14");
      const toOnly = rows().length;
      choose("tour-from", "2026-11-14");
      const day = rows().length;
      const right = fromOnly === 1 && toOnly === 3 && day === 3 && none === "Keine passenden Touren";
      return right || { fromOnly, toOnly, day, none };
    });

    await check("failed_answer_can_be_given_again", async () => {
      await ready();
      const item = questions()[0]!;
      const held = gate();
      let calls = 0;
      api.flightAnswer = async () => {
        calls++;
        await held.opened;
        throw failure;
      };
      clickElement(buttons(item)[0]!);
      // A new list meanwhile does not release them.
      await tours.refresh();
      const busy = buttons(item).every((button) => button.disabled) && questions()[0] === item;
      // Nor does it matter that reading the list fails then.
      api.toursOverview = () => Promise.reject({ code: "storage", message: "list" });
      held.open();
      await until("failure shown", () => text("message").includes("self-test"));
      await until("buttons released", () => buttons(item).every((button) => !button.disabled));
      await sleep(100);
      const released = questions()[0] === item && text("message").includes("self-test");
      // The same for "Nein", and for an original that is missing.
      api.toursOverview = real.toursOverview;
      api.flightAnswer = () => Promise.reject({ code: "flight_file", message: "missing" });
      await ready();
      clickElement(buttons(item)[1]!);
      await until("missing file shown", () => text("message").startsWith(t("error.flight_file")));
      await until("buttons released again", () => buttons(item).every((button) => !button.disabled));
      return (busy && released && calls === 1 && questions().length === 1) || { busy, released, calls };
    });

    await check("changed_question_is_shown", async () => {
      await ready();
      const item = questions()[0]!;
      const sky = await flightAt(14, 15);
      api.flightAnswer = () => Promise.reject({ code: "flight_question_changed", message: "changed" });
      changeOverview((overview) => {
        overview.questions[0]!.flight = sky;
        overview.flights.find((one) => one.id === sky)!.takeoff_site = "Anderer Platz";
      });
      clickElement(buttons(item)[0]!);
      await until("new question", () => questions().length === 1 && questions()[0] !== item);
      await until("message", () => text("message") === "Die Frage hat sich geändert.");
      const now = questions()[0]!;
      const right =
        now.querySelector(".text")!.textContent!.endsWith("derselbe Flug wie „Anderer Platz“?") &&
        buttons(now).every((button) => !button.disabled);
      // The title follows the list in the same line.
      changeOverview((overview) => {
        overview.questions[0]!.flight = sky;
        overview.flights.find((one) => one.id === sky)!.takeoff_site = "Neuer Platz";
      });
      await tours.refresh();
      const renamed = questions()[0] === now && now.textContent!.includes("„Neuer Platz“");
      return (right && renamed) || { text: now.textContent, message: text("message") };
    });

    // Below, all waits are fixed times: what counts is when a click comes.
    const gaggleId = await flightAt(14, 13);
    /** The questions with these recordings, and what is answered; `work` is what an answer does. */
    const ask = async (recordings: string[], work: (recording: string) => Promise<void>) => {
      const state = { recordings, label: "Gerät", calls: [] as string[], work };
      changeOverview((overview) => {
        const { start_ms, end_ms } = overview.questions[0] ?? { start_ms: 0, end_ms: 60_000 };
        overview.questions = state.recordings.map((recording) => ({
          recording, label: state.label, start_ms, end_ms, flight: gaggleId,
        }));
      });
      api.flightAnswer = async (recording, _flight, same) => {
        state.calls.push(`${recording}:${same}`);
        await state.work(recording);
        return gaggleId;
      };
      await tours.refresh();
      await sleep(1200);
      return state;
    };
    const yes = (i = 0) => buttons(questions()[i]!)[0]!;

    await check("double_click_leaves_the_next_question", async () => {
      const state = await ask(["a", "b"], async (recording) => {
        state.recordings = state.recordings.filter((one) => one !== recording);
      });
      const point = middle(yes());
      const next = yes(1);
      clickPoint(...point, 1);
      await until("first gone", () => questions().length === 1);
      await sleep(250);
      const same = clickPoint(...point, 2) === next;
      await sleep(100);
      const open = questions().length === 1 && yes() === next && !next.disabled;
      const once = state.calls.join();
      await sleep(1200);
      clickPoint(...middle(next), 1);
      await until("second gone", () => questions().length === 0);
      return (same && open && once === "a:true" && state.calls.join() === "a:true,b:true") || { same, open, once, calls: state.calls };
    });

    await check("double_click_leaves_a_new_question", async () => {
      // It comes only with the list read after the answer, later than any lock from the answer.
      const state = await ask(["a"], async () => {
        state.recordings = ["c"];
        const read = api.toursOverview;
        api.toursOverview = async () => {
          await sleep(1200);
          return read();
        };
      });
      const point = middle(yes());
      clickPoint(...point, 1);
      await until("first gone", () => questions().length === 0);
      await until("new question", () => questions().length === 1);
      await sleep(250);
      const same = clickPoint(...point, 2) === yes();
      await sleep(100);
      const once = state.calls.join();
      if (once !== "a:true") return { same, once };
      await sleep(1200);
      clickPoint(...middle(yes()), 1);
      return (same && state.calls.join() === "a:true,c:true") || { same, once, calls: state.calls };
    });

    await check("double_click_leaves_changed_and_released_questions", async () => {
      const found: Record<string, string> = {};
      // Released after a slow failure, with and without another question in its place.
      for (const code of ["flight_question_changed", "flight_file"]) {
        const state = await ask(["a"], async () => {
          if (code === "flight_question_changed") state.recordings = ["d"];
          await sleep(1200);
          throw { code, message: "self-test" };
        });
        clickPoint(...middle(yes()), 1);
        await until("answer failed", () => text("message") !== "" && questions().length === 1 && !yes().disabled);
        await sleep(250);
        clickPoint(...middle(yes()), 2);
        await sleep(100);
        found[code] = String(state.calls.length);
        await sleep(1200);
        clickPoint(...middle(yes()), 1);
        found[code] += state.calls.length;
        await until("failed again", () => !yes().disabled);
      }
      // Changed in place by a new list.
      const state = await ask(["a"], () => Promise.resolve());
      state.label = "Gerat";
      await tours.refresh();
      await sleep(250);
      clickPoint(...middle(yes()), 2);
      found.in_place = String(state.calls.length);
      // Moved: the one above went with a new list.
      state.recordings = ["a", "b"];
      await tours.refresh();
      await sleep(1200);
      state.recordings = ["b"];
      await tours.refresh();
      await sleep(250);
      clickPoint(...middle(yes()), 2);
      found.moved = String(state.calls.length);
      // Lists without a change lock nothing.
      await sleep(1200);
      await tours.refresh();
      clickPoint(...middle(yes()), 1);
      found.unchanged = String(state.calls.length);
      const right = JSON.stringify(found) ===
        JSON.stringify({ flight_question_changed: "12", flight_file: "12", in_place: "0", moved: "0", unchanged: "1" });
      return right || found;
    });

    await check("one_answer_at_a_time", async () => {
      const held = gate();
      const state = await ask(["a", "b"], async (recording) => {
        await held.opened;
        state.recordings = state.recordings.filter((one) => one !== recording);
      });
      const other = yes(1);
      other.focus();
      clickPoint(...middle(yes()), 1);
      await sleep(1200);
      clickPoint(...middle(other), 1);
      const calls = state.calls.join();
      const focus = document.activeElement === other;
      held.open();
      await until("first gone", () => questions().length === 1);
      return (calls === "a:true" && focus && document.activeElement === other) || { calls, focus };
    });

    await check("long_presses_and_held_keys_answer_once", async () => {
      const found: Record<string, number | boolean> = {};
      const state = await ask(["a", "b"], async () => {
        throw { code: "flight_file", message: "self-test" };
      });
      // Pressed before the question changes, let go long after.
      const point = middle(yes());
      pressAt(...point, 1, "mousedown");
      state.label = "Gerat";
      await tours.refresh();
      await sleep(1200);
      pressAt(...point, 1, "mouseup");
      pressAt(...point, 1, "click");
      found.long_press = state.calls.length;
      // Keys of a script do not click by themselves. Not every event of a held key may say that it is one.
      const key = (type: string, repeat = false) =>
        document.activeElement!.dispatchEvent(new KeyboardEvent(type, { key: "Enter", repeat, bubbles: true, cancelable: true }));
      const enter = (repeat = false) => {
        if (key("keydown", repeat)) (document.activeElement as HTMLElement).click();
      };
      yes().focus();
      enter();
      found.enter = state.calls.length;
      await until("released", () => !yes().disabled && text("message") !== "");
      await sleep(1200);
      yes().focus();
      enter();
      enter(true);
      yes(1).focus();
      enter();
      found.held = state.calls.length;
      key("keyup");
      enter();
      key("keyup");
      found.again = state.calls.length;
      await until("released again", () => !yes(1).disabled);
      // Once answered, no other answer button gets the focus.
      state.work = async (recording) => {
        state.recordings = state.recordings.filter((one) => one !== recording);
      };
      await sleep(1200);
      yes().focus();
      enter();
      key("keyup");
      await until("first gone", () => questions().length === 1);
      await sleep(1200);
      found.focus_stays_out = !el("flight-questions").contains(document.activeElement);
      const right = JSON.stringify(found) ===
        JSON.stringify({ long_press: 0, enter: 1, held: 1, again: 2, focus_stays_out: true });
      return right || found;
    });

    await check("clicks_without_a_press", async () => {
      // As from a screen reader: the click comes alone, with no mouse or key.
      const found: Record<string, string> = {};
      choose("tour-period", "range");
      const field = el("tour-from");
      const mouse = (type: string) => field.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true }));
      const key = (type: string, name: string) =>
        field.dispatchEvent(new KeyboardEvent(type, { key: name, bubbles: true, cancelable: true }));
      const elsewhere: Record<string, () => void> = {
        click: () => ["mousedown", "mouseup", "click"].forEach(mouse),
        drag: () => void mouse("mousedown"),
        selection: () => ["mousedown", "mouseup"].forEach(mouse),
        enter: () => ["keydown", "keyup"].forEach((type) => key(type, "Enter")),
        space: () => ["keydown", "keyup"].forEach((type) => key(type, " ")),
        enter_without_end: () => void key("keydown", "Enter"),
        space_without_end: () => void key("keydown", " "),
      };
      for (const [name, press] of Object.entries(elsewhere)) {
        const state = await ask(["a"], () => Promise.resolve());
        press();
        state.label = "Gerat";
        await tours.refresh();
        await sleep(250);
        yes().click();
        const during = state.calls.length;
        // That click must not be what makes the next one count.
        press();
        state.label = "Gerät 2";
        await tours.refresh();
        await sleep(1200);
        yes().click();
        found[name] = `${during},${state.calls.length}`;
        for (const one of ["Enter", " "]) key("keyup", one);
        mouse("mouseup");
        await sleep(300);
      }
      const wrong = Object.entries(found).filter(([, calls]) => calls !== "0,1");
      return wrong.length === 0 || found;
    });

    await check("space_counts_from_its_press", async () => {
      const state = await ask(["a"], () => Promise.resolve());
      const space = (type: string) =>
        yes().dispatchEvent(new KeyboardEvent(type, { key: " ", bubbles: true, cancelable: true }));
      // Pressed before the question changes, let go long after: that is when it clicks.
      space("keydown");
      state.label = "Gerat";
      await tours.refresh();
      await sleep(1200);
      space("keydown");
      space("keyup");
      yes().click();
      const held = state.calls.length;
      await sleep(300);
      space("keydown");
      space("keyup");
      yes().click();
      return (held === 0 && state.calls.length === 1) || { held, calls: state.calls.length };
    });

    await check("texts_are_no_markup", async () => {
      const markup = "<img src=x onerror=\"document.title='broken'\"><b>$&</b>";
      changeOverview((overview) => {
        for (const question of overview.questions) question.label = markup;
        for (const flight of overview.flights) flight.takeoff_site = markup;
      });
      await tours.refresh();
      await sleep(100);
      const shown = `${text("flight-questions")} ${text("track-list")}`.split(markup).length - 1;
      const elements = document.querySelectorAll("#tours img, #tours b").length;
      return (shown === 6 && elements === 0 && document.title === "ZeroGrid Base") || { shown, elements };
    });

    await check("damaged_entries", async () => {
      choose("tour-kind", "flight");
      const before = text("flight-total-text");
      const wild = [
        entryOf("wild-1", { takeoff_site: " " }),
        entryOf("wild-2", { start_ms: 9e18, date: "2026-13-45" }),
        entryOf("wild-3", { start_ms: -9e18, date: "", has_track: false }),
      ];
      const ids = [...wild.map((one) => one.id), "bare", "lost"];
      changeOverview((overview) => {
        overview.tracks.push(
          ...wild.map((one) => trackOf(one.id, "flight", null)),
          trackOf("bare", "flight", new Date(2026, 3, 2, 9).getTime()),
          { ...trackOf("lost", "flight", 9e18), created_at_ms: -9e18 },
          ...Array.from({ length: 500 }, (_, i) => trackOf(`tour-${i}`, "hike", Date.UTC(2020, 0, 1 + i))),
        );
        overview.flights.push(...wild);
        overview.questions.push({ recording: "r", label: "X", flight: "bare", start_ms: 9e18, end_ms: 9e18 });
      });
      const started = performance.now();
      await tours.refresh();
      const listed = ids.every((id) => rowIds().includes(id));
      const total = text("flight-total-text");
      const bare = [row("bare").textContent, tick("bare") === null];
      const asks = questions().length;
      choose("tour-period", "range");
      choose("tour-from", "2026-01-01");
      choose("tour-to", "2026-12-31");
      const inYear = ids.filter((id) => rowIds().includes(id)).join();
      choose("tour-from", "");
      choose("tour-to", "");
      choose("tour-kind", "all");
      choose("tour-period", "all");
      const many = rows().length;
      const ms = performance.now() - started;
      const bad = /Invalid|NaN|undefined|null/.exec(text("tours"));
      const blank = tours.titleOf("wild-1");
      const right =
        listed &&
        blank === "Flug vom 15.06.2026" &&
        // The three with an entry count, without a duration; the two without one do not.
        total.startsWith("16 Flüge · mindestens ") &&
        bare.join() === "Flug vom 02.04.202602.04.2026,true" &&
        inYear === "wild-1,wild-2,wild-3,bare" &&
        many === 509 &&
        asks === 2 &&
        bad === null &&
        ms < 5000;
      return right || { before, listed, total, bare, inYear, many, asks, bad, blank, ms };
    });

    await check("older_lists_do_not_win", async () => {
      choose("tour-kind", "flight");
      const held = gate();
      let waiting = 0;
      api.toursOverview = async () => {
        const overview = await real.toursOverview();
        if (waiting++ === 0) await held.opened;
        else throw failure;
        return overview;
      };
      const older = tours.refresh().catch(() => undefined);
      await until("read held", () => waiting === 1);
      await backToList();
      clickElement(el("flight-start-edit"));
      choose("flight-start-count", "11");
      clickElement(el("flight-start-save"));
      await until("saved", () => text("flight-total-text").startsWith("14 Flüge · "));
      held.open();
      await older;
      await until("failure shown", () => text("message").includes("self-test"));
      const kept = text("flight-total-text");
      await real.flightSetStartValue({ flights: 10, minutes: 150 });
      return kept.startsWith("14 Flüge · ") || kept;
    });

    await check("answers", async () => {
      const gaggle = await flightAt(14, 13);
      await open(gaggle);
      await ready();
      const item = questions()[0]!;
      const [yes, no] = buttons(item);
      const calls: string[] = [];
      api.flightAnswer = (recording, flight, same) => {
        calls.push(`${flight === gaggle}:${same}`);
        return real.flightAnswer(recording, flight, same);
      };
      clickElement(yes!);
      const locked = yes!.disabled && no!.disabled;
      clickElement(yes!);
      clickElement(no!);
      await until("question gone", () => questions().length === 0);
      // The open flight is loaded again.
      await until("recording added", () => tours.selected()?.flight?.recordings.length === 2);
      const shown = [rows().length, el("flight-questions").hidden, text("message")];
      const left = (await real.toursOverview()).questions.length;
      const right = locked && calls.join() === "true:true" && shown.join() === "4,true," && left === 0;
      return (right && tours.selected()?.record.id === gaggle) || { locked, calls, shown, left };
    });

    await check("answered_shell_opens_the_flight", async () => {
      const sky = await flightAt(14, 15);
      const before = new Set(rowIds());
      await tours.importPaths([await write("shell.igc", markedWithoutTakeoff(15, 10))]);
      const shell = rowIds().find((id) => !before.has(id))!;
      const imported = tours.selected()?.record.id === shell && el<HTMLInputElement>("track-name").disabled;
      await real.flightConfirm(shell);
      await tours.refresh();
      const item = questions()[0]!;
      // Its details come only once it is gone, and then they fail: no error, as the answer is why.
      const held = gate();
      let waiting = false;
      api.trackDetail = async (id) => {
        if (id === shell) {
          waiting = true;
          await held.opened;
        }
        return real.trackDetail(id);
      };
      await backToList();
      clickElement(row(shell));
      await until("shell being loaded", () => waiting);
      await ready();
      clickElement(buttons(item)[0]!);
      await until("flight shown", () => tours.selected()?.record.id === sky);
      held.open();
      await sleep(300);
      const right =
        imported &&
        !rowIds().includes(shell) &&
        rows().length === 4 &&
        questions().length === 0 &&
        tours.selected()?.record.id === sky &&
        tours.selected()?.flight?.recordings.length === 2 &&
        text("message") === "";
      return right || { imported, rows: rowIds(), selected: tours.selected()?.record.id, message: text("message") };
    });

    await check("answer_no_makes_a_flight", async () => {
      const before = new Set(rowIds());
      await tours.importPaths([await write("own.igc", markedWithoutTakeoff(15, 9))]);
      const shell = rowIds().find((id) => !before.has(id))!;
      await real.flightConfirm(shell);
      await tours.refresh();
      const name = el<HTMLInputElement>("track-name");
      const locked = name.disabled;
      await ready();
      clickElement(buttons(questions()[0]!)[1]!);
      await until("question answered", () => questions().length === 0 && !name.disabled);
      const confirmed = tours.item(shell)?.flight?.confirmed === true && tours.selected()?.record.id === shell;
      deleteInMenu();
      await until("deleted", () => !rowIds().includes(shell));
      return (locked && confirmed && rows().length === 4 && tours.selected() === null) || { locked, confirmed };
    });

    await check("flights_have_no_tour_controls", async () => {
      const [sky, unconfirmed] = [await flightAt(14, 15), await flightAt(14, 17)];
      const state = () =>
        [el<HTMLInputElement>("track-name").disabled, el("track-export").hidden, el("track-stats").hidden].join();
      await open(unconfirmed);
      const first = state();
      await open(sky);
      const second = state();
      // A new list is enough to lock and release the name.
      changeOverview((overview) => {
        overview.flights.find((one) => one.id === sky)!.confirmed = false;
      });
      await tours.refresh();
      const relocked = state();
      api.toursOverview = real.toursOverview;
      await tours.refresh();
      const released = state();
      // Not even without its data.
      api.trackDetail = async (id) => ({ ...(await real.trackDetail(id)), flight: null });
      await open(unconfirmed);
      const third = state();
      const name = el<HTMLInputElement>("track-name").value;
      return (
        (first === "true,false,true" &&
          second === "false,false,true" &&
          relocked === "true,false,true" &&
          released === "false,false,true" &&
          // Without its data, there is nothing to export either.
          third === "true,true,true" &&
          text("track-export") === "IGC speichern …" &&
          name === "Flug vom 14.11.2026") ||
        [first, second, relocked, released, third, name]
      );
    });

    await check("filters_keep_open_and_ticks", async () => {
      const [shown, other] = [await flightAt(14, 15), await flightAt(14, 13)];
      // Ticked in the list, then the other one is opened.
      await backToList();
      clickElement(tick(other)!);
      await open(shown);
      const both = [shown, other].sort().join();
      await until("both on the map", () => drawnIds() === both);
      const color = drawn.find((line) => line.id === other)!.color;
      choose("tour-kind", "hike");
      await until("one on the map", () => drawnIds() === shown);
      const filtered = [rowIds().join() === shown, view.tourCount() === 1, tours.selected()?.record.id === shown];
      choose("tour-kind", "all");
      await until("both again", () => drawnIds() === both);
      const back = [tick(other)!.checked, drawn.find((line) => line.id === other)!.color === color, rows().length === 4];
      return [...filtered, ...back].every((ok) => ok) || { filtered, back };
    });

    await check("filter_while_a_flight_loads", async () => {
      const [first, second] = [await flightAt(14, 15), await flightAt(15, 13)];
      await open(first);
      const held = gate();
      let waiting = false;
      api.trackDetail = async (id) => {
        const detail = await real.trackDetail(id);
        if (id === second) {
          waiting = true;
          await held.opened;
        }
        return detail;
      };
      await backToList();
      clickElement(row(second));
      await until("being loaded", () => waiting);
      choose("tour-kind", "hike");
      const during = rowIds().join() === second;
      held.open();
      await until("shown", () => tours.selected()?.record.id === second);
      await until("drawn", () => drawnIds() === second);
      return (during && rowIds().join() === second) || { during, rows: rowIds(), drawn: drawnIds() };
    });

    await check("a_flight_that_cannot_be_loaded_stops_no_other", async () => {
      const [shown, good, bad] = [await flightAt(14, 15), await flightAt(14, 13), await flightAt(14, 17)];
      // Ticks are set in the list; the flight is opened afterwards.
      await backToList();
      if (!tick(good)!.checked) clickElement(tick(good)!);
      // Nothing loaded before is used.
      await tours.received(bad);
      api.trackDetail = (id) => (id === bad ? Promise.reject(failure) : real.trackDetail(id));
      clickElement(tick(bad)!);
      await until("failure shown", () => text("message").includes("self-test"));
      await until("tick taken away", () => !tick(bad)!.checked);
      api.trackDetail = real.trackDetail;
      await open(shown);
      await until("both drawn", () => drawnIds() === [shown, good].sort().join(), 3000).catch(() => undefined);
      const both = drawnIds() === [shown, good].sort().join();
      await tours.refresh();
      await backToList();
      clickElement(tick(good)!);
      await open(shown);
      await until("one left", () => drawnIds() === shown);
      return both || drawnIds();
    });

    await check("import_reveals", async () => {
      const old = await flightAt(15, 13);
      await open(old);
      deleteInMenu();
      await until("deleted", () => !rowIds().includes(old));
      const closed = tours.selected() === null;
      // "Nein" first: nothing happens, and the photo goes nowhere.
      const shown = await flightAt(14, 15);
      await open(shown);
      choose("tour-kind", "hike");
      choose("tour-period", "last_year");
      const before = await stored();
      answer(false);
      await tours.importPaths([file("damaged.igc"), photo]);
      const declined = [...asked];
      const message = text("message");
      const same = (await stored()) === before && (await real.trackDetail(shown)).media.length === 0;
      // "Ja", with the file twice: one question, and the photo goes into the new flight.
      answer(true);
      await tours.importPaths([photo, file("damaged.igc"), file("damaged.igc")]);
      const made = await flightAt(15, 13);
      const question = "Der Flug vom 15.11.2026 wurde in Base gelöscht. Neu anlegen?";
      const second = text("message");
      const right =
        closed &&
        same &&
        declined.join("|") === question &&
        message.includes("1 Datei nicht hinzugefügt: damaged.igc") &&
        message.includes("1 Datei nicht hinzugefügt: a.jpg") &&
        asked.join("|") === question &&
        second.includes("1 Flug importiert · 1 Flug schon vorhanden") &&
        made !== old &&
        el<HTMLSelectElement>("tour-kind").value === "all" &&
        el<HTMLSelectElement>("tour-period").value === "all" &&
        tours.selected()?.record.id === made &&
        tours.selected()?.media.length === 1 &&
        row(made).hasAttribute("data-selected");
      return right || { closed, same, declined, message, asked, second };
    });

    await check("reveal_reads_the_list_first", async () => {
      const before = new Set(rowIds());
      choose("tour-kind", "hike");
      const id = await real.flightAdd({ date: "2026-11-08", start_ms: null, duration_s: null });
      tours.reveal(id);
      await until("revealed", () => rowIds().includes(id));
      const reset = el<HTMLSelectElement>("tour-kind").value === "all" && el<HTMLSelectElement>("tour-period").value === "all";
      const others = [...before].every((one) => rowIds().includes(one));
      // What fits the filters leaves them alone.
      choose("tour-kind", "flight");
      tours.reveal(id);
      const kind = el<HTMLSelectElement>("tour-kind").value;
      const trackless = tick(id) === null && text("flight-total-text").includes("mindestens");
      await open(id);
      const title = el<HTMLInputElement>("track-name").value;
      deleteInMenu();
      await until("deleted", () => !rowIds().includes(id));
      return (reset && others && kind === "flight" && trackless && title === "Flug vom 08.11.2026") || { reset, others, kind, title };
    });

    await check("known_files_renew_what_is_open", async () => {
      // Such a file may complete a flight, e.g. if its original was missing.
      const [shown, ticked] = [await flightAt(14, 15), await flightAt(15, 13)];
      await backToList();
      if (!tick(ticked)!.checked) clickElement(tick(ticked)!);
      await open(shown);
      await sleep(200);
      const loaded: string[] = [];
      api.flightImport = async () => ({ kind: "known", flight: shown });
      api.trackDetail = (id) => {
        loaded.push(id);
        return real.trackDetail(id);
      };
      await tours.importPaths(["known.igc"]);
      const right = loaded.includes(shown) && loaded.includes(ticked) && tours.selected()?.record.id === shown;
      await backToList();
      clickElement(tick(ticked)!);
      return right || loaded;
    });

    await check("broken_file_does_not_stop", async () => {
      // The extension counts in capitals, too.
      const broken = await write("OHNE-DATUM.IGC", "AXXXFIX\r\nB1300004530000N02000000WA0000001480\r\n");
      const before = await stored();
      await tours.importPaths([broken, file("sky.igc")]);
      const message = text("message");
      const right =
        message.includes("1 Datei nicht importiert: OHNE-DATUM.IGC") &&
        message.includes(t("error.flight_no_date")) &&
        message.includes("1 Flug schon vorhanden");
      return (right && (await stored()) === before) || message;
    });

    let handId = "";
    await check("hand_flight", async () => {
      const before = new Set(rowIds());
      choose("tour-kind", "hike");
      const opened = el("flight-new").hidden === true;
      await backToList();
      clickElement(el("flight-add"));
      // "Speichern" of the form is the one main action while it is open.
      const oneMain = visiblePrimaries().map((button) => button.id).join() === "flight-new-save";
      const form = ["flight-new-date", "flight-new-start", "flight-new-duration"];
      const values = () => form.map((id) => input(id).value).join();
      const first = values();
      // "Abbrechen" drops what was typed, another click on "+ Flug" does not.
      fill("flight-new-duration", "1:11");
      await backToList();
      clickElement(el("flight-add"));
      const stays = input("flight-new-duration").value;
      clickElement(el("flight-new-cancel"));
      const cancelled = el("flight-new").hidden && visiblePrimaries().map((button) => button.id).join() === "track-import";
      await backToList();
      clickElement(el("flight-add"));
      const again = values();
      const calls: string[] = [];
      api.flightAdd = async (hand) => {
        calls.push(JSON.stringify(hand));
        throw failure;
      };
      // Wrong values stay and are marked.
      const refused: boolean[] = [];
      for (const [id, value, good] of [
        ["flight-new-date", "2999-01-01", "2026-11-08"],
        ["flight-new-date", "", "2026-11-08"],
        ["flight-new-duration", "9", ""],
        ["flight-new-duration", "0:00", ""],
        ["flight-new-duration", "24:01", ""],
      ] as const) {
        fill(id, value);
        el("message").textContent = "";
        clickElement(el("flight-new-save"));
        refused.push(
          calls.length === 0 && input(id).value === value && input(id).ariaInvalid === "true" && text("message") !== "",
        );
        fill(id, good);
      }
      clickElement(el("flight-new-save"));
      await until("failure shown", () => text("message").includes("self-test"));
      await until("form released", () => !el<HTMLButtonElement>("flight-new-save").disabled);
      const kept = !el("flight-new").hidden && values() === "2026-11-08,,";
      const filter = el<HTMLSelectElement>("tour-kind").value;
      api.flightAdd = (hand) => {
        calls.push(JSON.stringify(hand));
        return real.flightAdd(hand);
      };
      calls.length = 0;
      clickElement(el("flight-new-save"));
      clickElement(el("flight-new-save"));
      await until("flight open", () => tours.selected() !== null && !before.has(tours.selected()!.record.id));
      handId = tours.selected()!.record.id;
      const shown = [
        el("flight-new").hidden,
        el("tab-logbook").hidden,
        el<HTMLSelectElement>("tour-kind").value,
        rows().length - before.size,
        row(handId).querySelector(".zg-list-facts")!.textContent,
        tick(handId) === null,
        input("track-name").value,
        el("track-export").hidden,
        el("flight-recordings").hidden,
        HAND.map((id) => input(id).value).join("|"),
      ].join();
      choose("tour-kind", "flight");
      const total = text("flight-total-text");
      fill("flight-duration", "0:09");
      await until("duration counts", () => !text("flight-total-text").includes("mindestens"));
      const meta = row(handId).querySelector(".zg-list-facts")!.textContent;
      const hand = JSON.stringify((await flightOf(handId)).hand);
      const right =
        opened &&
        oneMain &&
        first === `${localDay(Date.now())},,` &&
        stays === "1:11" &&
        cancelled &&
        again === first &&
        refused.every((ok) => ok) &&
        kept &&
        filter === "hike" &&
        calls.join() === '{"date":"2026-11-08","start_ms":null,"duration_s":null}' &&
        shown === "true,false,all,1,08.11.2026 · ohne Track,true,Flug vom 08.11.2026,true,true,2026-11-08||" &&
        total.includes("mindestens") &&
        meta === "08.11.2026 · 0:09 h · ohne Track" &&
        hand === '{"date":"2026-11-08","start_ms":null,"duration_s":540}';
      return right || { opened, oneMain, first, stays, cancelled, again, refused, kept, filter, calls, shown, total, meta, hand };
    });

    await check("double_click_opens_no_other_flight", async () => {
      const other = await flightAt(14, 15);
      const before = new Set(rowIds());
      await backToList();
      clickElement(el("flight-add"));
      const saveAt = middle(el("flight-new-save"));
      clickPoint(...saveAt, 1);
      await until("flight open", () => tours.selected() !== null && !before.has(tours.selected()!.record.id));
      const made = tours.selected()!.record.id;
      // The second click of a double click lands where "Speichern" was; the new flight now
      // takes the place of the list, so no row of the list can be there.
      clickPoint(...saveAt, 2);
      await sleep(200);
      const stays = tours.selected()?.record.id === made && !el("track-detail").hidden;
      await sleep(800);
      await openTour(other);
      await until("other flight open", () => tours.selected()?.record.id === other);
      await remove(made);
      return stays;
    });

    // An opened flight: its logbook first, four tiles of the flight, no "Alle Werte".
    await check("flight_view", async () => {
      const found: Record<string, unknown> = {};
      const tiles = () =>
        [...el("track-tiles").querySelectorAll<HTMLElement>(".zg-tile")].map((tile) => [
          tile.querySelector(".zg-tile-label")?.textContent ?? "",
          `${tile.querySelector(".zg-tile-value")?.textContent ?? ""} ${tile.querySelector(".zg-tile-unit")?.textContent ?? ""}`.trim(),
        ]);
      const chosen = () =>
        [...document.querySelectorAll<HTMLElement>("#track-detail [role=tab]")]
          .filter((tab) => tab.getAttribute("aria-selected") === "true")
          .map((tab) => tab.dataset.tab)
          .join();
      const tabs = () =>
        [...document.querySelectorAll<HTMLElement>("#track-detail [role=tab]")]
          .filter((tab) => !tab.hidden)
          .map((tab) => tab.textContent)
          .join(", ");
      const labels = "Flugzeit,Höchster Punkt,Höhenunterschied,Strecke";
      await open(handId);
      const hand = tiles();
      found.first_tab = chosen() === "logbook" || chosen();
      found.hand_tiles =
        (hand.map(([label]) => label).join() === labels &&
          hand.filter(([, value]) => value === "–").length === 3 &&
          hand[0]![1] !== "–") ||
        hand;
      found.tab_order = tabs() === "Flugbuch, Fotos, Notizen" || tabs();
      found.no_all_values = el("track-all").hidden;
      const sky = await flightAt(14, 15);
      await open(sky);
      const recorded = tiles();
      found.recorded_tiles =
        (recorded.map(([label]) => label).join() === labels && recorded.every(([, value]) => value !== "–")) || recorded;
      found.first_tab_again = chosen() === "logbook" || chosen();
      // No main action in accent in the logbook either.
      found.no_main_action = visiblePrimaries().length === 0 || visiblePrimaries().map((button) => button.id);
      return Object.values(found).every((one) => one === true) || found;
    });

    await check("hand_times_are_local", async () => {
      await open(handId);
      const hand = async () => JSON.stringify((await flightOf(handId)).hand);
      const is = (date: string, start_ms: number | null) => JSON.stringify({ date, start_ms, duration_s: 540 });
      fill("flight-start-at", "10:15");
      const start = new Date(2026, 10, 8, 10, 15).getTime();
      await untilCore("time stored", async () => (await hand()) === is("2026-11-08", start));
      // Seconds that are not shown stay, until the time itself is changed.
      const exact = start + 12_345;
      await real.flightChange(handId, { field: "hand", value: { date: "2026-11-08", start_ms: exact, duration_s: 600 } });
      await tours.received(handId);
      fill("flight-duration", "0:09");
      await untilCore("duration stored", async () => (await hand()) === is("2026-11-08", exact));
      fill("flight-date", "2026-11-07");
      await untilCore("date stored", async () => (await hand()).startsWith('{"date":"2026-11-07","start_ms":'));
      const moved = (await flightOf(handId)).hand!.start_ms!;
      fill("flight-start-at", "");
      await untilCore("time gone", async () => (await hand()) === is("2026-11-07", null));
      fill("flight-date", "2026-11-08");
      await untilCore("date back", async () => (await hand()) === is("2026-11-08", null));
      return localDay(moved) === "2026-11-07" && localTime(moved, false) === "10:15";
    });

    await check("wrong_input_stays_and_is_not_sent", async () => {
      const other = await flightAt(14, 15);
      await open(handId);
      const calls: string[] = [];
      api.flightChange = async (_id, change) => void calls.push(change.field);
      const before = flightLog.newEdits();
      const found: unknown[] = [];
      const state = () => [input("flight-duration").value, input("flight-duration").ariaInvalid, calls.length].join();
      fill("flight-duration", "0:75");
      found.push(state(), text("message") === t("flights.duration_invalid"));
      await tours.received(handId);
      found.push(state(), await flightLog.flush(500), flightLog.newEdits() - before);
      // Trying again is no new edit, another wrong value is one.
      found.push(await flightLog.flush(500), flightLog.newEdits() - before);
      await open(other);
      found.push(input("flight-duration").ariaInvalid !== "true", await flightLog.flush(500));
      await open(handId);
      found.push(state(), flightLog.newEdits() - before);
      fill("flight-duration", "x");
      found.push(flightLog.newEdits() - before);
      fill("flight-duration", "0:09");
      found.push(input("flight-duration").ariaInvalid !== "true", await flightLog.flush(500), calls.length);
      const right = [
        "0:75,true,0", true, "0:75,true,0", "failed", 1, "failed", 1, true, "failed", "0:75,true,0", 1, 2, true, "saved", 0,
      ];
      return JSON.stringify(found) === JSON.stringify(right) || found;
    });

    await check("launch", async () => {
      await open(handId);
      const launch = async () => JSON.stringify((await flightOf(handId)).fields.launch);
      const options = [...el<HTMLSelectElement>("flight-launch").options].map((option) => option.text).join();
      choose("flight-launch", "winch");
      await untilCore("winch stored", async () => (await launch()) === '{"kind":"winch"}');
      const hidden = el("flight-launch-text").hidden;
      choose("flight-launch", "other");
      const shown = !el("flight-launch-text").hidden;
      await tours.received(handId);
      const stays = el<HTMLSelectElement>("flight-launch").value === "other" && !el("flight-launch-text").hidden;
      leave("flight-launch-text");
      const wrong = input("flight-launch-text").ariaInvalid === "true" && (await launch()) === '{"kind":"winch"}';
      fill("flight-launch-text", " Auto ");
      await untilCore("text stored", async () => (await launch()) === '{"kind":"other","text":"Auto"}');
      await until("shown as stored", () => input("flight-launch-text").value === "Auto");
      choose("flight-launch", "");
      await untilCore("removed", async () => (await launch()) === "null");
      const right = options === ",Hangstart,Windenschlepp,Andere" && hidden && shown && stays && wrong;
      return (right && el("flight-launch-text").hidden) || { options, hidden, shown, stays, wrong };
    });

    await check("title_follows_site", async () => {
      await open(handId);
      const titles = () => [row(handId).querySelector(".zg-list-title")!.textContent, input("track-name").value].join();
      fill("flight-takeoff-site", "Lindenberg");
      await until("site in both", () => titles() === "Lindenberg,Lindenberg");
      type("track-name", "Mein Flug");
      input("track-name").dispatchEvent(new Event("change", { bubbles: true }));
      await until("own name", () => titles() === "Mein Flug,Mein Flug");
      fill("flight-takeoff-site", "Sonnenkopf");
      await untilCore("site stored", async () => (await flightOf(handId)).fields.takeoff_site === "Sonnenkopf");
      await until("saved", () => tours.item(handId)?.flight?.takeoff_site === "Sonnenkopf");
      return titles() === "Mein Flug,Mein Flug" || titles();
    });

    await check("typing_is_kept", async () => {
      const other = await flightAt(14, 15);
      const field = input("flight-landing-site");
      await open(handId);
      type("flight-landing-site", "Talwiese ");
      // Only the cursor: WebKitGTK can drop a selected range by itself in a window without the focus.
      field.setSelectionRange(2, 2);
      const now = () => [field.value, field.selectionStart, field.selectionEnd, document.activeElement === field].join();
      await tours.received(handId);
      const during = now();
      // The same while a save runs and its result comes, also once the text equals what is stored.
      const held = gate();
      let calls = 0;
      api.flightChange = async (id, change) => {
        calls++;
        await held.opened;
        return real.flightChange(id, change);
      };
      flightLog.commit();
      const sent = calls;
      type("flight-landing-site", "Talwiese Nord");
      field.setSelectionRange(2, 2);
      held.open();
      await untilCore("first text stored", async () => (await flightOf(handId)).fields.landing_site === "Talwiese");
      await until("list read again", () => tours.selected()?.flight?.fields.landing_site === "Talwiese");
      await tours.received(handId);
      const after = now();
      type("flight-landing-site", "Talwiese  ");
      field.setSelectionRange(2, 2);
      flightLog.commit();
      await tours.received(handId);
      const blanks = now();
      type("flight-landing-site", "Talwiese Süd");
      await openTour(other);
      await until("other flight shown", () => tours.selected()?.record.id === other);
      const theirs = field.value;
      await untilCore("text stored", async () => (await flightOf(handId)).fields.landing_site === "Talwiese Süd");
      const clean = (await flightOf(other)).fields.landing_site;
      const right =
        during === "Talwiese ,2,2,true" &&
        sent === 1 &&
        after === "Talwiese Nord,2,2,true" &&
        blanks === "Talwiese  ,2,2,true" &&
        theirs === "" &&
        clean === null;
      return right || { during, sent, after, blanks, theirs, clean };
    });

    await check("leaving_saves", async () => {
      const found: Record<string, boolean> = {};
      const ways: Record<string, () => void | Promise<void>> = {
        field: () => leave("flight-pilot"),
        enter: () => void input("flight-pilot").dispatchEvent(new Event("change", { bubbles: true })),
        tab: () => clickElement(el("tab-button-notes")),
        section: () => openView("plan"),
        list: () => tours.select(null),
        flush: async () => void (await flightLog.flush(1000)),
      };
      for (const [name, way] of Object.entries(ways)) {
        await openView("tours");
        await open(handId);
        clickElement(el("tab-button-logbook"));
        type("flight-pilot", `Pilot ${name}`);
        await way();
        const stored = async () => (await flightOf(handId)).fields.pilot === `Pilot ${name}`;
        found[name] = await untilCore(name, stored, 2000).then(() => true, () => false);
      }
      await openView("tours");
      return Object.values(found).every((ok) => ok) || found;
    });

    await check("failed_save_is_kept", async () => {
      const other = await flightAt(14, 15);
      const field = input("flight-glider");
      await open(handId);
      let fails = true;
      api.flightChange = (id, change) => {
        if (!fails) return real.flightChange(id, change);
        fails = false;
        return Promise.reject(failure);
      };
      fill("flight-glider", "Testschirm");
      await until("failure shown", () => text("message").includes("self-test"));
      await tours.received(handId);
      const reloaded = field.value;
      await open(other);
      const theirs = field.value;
      await open(handId);
      const back = field.value;
      const missing = (await flightOf(handId)).fields.glider;
      const result = await flightLog.flush(1000);
      const stored = (await flightOf(handId)).fields.glider;
      const right = reloaded === "Testschirm" && theirs !== "Testschirm" && back === "Testschirm" && missing !== "Testschirm";
      return (right && result === "saved" && stored === "Testschirm") || { reloaded, theirs, back, missing, result, stored };
    });

    await check("vanished_flights_do_not_block", async () => {
      const gone = await add();
      await open(gone);
      type("flight-pilot", "Weg");
      await real.trackDelete(gone);
      const flushed = await flightLog.flush(2000);
      await until("not shown any more", () => tours.selected() === null && !rowIds().includes(gone));
      const quiet = text("message");
      // Wrong input of such a flight does not block either.
      const second = await add();
      await open(second);
      fill("flight-duration", "x");
      await open(handId);
      const before = await flightLog.flush(500);
      await remove(second);
      const after = await flightLog.flush(500);
      return (
        (flushed === "saved" && quiet === "" && before === "failed" && after === "saved") ||
        { flushed, quiet, before, after }
      );
    });

    await check("unfinished_entries_are_remembered", async () => {
      const other = await flightAt(14, 15);
      const start_ms = localInstant("2026-11-08", "10:00");
      const id = await real.flightAdd({ date: "2026-11-08", start_ms, duration_s: 600 });
      await tours.refresh();
      const name = tours.titleOf(id)!;
      const notice = t("flights.incomplete", { name });
      const calls: string[] = [];
      api.flightChange = async (flight, change) => {
        calls.push(change.field);
        return real.flightChange(flight, change);
      };
      const before = flightLog.newEdits();
      const edits = () => flightLog.newEdits() - before;
      const state = () =>
        ["flight-date", "flight-start-at", "flight-duration"]
          .map((one) => `${input(one).value}${input(one).ariaInvalid === "true" ? "!" : ""}`)
          .join();
      const stored = async () => {
        const hand = (await flightOf(id)).hand!;
        return [hand.date, hand.start_ms === start_ms, hand.duration_s].join();
      };
      const found: Record<string, unknown> = {};
      await open(id);
      halfType("flight-start-at");
      fill("flight-duration", "0:20");
      const typed = edits();
      // "‹" leaves the flight and says what is missing; opening another one starts afresh.
      await backToList();
      const told = text("message") === notice;
      await open(other);
      found.left = [name !== "", told, await flightLog.flush(500), edits() === typed, typed > 0];
      found.hidden = el("flight-start-at").ariaInvalid !== "true";
      await open(id);
      const restore = ["flight-date-restore", "flight-start-at-restore"].map((one) => el(one));
      const offered = () => restore.map((one) => !one.hidden).join();
      found.names = restore.map((one) => [one.textContent, one.getAttribute("aria-label")].join(" / "));
      found.back = [state(), offered(), await flightLog.flush(500), edits() === typed, await stored(), calls.length];
      await tours.received(id);
      found.reloaded = state();
      // Another value beside it is a new edit, but is not sent alone either.
      fill("flight-duration", "0:30");
      found.beside = [edits() > typed, state(), await flightLog.flush(500), calls.length];
      // An import opens another flight; its summary has the notice, too.
      const again = edits();
      await tours.importPaths([file("../gpx/synthetic_two_segments.gpx")]);
      const summary = text("message");
      const imported = tours.selected()!.record.id;
      found.summary = [imported !== id, summary.includes(notice), summary.includes(t("tracks.imported", { count: 1 }))];
      if (imported !== id) await remove(imported);
      await open(id);
      // A tour has no "Flugbuch", so another tab is open.
      clickElement(el("tab-button-logbook"));
      // Typed and emptied again is no value.
      type("flight-start-at", "12:00");
      halfType("flight-start-at");
      type("flight-start-at", "");
      found.live = [edits() >= again];
      fill("flight-start-at", "11:30");
      found.corrected = [await flightLog.flush(2000), state(), offered(), calls.join()];
      const hand = (await flightOf(id)).hand!;
      found.stored = [hand.start_ms === localInstant("2026-11-08", "11:30"), hand.duration_s];

      // Both at once: a valid value ends only its own mark.
      calls.length = 0;
      halfType("flight-date");
      halfType("flight-start-at");
      await open(other);
      await open(id);
      const both = state();
      // Emptied without a value, the mark stays.
      fill("flight-start-at", "");
      const empty = state();
      fill("flight-date", "2026-11-07");
      found.both = [both, empty, state(), await flightLog.flush(500), calls.length, offered()];
      // Going back ends only its own mark as well: the new date beside it stays and is sent.
      await click(restore[1]!);
      found.restored = [await flightLog.flush(2000), state(), offered(), calls.join()];
      const moved = (await flightOf(id)).hand!;
      found.moved = [moved.date, moved.start_ms === localInstant("2026-11-07", "11:30"), moved.duration_s];
      // The duration was changed beside an unfinished start.
      calls.length = 0;
      halfType("flight-start-at");
      fill("flight-duration", "0:20");
      await open(other);
      await open(id);
      await click(restore[1]!);
      found.duration = [await flightLog.flush(2000), state(), calls.join()];
      const shorter = (await flightOf(id)).hand!;
      found.shorter = [shorter.date, shorter.start_ms === moved.start_ms, shorter.duration_s];
      // Two marks: the first one ends, a second click at once does not end the other. Nothing new, nothing sent.
      calls.length = 0;
      halfType("flight-date");
      halfType("flight-start-at");
      await open(other);
      await open(id);
      await sleep(800);
      clickPoint(...middle(restore[0]!), 1);
      const hits = [2, 1].map((detail) => clickPoint(...middle(restore[1]!), detail) === restore[1]);
      found.twice = [...hits, state(), offered(), await flightLog.flush(500), calls.length];
      await click(restore[1]!);
      found.twiceDone = [await flightLog.flush(500), state(), offered(), calls.length];
      // Without a stored start time, going back means none.
      const bare = await add();
      await open(bare);
      halfType("flight-start-at");
      fill("flight-duration", "0:25");
      await open(other);
      await open(bare);
      fill("flight-start-at", "");
      const marked = state();
      await click(restore[1]!);
      found.bare = [marked, await flightLog.flush(2000), state(), offered(), calls.join()];
      const none = (await flightOf(bare)).hand!;
      found.bareStored = [none.date, none.start_ms, none.duration_s];
      await remove(bare);
      await open(id);

      // One that is gone does not hold the window open.
      halfType("flight-start-at");
      await open(other);
      const held = await flightLog.flush(500);
      await remove(id);
      found.gone = [held, await flightLog.flush(500)];
      const right = {
        left: [true, true, "failed", true, true],
        hidden: true,
        names: [
          "Gespeicherter Wert / Gespeicherter Wert: Datum",
          "Gespeicherter Wert / Gespeicherter Wert: Startzeit",
        ],
        back: ["2026-11-08,!,0:20", "false,true", "failed", true, "2026-11-08,true,600", 0],
        reloaded: "2026-11-08,!,0:20",
        beside: [true, "2026-11-08,!,0:30", "failed", 0],
        summary: [true, true, true],
        live: [true],
        corrected: ["saved", "2026-11-08,11:30,0:30", "false,false", "hand"],
        stored: [true, 1800],
        both: ["!,!,0:30", "!,!,0:30", "2026-11-07,!,0:30", "failed", 0, "false,true"],
        restored: ["saved", "2026-11-07,11:30,0:30", "false,false", "hand"],
        moved: ["2026-11-07", true, 1800],
        duration: ["saved", "2026-11-07,11:30,0:20", "hand"],
        shorter: ["2026-11-07", true, 1200],
        twice: [true, true, "2026-11-07,!,0:20", "false,true", "failed", 0],
        twiceDone: ["saved", "2026-11-07,11:30,0:20", "false,false", 0],
        bare: ["2026-11-08,!,0:25", "saved", "2026-11-08,,0:25", "false,false", "hand"],
        bareStored: ["2026-11-08", null, 1500],
        gone: ["failed", "saved"],
      };
      return JSON.stringify(found) === JSON.stringify(right) || found;
    });

    await check("typed_times_count_until_applied", async () => {
      const gaggle = await flightAt(14, 13);
      const other = await flightAt(14, 15);
      await open(gaggle);
      const name = tours.titleOf(gaggle)!;
      const stored = async () =>
        JSON.stringify((await flightOf(gaggle)).recordings.map((one) => [one.id, one.start_ms, one.end_ms, one.active]));
      const core = await stored();
      const all = (await flightOf(gaggle)).recordings;
      const index = all.findIndex((one) => one.active);
      const active = all[index]!;
      const [start, end] = [active.start_ms, active.end_ms].map((ms) => localTime(ms, true)) as [string, string];
      const later = localTime(active.start_ms + 30_000, true);
      const before = flightLog.newEdits();
      const edits = () => flightLog.newEdits() - before;
      const shown = () => [
        !el("recording-unapplied").hidden && text("recording-unapplied") === t("flights.times.unapplied"),
        !el("recording-discard").hidden,
        ...TIMES.map((id) => `${input(id).value}${input(id).ariaInvalid === "true" ? "!" : ""}`),
      ].join();
      const open_ = `true,true,${later},${end}`;
      const clean = `false,false,${start},${end}`;
      const unapplied = async () => (await flightLog.unappliedTimes(1000)).join();
      const calls: unknown[] = [];
      api.flightSetTimes = async (flight, recording, times) => {
        calls.push(times);
        return real.flightSetTimes(flight, recording, times);
      };
      const found: Record<string, unknown> = { start: [shown(), await unapplied()] };
      // Untried, also after a switch and back.
      type("recording-start", later);
      found.untried = [shown(), edits(), await unapplied(), await flightLog.flush(500)];
      await open(other);
      found.away = [el("recording-unapplied").hidden, await unapplied(), edits()];
      await open(gaggle);
      found.back = [shown(), (await stored()) === core, edits()];
      // "Anzeigen" opens the other flight all the same.
      await emit("transfer:event", {
        kind: "received", track_id: other, name: null, device: "Testtelefon", is_new: true, missing: 0,
      });
      await until("received", () => document.querySelector("#message button") !== null);
      clickElement(document.querySelector<HTMLElement>("#message button")!);
      await until("shown", () => tours.selected()?.record.id === other);
      found.show = [await unapplied()];
      await open(gaggle);
      // A new edit counts; typing the stored time again ends it.
      type("recording-start", localTime(active.start_ms + 31_000, true));
      found.more = edits();
      type("recording-start", start);
      found.same = [shown(), await unapplied()];
      // It is over for good: when the stored times change, the fields follow.
      await real.flightSetTimes(gaggle, active.id, [active.start_ms + 10_000, active.end_ms]);
      await tours.received(gaggle);
      found.follows = [shown(), await unapplied()];
      await real.flightSetTimes(gaggle, active.id, null);
      await tours.received(gaggle);

      // Refused by the core, then a switch.
      type("recording-end", start);
      await click(el("recording-save"));
      await until("refused", () => text("message").startsWith(t("error.flight_invalid")));
      await settled();
      await open(other);
      found.refusedAway = await unapplied();
      await open(gaggle);
      found.refused = [shown(), (await stored()) === core];
      await click(el("recording-discard"));
      found.discarded = [shown(), await unapplied(), calls.length];

      // Another recording is chosen: its line says so, and it still counts.
      type("recording-start", later);
      await click(radio(1 - index));
      await until("other chosen", () => radio(1 - index).checked && !radio(1 - index).disabled);
      const line = () => recordings()[index]!.textContent!.includes(t("flights.times.unapplied_short"));
      found.chosen = [el("recording-unapplied").hidden, line(), await unapplied()];
      await click(radio(index));
      await until("chosen again", () => radio(index).checked && !radio(index).disabled);
      found.again = [shown(), line()];
      // The stored times change meanwhile, and back with "Erkannte Zeiten".
      await real.flightSetTimes(gaggle, active.id, [active.start_ms + 10_000, active.end_ms]);
      await tours.received(gaggle);
      found.changed = shown();
      await click(el("recording-detected"));
      await until("detected", () => el("recording-detected").hidden === true);
      await settled();
      found.detected = [shown(), await unapplied(), (await stored()) === core];

      // A recording or flight that is gone does not count, one that cannot be read does.
      const detail = api.trackDetail;
      api.trackDetail = () => Promise.reject(failure);
      const unread = await unapplied();
      api.trackDetail = () => new Promise(() => undefined);
      const hanging = (await flightLog.unappliedTimes(200)).join();
      api.trackDetail = detail;
      found.unread = [unread, hanging];
      await open(other);
      api.trackDetail = async (id) => {
        const one = await real.trackDetail(id);
        if (id === gaggle) one.flight!.recordings = one.flight!.recordings.filter((each) => each.id !== active.id);
        return one;
      };
      found.gone = await unapplied();
      api.trackDetail = detail;
      await open(gaggle);
      found.forgotten = shown();

      // Unfinished: no time is invented, neither on the way back nor for the core.
      calls.length = 0;
      const count = edits();
      type("recording-end", localTime(active.end_ms - 5000, true));
      halfType("recording-start");
      found.half = [edits() > count, await unapplied()];
      await open(other);
      await open(gaggle);
      const half = shown();
      await click(el("recording-save"));
      found.halfBack = [half, text("message") === t("flights.time_invalid"), calls.length, await unapplied()];
      type("recording-start", "");
      found.halfEmpty = shown();
      type("recording-start", start);
      type("recording-end", end);
      found.halfDone = [shown(), await unapplied(), (await stored()) === core];

      // Discarding takes its button away: the next click of a double click must not delete a stored correction.
      await real.flightSetTimes(gaggle, active.id, [active.start_ms + 10_000, active.end_ms]);
      await tours.received(gaggle);
      const corrected = await stored();
      type("recording-start", later);
      calls.length = 0;
      await sleep(800);
      const detected = el("recording-detected");
      clickPoint(...middle(el("recording-discard")), 1);
      const discarded = el("recording-discard").hidden;
      const hits = [2, 1].map((detail) => clickPoint(...middle(detected), detail) === detected);
      await sleep(300);
      found.second = [discarded, ...hits, calls.length, (await stored()) === corrected];
      // A later one is meant.
      await click(detected);
      await until("detected by a later click", () => detected.hidden === true);
      await settled();
      found.later = [JSON.stringify(calls), (await stored()) === core];
      const near = localTime(active.end_ms - 5000, true);
      const right = {
        start: [clean, ""],
        untried: [open_, 1, name, "saved"],
        away: [true, name, 1],
        back: [open_, true, 1],
        show: [name],
        more: 2,
        same: [clean, ""],
        follows: [`false,false,${localTime(active.start_ms + 10_000, true)},${end}`, ""],
        refusedAway: name,
        refused: [`true,true,${start},${start}`, true],
        discarded: [clean, "", 1],
        chosen: [true, true, name],
        again: [open_, true],
        changed: open_,
        detected: [open_, name, true],
        unread: [name, name],
        gone: "",
        forgotten: clean,
        half: [true, name],
        halfBack: [`true,true,!,${near}`, true, 0, name],
        halfEmpty: `true,true,!,${near}`,
        halfDone: [clean, "", true],
        second: [true, true, true, 0, true],
        later: ["[null]", true],
      };
      return JSON.stringify(found) === JSON.stringify(right) || { found, right };
    });

    await check("delete_waits_and_forgets", async () => {
      const gone = await add();
      await open(gone);
      const held = gate();
      const order: string[] = [];
      api.flightChange = async (id, change) => {
        order.push(`save ${String(change.value)}`);
        await held.opened;
        await real.flightChange(id, change);
        order.push("saved");
      };
      const deletion = gate();
      api.trackDelete = async (id) => {
        order.push("delete");
        await real.trackDelete(id);
        await deletion.opened;
      };
      fill("flight-pilot", "A");
      deleteInMenu();
      deleteInMenu();
      await sleep(200);
      const waits = order.join();
      held.open();
      await until("being deleted", () => order.includes("delete"));
      // Typed while it is deleted: never sent.
      type("flight-pilot", "B");
      deletion.open();
      await until("deleted", () => !rowIds().includes(gone) && tours.selected() === null);
      leave("flight-pilot");
      const flushed = await flightLog.flush(500);
      const once = asked.length;
      const quiet = text("message");
      // A save that failed stops it, until it is saved.
      Object.assign(api, real);
      const kept = await add();
      await open(kept);
      api.flightChange = () => Promise.reject(failure);
      fill("flight-pilot", "C");
      await until("failure shown", () => text("message").includes("self-test"));
      deleteInMenu();
      await until("refused", () => text("message") === t("flights.unsaved"));
      const refused = rowIds().includes(kept) && tours.selected()?.record.id === kept;
      Object.assign(api, real);
      deleteInMenu();
      await until("deleted as well", () => !rowIds().includes(kept));
      const right =
        waits === "save A" && order.join() === "save A,saved,delete" && flushed === "saved" && once === 1 && quiet === "";
      return (right && refused) || { waits, order, flushed, once, quiet, refused };
    });

    await check("delete_names_originals", async () => {
      const found: string[] = [];
      answer(false);
      const gaggle = await flightAt(14, 13);
      for (const id of [gaggle, await flightAt(15, 13), handId]) {
        await open(id);
        deleteInMenu();
        await until("asked", () => asked.length > found.length);
        found.push(asked.at(-1)!);
        await sleep(50);
      }
      const still = [gaggle, handId].every((id) => rowIds().includes(id));
      const right =
        found[0]!.includes("2 originale IGC-Dateien") &&
        /\b1 originale IGC-Datei\b/.test(found[1]!) &&
        !found[2]!.includes("IGC") &&
        found.every((question) => question.includes("Der Flug"));
      return (right && still) || { found, still };
    });

    await check("pane_values", async () => {
      const gaggle = await flightAt(14, 13);
      await open(gaggle);
      clickElement(el("tab-button-logbook"));
      const labels = [...el("flight-values").querySelectorAll("dt")].map((one) => one.textContent).join("|");
      const both = (a: string, b: string) => `${a} / ${b}`;
      const textsOf = (data: FlightData, about: string) => [
        hours(data.duration_s),
        both(clock(data.start_ms), clock(data.end_ms)),
        both(elevation(data.start_altitude_m), elevation(data.end_altitude_m)),
        elevation(data.max_altitude_m),
        elevation(data.start_altitude_m! - data.end_altitude_m!),
        distance(data.distance_m),
        distance(data.straight_distance_m),
        speed(data.avg_speed_mps),
        about + climb(data.max_climb_mps!),
        about + climb(data.min_climb_mps!),
      ];
      const before = await flightOf(gaggle);
      const first = values();
      const firstWanted = textsOf(before.data!, "ungefähr ");
      const firstChart = text("flight-chart");
      await click(radio(1));
      await until("second chosen", () => radio(1).checked && !radio(1).disabled);
      const second = values();
      const after = await flightOf(gaggle);
      const secondWanted = textsOf(after.data!, "");
      const changed = !el("flight-pane").textContent!.includes("ungefähr") && first.join() !== second.join();
      await click(radio(0));
      await until("first chosen", () => radio(0).checked && !radio(0).disabled);
      const right =
        labels ===
          "Flugzeit|Start / Landung|Höhe Start / Landung|Höchster Punkt|Höhenunterschied|Geflogene Strecke|" +
            "Start bis Landung (Luftlinie)|Ø Geschwindigkeit|Max. Steigen|Max. Sinken" &&
        first.length === 10 &&
        first.join("|") === firstWanted.join("|") &&
        !firstChart.includes("ungefähr") &&
        second.join("|") === secondWanted.join("|") &&
        values().join() === first.join() &&
        before.recordings[0]!.active &&
        after.recordings[1]!.active;
      return (right && changed) || { labels, first, firstWanted, firstChart, second, secondWanted, changed };
    });

    await check("no_climb", async () => {
      await open(await flightAt(14, 15));
      const [climbs, sinks] = values().slice(8);
      return (climbs === "kein Steigen" && sinks === "−1,0 m/s") || { climbs, sinks };
    });

    await check("pane_edges", async () => {
      await open(await flightAt(14, 15));
      const found: Record<string, unknown> = {};
      const expect = (name: string, ok: boolean, what: unknown) => {
        if (!ok) found[name] = what;
      };
      const odd = () => /NaN|Infinity|undefined|null|[-−]0(?![\d,])/.exec(el("flight-pane").innerHTML)?.[0] ?? null;
      const about = () => values().map((one) => (one.includes("ungefähr") ? "x" : "-")).join("");
      await reloadWith(({ data, profile }) => {
        Object.assign(data!, { altitude_source: "pressure", climb_source: "pressure", start_altitude_m: -30, end_altitude_m: 20 });
        profile[0]!.ele = -30;
      });
      expect("pressure", about() === "--xxx-----" && values()[2] === "ungefähr −30 m / 20 m" && values()[4] === "ungefähr −50 m", values());
      const range = text("flight-chart");
      pointAt(0);
      const hover = text("flight-chart");
      expect("pressure_profile", range.startsWith("ungefähr −30 m – ") && hover.startsWith("ungefähr −30 m · "), { range, hover });
      await reloadWith(({ data, profile }) => {
        Object.assign(data!, { altitude_source: "gps", start_altitude_m: -0.3, end_altitude_m: 0, max_altitude_m: -0.3 });
        for (const point of profile) point.ele = -0.3;
      });
      const zeros = values().slice(2, 5).join("|");
      const zeroRange = text("flight-chart");
      pointAt(0.5);
      const zeroHover = text("flight-chart");
      expect(
        "zero",
        zeros === "0 m / 0 m|0 m|0 m" && zeroRange.startsWith("0 m – 0 m") && zeroHover.startsWith("0 m · ") && odd() === null,
        { zeros, zeroRange, zeroHover, odd: odd() },
      );
      await reloadWith(({ data }) => Object.assign(data!, { climb_source: "gps", max_climb_mps: 0, min_climb_mps: 0 }));
      expect("level", values().slice(8).join() === "kein Steigen,kein Sinken", values());
      await reloadWith(({ data, profile }) => {
        const unknown = ["duration_s", "distance_m", "straight_distance_m", "avg_speed_mps", "altitude_source", "climb_source"];
        const heights = ["start_altitude_m", "end_altitude_m", "max_altitude_m", "max_climb_mps", "min_climb_mps"];
        for (const key of [...unknown, ...heights]) Object.assign(data!, { [key]: null });
        Object.assign(data!, { start_ms: 1e18, end_ms: 1e18, avg_speed_mps: Infinity });
        for (const point of profile) point.ele = null;
      });
      expect("missing", values().join("|") === "–|– / –|– / –|–|–|–|–|–|–|–" && odd() === null, [values(), odd()]);
      expect("no_altitude", text("flight-chart") === "Keine Höhe aufgezeichnet", text("flight-chart"));
      const some = (change: (points: FlightProfilePoint[]) => void, count: number) =>
        reloadWith((flight) => {
          flight.profile.length = count;
          change(flight.profile);
        });
      await some(() => undefined, 2);
      pointAt(0.99);
      expect("two_points", cursor() !== null && odd() === null, odd());
      await some((points) => points.forEach((point) => (point.ele = 0)), 50);
      pointAt(0.5);
      expect("level_profile", cursor() !== null && odd() === null, odd());
      await some((points) => points.forEach((point) => (point.time_ms = points[0]!.time_ms)), 50);
      expect("same_time", visible("flight-pane") && cursor() === null && odd() === null, odd());
      await some((points) => [0, 1, 10, 20, 49].forEach((i) => (points[i]!.ele = null)), 50);
      pointAt(0.2);
      expect("gaps", cursor() !== null && odd() === null, odd());
      // A whole day with a point each second and more.
      await reloadWith(({ profile }) => {
        const [first] = profile;
        profile.length = 0;
        for (let i = 0; i < 130_000; i++) profile.push({ ...first!, time_ms: first!.time_ms + i * 1000, ele: i % 1000 });
      });
      expect("long", text("flight-chart").startsWith("0 m – 999 m"), text("flight-chart").slice(0, 60));
      await reloadWith((flight) => (flight.data = null));
      expect("no_data", !visible("flight-pane"), "shown");
      await reloadWith((flight) => (flight.profile = []));
      expect("no_points", !visible("flight-pane"), "shown");
      const { id } = tours.selected()!.record;
      api.trackDetail = async (one) => ({ ...(await real.trackDetail(one)), flight: null });
      await tours.received(id);
      expect("no_flight", !visible("flight-pane"), "shown");
      api.trackDetail = real.trackDetail;
      await tours.received(id);
      expect("back", visible("flight-pane") && values().length === 10, values());
      // An unconfirmed one with a track has it as well.
      await open(await flightAt(14, 17));
      expect("unconfirmed", visible("flight-pane") && visible("flight-values"), "hidden");
      return Object.keys(found).length === 0 || found;
    });

    await check("profile_hover", async () => {
      const [gaggle, sky] = [await flightAt(14, 13), await flightAt(14, 15)];
      await open(gaggle);
      await sleep(700); // The map glides to the flight.
      const { profile } = await flightOf(gaggle);
      const scale = text("flight-chart");
      pointAt(0.5);
      const half = (profile[0]!.time_ms + profile[profile.length - 1]!.time_ms) / 2;
      const wanted = profile.reduce((a, b) => (Math.abs(b.time_ms - half) < Math.abs(a.time_ms - half) ? b : a));
      await sleep(50);
      const map = view.map.getCanvas().getBoundingClientRect();
      const at = cursor()?.getBoundingClientRect();
      const shown = at && view.map.unproject([at.left + at.width / 2 - map.left, at.top + at.height / 2 - map.top]);
      const off = shown ? Math.round(shown.distanceTo(new LngLat(wanted.lon, wanted.lat))) : null;
      const hover = text("flight-chart");
      pointAt(null);
      const gone: unknown[] = [cursor() === null && text("flight-chart") === scale];
      const leaveBy = async (leave: () => unknown) => {
        pointAt(0.5);
        const there = cursor() !== null;
        await leave();
        gone.push(there && cursor() === null);
      };
      await leaveBy(() => clickElement(el("flight-pane-toggle")));
      clickElement(el("flight-pane-toggle"));
      await leaveBy(() => openView("plan"));
      // Not the point of the route planner.
      view.showProfileCursor(wanted);
      await tours.received(gaggle);
      const routes = cursor() !== null;
      view.showProfileCursor(null);
      await openView("tours");
      await leaveBy(() => tours.received(gaggle));
      await leaveBy(() => openTour(sky));
      await until("other flight", () => tours.selected()?.record.id === sky);
      const right =
        off !== null &&
        off <= 100 &&
        hover.startsWith(`${elevation(wanted.ele)} · ${clock(wanted.time_ms)}`) &&
        scale.endsWith(hours((profile[profile.length - 1]!.time_ms - profile[0]!.time_ms) / 1000));
      return (right && routes && gone.every((one) => one === true)) || { off, hover, scale, gone, routes };
    });

    await check("pane_visibility", async () => {
      const gaggle = await flightAt(14, 13);
      const before = new Set(rowIds());
      await tours.importPaths([file("../gpx/synthetic_two_segments.gpx")]);
      const tour = rowIds().find((id) => !before.has(id))!;
      const found: unknown[] = [];
      /** The map fills what the pane leaves, and has taken over its size at once. */
      const look = (pane: boolean) => {
        const free = window.innerHeight - (pane ? box("flight-pane").height : 0);
        const heights = [box("map").height, view.map.getCanvas().clientHeight];
        const right = visible("flight-pane") === pane && heights.every((height) => Math.abs(height - free) < 2);
        found.push(right || { pane, free, heights });
      };
      look(false);
      await open(gaggle);
      look(true);
      // The flight was brought into the part of the map that is left.
      await sleep(800);
      const points = tours.selected()!.line.flat();
      const bounds = points.reduce((b, p) => b.extend(p), new LngLatBounds(points[0]!, points[0]!));
      const wanted = view.map.cameraForBounds(bounds, { padding: 60, maxZoom: 16 })!;
      const middle = view.map.project(bounds.getCenter());
      const fitted =
        Math.abs(view.map.getZoom() - wanted.zoom!) < 0.01 && Math.abs(middle.y - box("map").height / 2) < 2;
      let moves = 0;
      view.onOtherMove(() => moves++);
      const camera = JSON.stringify(view.camera());
      await openView("plan");
      look(false);
      await sleep(200);
      await openView("tours");
      look(true);
      await sleep(200);
      // Neither the place nor what the search knows of the map changes.
      const still = JSON.stringify(view.camera()) === camera && moves === 0;
      await open(handId);
      look(false);
      await open(tour);
      look(false);
      await open(gaggle);
      look(true);
      // From one flight to the next one the map keeps its size.
      const sizes: number[] = [];
      const observer = new ResizeObserver(() => sizes.push(box("map").height));
      observer.observe(el("map"));
      await sleep(100);
      const begin = sizes.length;
      await open(await flightAt(14, 15));
      await sleep(700);
      const jumps = sizes.length - begin;
      observer.disconnect();
      look(true);
      // Nothing of a flight stays while another one is loaded, or cannot be.
      const held = gate();
      api.trackDetail = async (id) => {
        await held.opened;
        return real.trackDetail(id);
      };
      await backToList();
      clickElement(row(gaggle).querySelector<HTMLElement>(".zg-list-title")!);
      const empty = getComputedStyle(el("flight-values")).visibility === "hidden" && cursor() === null;
      await sleep(600);
      look(false);
      held.open();
      await until("flight shown", () => tours.selected()?.record.id === gaggle);
      look(true);
      api.trackDetail = real.trackDetail;
      await open(tour);
      await remove(tour);
      await until("tour gone", () => tours.selected() === null);
      look(false);
      const all = found.every((one) => one === true);
      return (all && fitted && still && jumps === 0 && empty) || { found, fitted, still, moves, jumps, empty };
    });

    await check("photos_tab", async () => {
      const [gaggle, sky] = [await flightAt(14, 13), await flightAt(14, 15)];
      const strip = el("filmstrip");
      const photos = () => [...strip.querySelectorAll<HTMLElement>("button[data-id]")];
      const state = () =>
        [
          visible("flight-tabs") ? "tabs" : "none",
          visible("flight-photos-add") ? "add" : "",
          el("flight-tab-data").ariaSelected === "true" ? "data" : "photos",
          visible("flight-data") ? "data" : "",
          visible("filmstrip") ? strip.parentElement!.id : "",
        ].join();
      const before = new Set(rowIds());
      await tours.importPaths([file("../gpx/synthetic_two_segments.gpx")]);
      const tour = rowIds().find((id) => !before.has(id))!;
      const found = [state()];
      await open(sky);
      found.push(state());
      await tours.importPaths([photo]);
      await until("photo there", () => photos().length === 1);
      found.push(state());
      clickElement(el("flight-tab-photos"));
      found.push(state());
      // The same flight again and another section change nothing.
      await tours.received(sky);
      found.push(state());
      await openView("plan");
      const elsewhere = visible("filmstrip") || visible("flight-pane");
      await openView("tours");
      found.push(state());
      clickElement(photos()[0]!);
      await tours.received(sky);
      const viewer = !el("photo-viewer").hidden && el("map-wrap").contains(el("photo-viewer"));
      const marked = photos()[0]!.classList.contains("selected");
      // The tab has no say in the view.
      clickElement(el("flight-tab-data"));
      const stays = !el("photo-viewer").hidden;
      clickElement(el("flight-tab-photos"));
      clickElement(el("photo-close"));
      await open(tour);
      found.push(state());
      await open(sky);
      found.push(state());
      await open(gaggle);
      found.push(state());
      await open(sky);
      clickElement(el("flight-tab-photos"));
      clickElement(photos()[0]!);
      clickElement(el("photo-delete"));
      await until("photo deleted", () => photos().length === 0);
      found.push(state());
      await remove(tour);
      const wanted = [
        "none,,data,,map-wrap",
        "none,add,data,data,",
        "tabs,,data,data,",
        "tabs,,photos,,flight-photos",
        "tabs,,photos,,flight-photos",
        "tabs,,photos,,flight-photos",
        "none,,data,,map-wrap",
        "tabs,,data,data,",
        "none,add,data,data,",
        "none,add,data,data,",
      ];
      const right = found.join("|") === wanted.join("|") && !elsewhere && viewer && marked && stays;
      return right || { found, wanted, elsewhere, viewer, marked, stays };
    });

    await check("small_window", async () => {
      const sky = await flightAt(14, 15);
      await open(sky);
      // The tours before had another tab.
      clickElement(el("tab-button-logbook"));
      await tours.importPaths([photo]);
      await until("tabs there", () => visible("flight-tabs"));
      const page = document.body.style;
      const found: Record<string, unknown> = {};
      try {
        // As large as the page would be in such a window; from here the window itself cannot be resized.
        [page.width, page.height] = ["1000px", "600px"];
        await sleep(200);
        const heights = [box("map").height, box("flight-pane").height];
        if (heights[0]! < 300 || Math.abs(heights[1]! - 226) > 1) found.heights = heights;
        const body = el("flight-pane-body");
        for (const one of el("flight-values").children) {
          one.scrollIntoView({ block: "nearest" });
          const [inner, outer] = [one.getBoundingClientRect(), body.getBoundingClientRect()];
          const inside = inner.top >= outer.top - 1 && inner.bottom <= outer.bottom + 1 && inner.right <= outer.right + 1;
          if (!inside || one.scrollWidth > one.clientWidth + 1) found[one.textContent!] = [inner, outer];
        }
        if (body.scrollWidth > body.clientWidth) found.wide = body.scrollWidth;
        clickElement(el("flight-tab-photos"));
        clickElement(el("filmstrip").querySelector<HTMLElement>("button[data-id]")!);
        await until("photo open", () => !el("photo-viewer").hidden);
        await sleep(600);
        const [inner, outer] = [box("photo-viewer"), box("map-wrap")];
        const inside =
          inner.left >= outer.left && inner.top >= outer.top && inner.right <= outer.right && inner.bottom <= outer.bottom;
        if (!inside || inner.height < 100) found.viewer = [inner, outer];
        // Never more than 40 %.
        page.height = "500px";
        await sleep(200);
        if (Math.abs(box("flight-pane").height - 200) > 1) found.limit = box("flight-pane").height;
      } finally {
        [page.width, page.height] = ["", ""];
      }
      clickElement(el("photo-delete"));
      await until("photo deleted", () => !visible("flight-tabs"));
      return Object.keys(found).length === 0 || found;
    });

    await check("choose_correct_detach", async () => {
      const gaggle = await flightAt(14, 13);
      await open(gaggle);
      fill("flight-landing-site", "Talwiese");
      await untilCore("site stored", async () => (await flightOf(gaggle)).fields.landing_site === "Talwiese");
      const active = async () => (await flightOf(gaggle)).recordings.findIndex((one) => one.active);
      const duration = () => tours.item(gaggle)!.flight!.duration_s!;
      const first = duration();
      const labels = recordings().map((one) => one.querySelector(".name")!.textContent).join("|");
      const calls: string[] = [];
      const held = gate();
      api.flightChoose = async (flight, recording) => {
        calls.push("choose");
        await held.opened;
        return real.flightChoose(flight, recording);
      };
      api.flightDetach = async (flight, recording) => {
        calls.push("detach");
        return real.flightDetach(flight, recording);
      };
      api.flightSetTimes = async (flight, recording, times) => {
        calls.push(times === null ? "detected" : "times");
        return real.flightSetTimes(flight, recording, times);
      };
      await click(radio(1));
      // Nothing else on this flight meanwhile.
      const locked = [radio(0), radio(1), detach(0), el("recording-save"), ...TIMES.map(input)].every(
        (one) => (one as HTMLInputElement).disabled,
      );
      clickElement(radio(0));
      clickElement(detach(0));
      clickElement(el("recording-save"));
      await tours.received(gaggle);
      held.open();
      await until("second chosen", () => radio(1).checked && !radio(1).disabled && duration() !== first);
      const chosen = await active();
      const second = duration();
      const recording = (await flightOf(gaggle)).recordings[1]!;
      const shown = TIMES.map((id) => input(id).value).join();
      const wanted = [recording.start_ms, recording.end_ms].map((ms) => localTime(ms, true)).join();
      const detectedHidden = el("recording-detected").hidden;
      // 30 s later, in the field only until the button is pressed, even if the flight is loaded again.
      const later = localTime(recording.start_ms + 30_000, true);
      type("recording-start", later);
      await tours.received(gaggle);
      const typed = input("recording-start").value;
      const save = el("recording-save");
      await sleep(800);
      const point = middle(save);
      clickPoint(...point, 1);
      await until("corrected", () => duration() !== second && !el("recording-detected").hidden);
      await settled();
      clickPoint(...point, 2);
      await sleep(100);
      const corrected = (await flightOf(gaggle)).recordings[1]!;
      const shorter = duration();
      const exact =
        Math.floor(corrected.start_ms / 1000) === Math.floor(recording.start_ms / 1000) + 30 &&
        corrected.end_ms === recording.end_ms;
      // Refused by the core: it stays in the field, with the error.
      fill("recording-end", localTime(corrected.start_ms, true));
      await click(save);
      await until("refused", () => text("message").startsWith(t("error.flight_invalid")));
      await settled();
      await tours.received(gaggle);
      const refused = input("recording-end").value === localTime(corrected.start_ms, true);
      await click(el("recording-detected"));
      await until("detected again", () => duration() === second && el("recording-detected").hidden === true);
      await settled();
      const keeps = input("recording-end").value === localTime(corrected.start_ms, true);
      await click(el("recording-discard"));
      const reset = keeps && TIMES.map((id) => input(id).value).join() === wanted;
      type("recording-start", later);
      const pendingTimes = (await flightLog.unappliedTimes(1000)).length;
      const count = rows().length;
      // "Nein" first.
      answer(false);
      await click(detach(1));
      await until("asked", () => asked.length === 1);
      await settled();
      const declined = rows().length === count && asked[0]!.includes("Flymaster,Test");
      answer(true);
      await click(detach(1));
      await until("detached", () => recordings().length === 1 && rows().length === count + 1);
      await settled();
      const gone = [pendingTimes, (await flightLog.unappliedTimes(1000)).length].join();
      const left = await flightOf(gaggle);
      const single = document.querySelectorAll("#recording-list button:not([hidden])").length;
      const after = [questions().length, left.fields.landing_site, left.recordings.length, duration() === first].join();
      const own = rowIds().find((id) => tours.item(id)!.flight?.start_ms === recording.start_ms)!;
      const prefilled = (await flightOf(own)).fields.landing_site;
      const open2 = tours.selected()?.record.id === gaggle;
      await remove(own);
      const right =
        labels.split("|").length === 2 &&
        locked &&
        chosen === 1 &&
        shown === wanted &&
        detectedHidden &&
        typed === later &&
        shorter === second - 30 &&
        exact &&
        refused &&
        reset &&
        gone === "1,0" &&
        declined &&
        single === 0 &&
        after === "0,Talwiese,1,true" &&
        prefilled === null &&
        open2 &&
        calls.join() === "choose,times,times,detected,detach";
      return (
        right ||
        { labels, locked, chosen, shown, wanted, detectedHidden, typed, second, shorter, exact, refused, reset, gone, declined, single, after, prefilled, open2, calls }
      );
    });

    await check("actions_wait_for_saves", async () => {
      const gaggle = await flightAt(14, 13);
      await open(gaggle);
      const held = gate();
      const order: string[] = [];
      api.flightChange = async () => {
        order.push("save");
        await held.opened;
        throw failure;
      };
      api.flightSetTimes = async (flight, recording, times) => {
        order.push("times");
        return real.flightSetTimes(flight, recording, times);
      };
      await sleep(800);
      // Not left: the action itself saves it.
      type("flight-glider", "Anderer Schirm");
      clickElement(el("recording-save"));
      await sleep(200);
      const waits = order.join();
      held.open();
      await until("corrected", () => !el("recording-detected").hidden);
      await settled();
      const reported = text("message").includes("self-test") && input("flight-glider").value === "Anderer Schirm";
      Object.assign(api, real);
      const flushed = await flightLog.flush(1000);
      const glider = (await flightOf(gaggle)).fields.glider;
      await click(el("recording-detected"));
      await until("detected again", () => el("recording-detected").hidden === true);
      await settled();
      const right = waits === "save" && order.join() === "save,times" && reported;
      return (right && flushed === "saved" && glider === "Anderer Schirm") || { waits, order, reported, flushed, glider };
    });

    await check("failed_actions_show_what_is_stored", async () => {
      const sky = await flightAt(14, 15);
      await open(sky);
      const was = [radio(0).checked, radio(1).checked].join();
      const other = radio(0).checked ? 1 : 0;
      api.flightChoose = () => Promise.reject(failure);
      await click(radio(other));
      await until("failure shown", () => text("message").includes("self-test"));
      await settled();
      const back = [radio(0).checked, radio(1).checked].join();
      // A late answer for a flight that is not open any more changes nothing there.
      const held = gate();
      api.flightChoose = async () => {
        await held.opened;
        throw { code: "flight_file", message: "late" };
      };
      await click(radio(other));
      await open(handId);
      type("flight-landing-site", "Beim Warten");
      held.open();
      await until("late failure shown", () => text("message").includes("late"));
      await sleep(200);
      const stays = tours.selected()?.record.id === handId && input("flight-landing-site").value === "Beim Warten";
      const free = !input("flight-landing-site").disabled;
      return (was === back && stays && free) || { was, back, stays, free };
    });

    await check("hints_of_the_chosen_recording", async () => {
      const id = await flightAt(14, 13);
      const found: string[] = [];
      let change: Partial<RecordingInfo> = {};
      api.trackDetail = async (one) => {
        const detail = await real.trackDetail(one);
        for (const recording of detail.flight?.recordings ?? []) if (recording.active) Object.assign(recording, change);
        return detail;
      };
      for (change of [
        { note: "no_takeoff" },
        { note: "no_takeoff", corrected: true },
        { note: "several_takeoffs", damaged: 1 },
        { note: "detected", damaged: 3 },
        {},
      ] as Partial<RecordingInfo>[]) {
        await open(id);
        await tours.received(id);
        found.push(text("recording-hint"));
      }
      const right = [
        "Start und Landung bitte prüfen",
        "",
        "Mehrere Starts erkannt. Der Flug geht vom ersten Start bis zur letzten Landung. 1 beschädigte Zeile übersprungen",
        "3 beschädigte Zeilen übersprungen",
        "",
      ];
      return found.join("|") === right.join("|") || found;
    });

    await check("without_data_everything_is_locked", async () => {
      const id = await flightAt(14, 13);
      const names = [...FIELDS];
      const state = () =>
        [names.every((one) => input(one).disabled), input("track-name").disabled, el("track-export").hidden, el("tab-logbook").hidden].join();
      api.trackDetail = async (one) => ({ ...(await real.trackDetail(one)), flight: null });
      await open(await flightAt(14, 15));
      await open(id);
      clickElement(el("tab-button-logbook"));
      const damaged = state();
      const noRecordings = el("flight-recordings").hidden;
      api.trackDetail = real.trackDetail;
      await tours.received(id);
      const free = state();
      changeOverview((overview) => {
        overview.flights = overview.flights.filter((one) => one.id !== id);
      });
      await tours.refresh();
      const unlisted = state();
      const noTimes = TIMES.every((one) => input(one).disabled);
      const right =
        damaged === "true,false,true,false" && free === "false,false,false,false" && unlisted === "true,false,true,false";
      return (right && noRecordings && noTimes) || { damaged, free, unlisted, noRecordings, noTimes };
    });

    await check("question_instead_of_confirming", async () => {
      const before = new Set(rowIds());
      await tours.importPaths([await write("ask.igc", markedWithoutTakeoff(15, 8))]);
      const shell = rowIds().find((id) => !before.has(id))!;
      clickElement(el("tab-button-logbook"));
      await sleep(800);
      const button = el("flight-confirm");
      const offered = !button.hidden && el("flight-confirm-question").hidden;
      let calls = 0;
      api.flightConfirm = (id) => {
        calls++;
        return real.flightConfirm(id);
      };
      const point = middle(button);
      clickPoint(...point, 1);
      clickPoint(...point, 2);
      await until("question shown", () => questions().length === 1);
      // The second click of a double click never answers.
      const answered: boolean[] = [];
      api.flightAnswer = async (recording, flight, same) => {
        answered.push(same);
        return real.flightAnswer(recording, flight, same);
      };
      clickPoint(...middle(buttons(questions()[0]!)[0]!), 2);
      await until("text instead of the button", () => button.hidden && !el("flight-confirm-question").hidden);
      const wanted = text("flight-confirm-question") === "Bitte die Frage oben beantworten";
      // The question the hint points to is in sight above the open flight.
      const asked = questions()[0]!;
      report.question_visible_with_open_flight =
        (asked.getClientRects().length > 0 &&
          !el("track-detail").hidden &&
          tours.selected()?.record.id === shell &&
          (asked.compareDocumentPosition(el("track-detail")) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0) ||
        "question not in sight";
      const none = answered.length;
      await ready();
      clickElement(buttons(questions()[0]!)[1]!);
      await until("confirmed", () => tours.item(shell)?.flight?.confirmed === true && !input("flight-pilot").disabled);
      const done = el("flight-unconfirmed").hidden && tours.selected()?.record.id === shell;
      await remove(shell);
      return (offered && calls === 1 && none === 0 && wanted && done) || { offered, calls, none, wanted, done };
    });

    await check("answer_renews_the_open_flight", async () => {
      // An answer about one flight, while another one that it changed is open.
      const [gaggle, sky] = [await flightAt(14, 13), await flightAt(14, 15)];
      await open(sky);
      const state = await ask(["a"], async () => {
        state.recordings = [];
        api.trackDetail = async (id) => {
          const detail = await real.trackDetail(id);
          if (id === sky) detail.flight!.recordings[0]!.label = "Neu geladen";
          return detail;
        };
      });
      clickPoint(...middle(yes()), 1);
      await until("loaded again", () => text("recording-list").includes("Neu geladen"));
      return gaggle === gaggleId && state.calls.join() === "a:true";
    });

    await check("confirm", async () => {
      const id = await flightAt(14, 17);
      await open(handId);
      choose("tour-kind", "flight");
      const count = () => Number(text("flight-total-text").split(" ")[0]);
      const before = count();
      await open(id);
      clickElement(el("tab-button-logbook"));
      const locked = () =>
        ["track-name", ...FIELDS, ...TIMES, "recording-save"].map((one) => input(one).disabled).join();
      const first = [locked(), document.querySelectorAll("#recording-list button:not([hidden])").length].join();
      const note = el("flight-unconfirmed").textContent!.includes("Kein Start erkannt");
      let calls = 0;
      const held = gate();
      api.flightConfirm = async (flight) => {
        calls++;
        await held.opened;
        return real.flightConfirm(flight);
      };
      const button = el<HTMLButtonElement>("flight-confirm");
      // Just appeared: a click that began before does not count.
      clickElement(button);
      const early = calls;
      await click(button);
      const busy = button.disabled;
      clickElement(button);
      held.open();
      await until("confirmed", () => el("flight-unconfirmed").hidden === true);
      await until("released", () => !input("recording-start").disabled);
      const free = locked();
      const after = count();
      const all = (value: boolean) => Array.from({ length: 9 }, () => value).join();
      const right =
        first === `${all(true)},0` && note && early === 0 && busy && calls === 1 && free === all(false) && after === before + 1;
      return right || { first, note, early, busy, calls, free, before, after };
    });

    await check("export_igc", async () => {
      const id = await flightAt(14, 13);
      await open(id);
      const names: string[] = [];
      let target: string | null = null;
      tours.autoSave = (name) => {
        names.push(name);
        return target;
      };
      const calls: string[] = [];
      api.flightExportIgc = async (flight, path) => {
        calls.push(`${flight === id},${path}`);
        return real.flightExportIgc(flight, path);
      };
      clickElement(el("track-export"));
      await until("asked for a name", () => names.length === 1);
      await sleep(50);
      const none = calls.length;
      const written = await write("export.igc", "");
      target = written;
      clickElement(el("track-export"));
      await until("exported", () => text("message") === t("tracks.exported", { path: written }));
      const recording = (await flightOf(id)).recordings[0]!;
      // The same file again is known, so it was written as it is.
      const known = await real.flightImport(written, "default");
      // Never into the folder of the originals.
      target = written.replace("export.igc", `flights/${recording.id}.igc`);
      clickElement(el("track-export"));
      await until("refused", () => text("message").startsWith(t("error.flight_export_folder")));
      const still = (await real.flightImport(written, "default")).kind;
      tours.autoSave = null;
      const right = names[0] === igcName(recording.label, "") && none === 0 && known.kind === "known" && still === "known";
      return (right && calls.length === 2) || { names, calls, none, known, still };
    });

    await check("notes_and_photos", async () => {
      await open(handId);
      clickElement(el("tab-button-notes"));
      clickElement(el("note-new"));
      await until("note open", () => !el("note-editor").hidden);
      await tours.importPaths([photo]);
      await until("photo there", () => tours.selected()?.media.length === 2);
      const { media } = await real.trackDetail(handId);
      return (tours.selected()?.record.id === handId && media.map((one) => one.record.kind).sort().join() === "photo,text") || media;
    });

    await check("tabs_fit", async () => {
      const before = new Set(rowIds());
      await tours.importPaths([file("../gpx/synthetic_two_segments.gpx")]);
      const tour = rowIds().find((id) => !before.has(id))!;
      const found: string[] = [];
      const state = () => {
        const tabs = ["logbook", "photos", "notes", "sections"];
        const offered = tabs.filter((tab) => !el(`tab-button-${tab}`).hidden).join("+");
        const shown = tabs.filter((tab) => !el(`tab-${tab}`).hidden).join("+");
        const chosen = tabs.filter((tab) => el(`tab-button-${tab}`).ariaSelected === "true").join("+");
        found.push(`${offered} ${shown}${chosen === shown ? "" : " but " + chosen}`);
      };
      const visit = async (id: string, tab?: string) => {
        await open(id);
        if (tab) clickElement(el(`tab-button-${tab}`));
        state();
      };
      await visit(handId, "logbook");
      await visit(tour);
      await visit(handId);
      await visit(tour, "sections");
      await visit(handId);
      // Nor on request.
      tours.showTab("sections");
      state();
      await visit(tour, "notes");
      const tourControls = [el("track-stats").hidden, el("track-export").hidden, text("track-export")].join();
      tours.showTab("logbook");
      state();
      await remove(tour);
      // Each opened flight or tour begins with its first tab: the logbook, or the photos.
      const [flight, hike] = ["logbook+photos+notes", "photos+notes+sections"];
      const right = [
        `${flight} logbook`, `${hike} photos`, `${flight} logbook`, `${hike} sections`,
        `${flight} logbook`, `${flight} logbook`, `${hike} notes`, `${hike} photos`,
      ];
      const controls = tourControls === `false,false,${t("tracks.export")}`;
      return (found.join() === right.join() && controls) || { found, tourControls };
    });

    await check("names_count_for_closing", async () => {
      const other = await flightAt(14, 15);
      await open(handId);
      const before = tours.newEdits();
      api.trackRename = () => Promise.reject(failure);
      type("track-name", "Neuer Name");
      const found = [await tours.saveNames(), tours.newEdits() - before];
      found.push(await tours.saveNames(), tours.newEdits() - before);
      type("track-name", "Anderer Name");
      found.push(await tours.saveNames(), tours.newEdits() - before);
      api.trackRename = real.trackRename;
      // Typed and not left, then another flight is opened.
      type("track-name", "Beim Wechsel");
      await openTour(other);
      await untilCore("name stored", async () => (await real.trackDetail(handId)).record.name === "Beim Wechsel");
      const right = JSON.stringify(found) === JSON.stringify([false, 1, false, 1, false, 2]);
      await remove(handId);
      return right || found;
    });

    await check("layout", async () => {
      choose("tour-kind", "flight");
      choose("tour-period", "range");
      await backToList();
      clickElement(el("flight-start-edit"));
      clickElement(el("flight-add"));
      await open(await flightAt(14, 15));
      clickElement(el("tab-button-logbook"));
      changeOverview((overview) => {
        const long = "Sehr-langer-Name-ohne-Leerzeichen-".repeat(5);
        overview.flights[0]!.takeoff_site = long;
        overview.questions.push({ recording: "r", label: long, flight: overview.flights[0]!.id, start_ms: 0, end_ms: 1 });
      });
      await tours.refresh();
      const problems = layoutProblems();
      for (const [first, second] of [["flight-pilot", "flight-glider"], ["flight-takeoff-site", "flight-landing-site"], TIMES]) {
        const [a, b] = [el(first!).getBoundingClientRect(), el(second!).getBoundingClientRect()];
        if (a.width < 80 || a.right > b.left || Math.abs(a.top - b.top) > 2) problems.push(`${first} not beside ${second}`);
      }
      // The list with its forms and the long question, which an open flight covers.
      await backToList();
      problems.push(...layoutProblems());
      clickElement(el("flight-start-edit"));
      clickElement(el("flight-new-cancel"));
      const box = (one: Element) => one.getBoundingClientRect();
      const [add, importing] = [box(el("flight-add")), box(el("track-import"))];
      if (Math.abs(add.top - importing.top) > 2 || add.right > importing.left) problems.push("buttons not side by side");
      for (const text of document.querySelectorAll("#track-list .zg-list-text")) {
        const [name, meta] = [box(text.querySelector(".zg-list-title")!), box(text.querySelector(".zg-list-facts")!)];
        if (meta.height === 0 || meta.top < name.bottom - 1) problems.push("second line not below the first");
      }
      const period = el("tour-period");
      const style = getComputedStyle(period);
      const context = document.createElement("canvas").getContext("2d")!;
      context.font = style.font;
      const room = period.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
      if (context.measureText(t("tours.period.all")).width > room) problems.push("period cut off");
      return problems.length === 0 || problems;
    });

    // Nothing that was replaced is left behind in the core.
    await untilCore("four flights", async () => (await real.toursOverview()).flights.length === 4);
    report.ok = Object.values(report).every((value) => value === true);
  } catch (e) {
    report.ok = false;
    report.error = String(e);
    report.message = text("message");
  }
  view.setTours = realSetTours;
  await api.probeReport(report);
}
