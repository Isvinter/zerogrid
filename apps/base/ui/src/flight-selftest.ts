/**
 * OUTDOOR_SELFTEST_FLIGHTS=<folder>: the flights in the "Touren" section, see
 * `flightSelfTest`. The folder is `fixtures/flights` of the repository.
 */
import { invoke } from "@tauri-apps/api/core";
import { api, type Activity, type FlightEntry, type ToursOverview, type TrackRecord } from "./api";
import { checksInto, clickElement, gate, layoutProblems, openView, sleep, text, until, untilCore } from "./diagnostics";
import { t } from "./i18n";
import type { MapView } from "./map";
import { beginOf, dayOf, matches, totals, type KindFilter, type Period, type TourItem } from "./tour-filter";
import { clock, type ToursPanel } from "./tours";

/** Where the report is kept while the page is loaded again. */
const KEY = "zerogrid.selftest.flights";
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
export async function flightSelfTest(view: MapView, tours: ToursPanel, dir: string): Promise<void> {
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
    clickElement(row(id).querySelector<HTMLElement>(".name")!);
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

  try {
    await openView("tours");
    if (kept === null) {
      await run("filter_rules", async () => filterRules());
      await run("total_rules", async () => totalRules());

      await check("start_value_first", async () => {
        const before = [el("flight-total").hidden, text("track-list")].join();
        choose("tour-kind", "flight");
        const shown = [el("flight-total").hidden, text("flight-total-text"), text("track-list")].join();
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
          el<HTMLButtonElement>("flight-add").disabled &&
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
        clickElement(el("flight-start-edit"));
        const closed = el("flight-start").hidden && text("flight-total-text") === "10 Flüge · 2:30 h";
        const right = filled === "10,2:30" && refused.length === 9 && calls.join() === '{"flights":12,"minutes":null}';
        return (right && kept && large && closed) || { filled, refused, calls, kept, large, closed };
      });

      await check("start_value_without_minutes", async () => {
        choose("tour-kind", "flight");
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
        const meta = row(sky).querySelector(".meta")!.textContent;
        const unconfirmed = row(await flightAt(14, 17)).querySelector(".meta")!.textContent;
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
        const lines = ["hand", "timed", "tour"].map((id) => [...row(id).querySelectorAll(".name, .meta")].map((one) => one.textContent).join("|"));
        const boxes = ["hand", "timed", "later", "tour"].map((id) => tick(id) !== null);
        const order = rowIds().filter((id) => ["hand", "timed", "later", "tour"].includes(id));
        const right =
          meta === "14.11.2026 · 0:10 h" &&
          /^14\.11\.2026 · \d+:\d\d h · Kein Start erkannt$/.test(unconfirmed ?? "") &&
          row(sky).querySelector(".name")!.textContent === "Flug vom 14.11.2026" &&
          lines[0] === "Lindenberg|08.11.2026 · ohne Track" &&
          lines[1] === "Flug vom 08.11.2026|08.11.2026 · 0:09 h · ohne Track" &&
          lines[2]!.endsWith("|03.05.2026 · 1:05 h") &&
          boxes.join() === "false,false,true,true" &&
          // Without a time at the beginning of its day, so below the one with a time.
          order.join() === "later,hand,timed,tour";
        return right || { meta, unconfirmed, lines, boxes, order };
      });

      sessionStorage.setItem(KEY, JSON.stringify(report));
      location.reload();
      return;
    }
    sessionStorage.removeItem(KEY);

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
        const { start_ms, end_ms } = overview.questions[0]!;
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
      clickElement(el("track-delete"));
      await until("deleted", () => !rowIds().includes(shell));
      return (locked && confirmed && rows().length === 4 && tours.selected() === null) || { locked, confirmed };
    });

    await check("flights_have_no_tour_controls", async () => {
      const [sky, unconfirmed] = [await flightAt(14, 15), await flightAt(14, 17)];
      const state = () => [el<HTMLInputElement>("track-name").disabled, el("track-export").hidden].join();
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
        (first === "true,true" &&
          second === "false,true" &&
          relocked === "true,true" &&
          released === "false,true" &&
          third === "true,true" &&
          name === "Flug vom 14.11.2026") ||
        [first, second, relocked, released, third, name]
      );
    });

    await check("filters_keep_open_and_ticks", async () => {
      const [shown, other] = [await flightAt(14, 15), await flightAt(14, 13)];
      await open(shown);
      clickElement(tick(other)!);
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
      await open(shown);
      if (!tick(good)!.checked) clickElement(tick(good)!);
      // Nothing loaded before is used.
      await tours.received(bad);
      api.trackDetail = (id) => (id === bad ? Promise.reject(failure) : real.trackDetail(id));
      clickElement(tick(bad)!);
      await until("failure shown", () => text("message").includes("self-test"));
      await until("tick taken away", () => !tick(bad)!.checked);
      const both = drawnIds() === [shown, good].sort().join();
      await tours.refresh();
      clickElement(tick(good)!);
      await until("one left", () => drawnIds() === shown);
      return both || drawnIds();
    });

    await check("import_reveals", async () => {
      const old = await flightAt(15, 13);
      await open(old);
      clickElement(el("track-delete"));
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
        row(made).classList.contains("selected");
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
      clickElement(el("track-delete"));
      await until("deleted", () => !rowIds().includes(id));
      return (reset && others && kind === "flight" && trackless && title === "Flug vom 08.11.2026") || { reset, others, kind, title };
    });

    await check("known_files_renew_what_is_open", async () => {
      // Such a file may complete a flight, e.g. if its original was missing.
      const [shown, ticked] = [await flightAt(14, 15), await flightAt(15, 13)];
      await open(shown);
      if (!tick(ticked)!.checked) clickElement(tick(ticked)!);
      await sleep(200);
      const loaded: string[] = [];
      api.flightImport = async () => ({ kind: "known", flight: shown });
      api.trackDetail = (id) => {
        loaded.push(id);
        return real.trackDetail(id);
      };
      await tours.importPaths(["known.igc"]);
      const right = loaded.includes(shown) && loaded.includes(ticked) && tours.selected()?.record.id === shown;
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

    await check("layout", async () => {
      choose("tour-kind", "flight");
      choose("tour-period", "range");
      clickElement(el("flight-start-edit"));
      changeOverview((overview) => {
        const long = "Sehr-langer-Name-ohne-Leerzeichen-".repeat(5);
        overview.flights[0]!.takeoff_site = long;
        overview.questions.push({ recording: "r", label: long, flight: overview.flights[0]!.id, start_ms: 0, end_ms: 1 });
      });
      await tours.refresh();
      const problems = layoutProblems();
      clickElement(el("flight-start-edit"));
      const box = (one: Element) => one.getBoundingClientRect();
      const [add, importing] = [box(el("flight-add")), box(el("track-import"))];
      if (Math.abs(add.top - importing.top) > 2 || add.right > importing.left) problems.push("buttons not side by side");
      for (const text of document.querySelectorAll("#track-list .text")) {
        const [name, meta] = [box(text.querySelector(".name")!), box(text.querySelector(".meta")!)];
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
