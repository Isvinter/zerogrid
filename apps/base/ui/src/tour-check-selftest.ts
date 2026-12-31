/**
 * The self-test of "Touren prüfen" and "Sportart ändern …" (`OUTDOOR_SELFTEST_TOUR_CHECK=1`):
 * ten invented tours, made by `tour_check_selftest.rs` before the window opens, most of
 * them stored with a sport that does not fit their pace. Every click lands on whatever
 * lies on top at that place; what is seen is compared with the core.
 */
import { api, type Activity, type Hint } from "./api";
import { click, menuItem, seen } from "./books-selftest";
import { backToList, deleteInMenu, errorCode, layoutProblems, listItem, openView, pressKey, text, until, untilCore } from "./diagnostics";
import { totalKilometres } from "./format";
import { t } from "./i18n";
import { $, all } from "./messages-selftest-tools";
import { allTrue, same, type Run } from "./photo-selftest-tools";
import { queryFor } from "./stats-periods";
import { checkedLine } from "./tour-check-logic";
import type { ToursPanel } from "./tours";

/** As `TOURS` there, by what they look like, the newest first. */
const BOARDS_AS_WALKS = ["Hafenrunde", "Dammrunde", "Uferrunde"];
const BOARD_AS_RIDE = "Parkrunde";
const BIKES = ["Waldrunde", "Feldrunde"];
const [CAR, PARTLY_CAR] = ["Fernfahrt", "Heimweg"];
const WALKS = ["Quellweg", "Moosweg"];
const COUNT = 10;
/** Before all of them, and a day after the last one, for the statistics of the 28 days until then. */
const SINCE = "2026-06-01";
const AFTER = new Date(2026, 5, 20);

const LONG_MS = 30_000;
const TICKED = 'input[type="checkbox"]';

const group = (hint: Hint) => document.querySelector<HTMLElement>(`#tour-check .tour-check-group[data-hint="${hint}"]`)!;
const rowsOf = (hint: Hint) => [...group(hint).querySelectorAll<HTMLElement>(".zg-list-row")].filter((row) => row.getClientRects().length > 0);
const nameOf = (row: HTMLElement) => row.querySelector(".zg-list-title")!.textContent!;
const names = (hint: Hint) => rowsOf(hint).map(nameOf);
const box = (row: HTMLElement) => row.querySelector<HTMLInputElement>(TICKED)!;
const ticked = (hint: Hint) => rowsOf(hint).filter((row) => box(row).checked).map(nameOf);
const rowOf = (hint: Hint, name: string) => rowsOf(hint).find((row) => nameOf(row) === name)!;
const fineIn = (row: HTMLElement) => row.querySelector<HTMLButtonElement>("button")!;
const paceIn = (row: HTMLElement) => row.querySelector(".zg-list-progress span")!.textContent!;
const changeOf = (hint: "longboard" | "bike") => $<HTMLButtonElement>(`tour-check-change-${hint}`);
const since = () => $<HTMLInputElement>("tour-check-since");
/** The names in the list, the newest first. */
const listed = () => all("#track-list li[data-id]").map(nameOf);

/** Chooses in a select, whose list is no part of the page. */
function choose(id: string, value: string): void {
  const select = $<HTMLSelectElement>(id);
  select.focus();
  select.value = value;
  for (const type of ["input", "change"]) select.dispatchEvent(new Event(type, { bubbles: true }));
}

/** A script cannot type into the parts of a date: a key, then what the field reports, which is a change for each part. */
function typeDay(day: string): void {
  pressKey(day.slice(-1));
  since().value = day;
  for (const type of ["input", "change"]) since().dispatchEvent(new Event(type, { bubbles: true }));
}

/** Clicks whatever is at this point now, as click number `detail` in a row; returns it. */
function clickAt(x: number, y: number, detail: number): Element | null {
  const target = document.elementFromPoint(x, y);
  for (const type of ["mousedown", "mouseup", "click"]) {
    target?.dispatchEvent(new MouseEvent(type, { clientX: x, clientY: y, bubbles: true, cancelable: true, detail }));
  }
  return target;
}

/** "⋯" beside "Importieren …", with its entry `action`. */
async function inMenu(action: string): Promise<HTMLButtonElement> {
  click($("tour-list-more"));
  await until("the menu", () => menuItem(action) !== null);
  return menuItem(action) as HTMLButtonElement;
}

/** Waits until a check of so many tours is shown and none runs. */
const checked = (count: number) => until(`${count} tours checked`, () => seen("tour-check-checked") && text("tour-check-checked") === checkedLine(count));

async function openCheck(count: number): Promise<void> {
  click(await inMenu("check"));
  await checked(count);
}

/** The sports as the core has them, by the names of the tours. */
const sports = async () => Object.fromEntries((await api.tracksList()).map(({ name, activity }) => [name!, activity])) as Record<string, Activity>;
const have = (now: Record<string, Activity>, wanted: string[], sport: Activity) => wanted.every((name) => now[name] === sport);

/** The tours that have ascent in the statistics: their receiver says they are flat, so it is the terrain's, which only the background refresh brings. */
async function withTerrain(): Promise<number> {
  const { bars } = await api.tourStatistics(queryFor({ kind: "weeks" }, "ascent", AFTER, 2026));
  return bars.filter((bar) => bar.ascent_m > 0).length;
}

export async function tourCheckSelfTest(tours: ToursPanel): Promise<void> {
  const report: Record<string, unknown> = {};
  const layout = new Set<string>();
  let failed = false;
  const run: Run = async (name, check) => {
    // Each step begins where the one before ended.
    if (failed) {
      report[name] = "skipped";
      return;
    }
    try {
      report[name] = await check();
    } catch (e) {
      report[name] = e instanceof Error ? e.message : errorCode(e);
    }
    failed = report[name] !== true;
    layoutProblems().forEach((problem) => layout.add(`${name}: ${problem}`));
  };
  try {
    await untilCore("the terrain of the tours", async () => (await withTerrain()) === COUNT, LONG_MS);
    await openView("tours");
    await until("the tours", () => listed().length === COUNT);
    await steps(run, tours);
  } catch (e) {
    report.error = e instanceof Error ? e.message : errorCode(e);
  }
  report.layout = layout.size === 0 || [...layout];
  report.ok = Object.values(report).every((value) => value === true);
  await api.probeReport(report);
}

async function steps(run: Run, tours: ToursPanel): Promise<void> {
  const first = await sports();
  /** The days the page stores. */
  const days: (string | null)[] = [];
  const { toursLongboardSince } = api;
  api.toursLongboardSince = (day, account) => (days.push(day), toursLongboardSince(day, account));

  await run("no_longboard_without_a_date", async () => {
    // Nothing is ticked in the list yet.
    const locked = (await inMenu("sports")).disabled;
    click($("tour-list-more"));
    await openCheck(COUNT);
    // The boards stored as walks look like rides without it; the one stored as a ride does not stand out.
    const rides = [...BIKES, ...BOARDS_AS_WALKS];
    return allTrue(
      {
        locked,
        in_place_of_the_list: !seen("tours") && text("tour-check-title") === t("tours.check.title"),
        no_board: rowsOf("longboard").length === 0 && !seen("tour-check-change-longboard") && since().value === "",
        says_why: seen("tour-check-note") && text("tour-check-note") === t("tours.check.since.none"),
        rides: same(names("bike"), rides) && same(ticked("bike"), rides) && changeOf("bike").textContent === t("tours.check.change.bike.count", { count: 5 }),
        cars: same([names("car"), names("partly_car")], [[CAR], [PARTLY_CAR]]),
        car_says: paceIn(rowsOf("car")[0]!) === `${t("activity.bike")} · ${t("tours.check.fast", { part: 30, all: 30 })}`,
        car_has_no_tick: box(rowsOf("car")[0]!) === null,
      },
      { bike: names("bike"), car: rowsOf("car").map(paceIn), part: rowsOf("partly_car").map(paceIn) },
    );
  });

  await run("date_moves_them_to_longboard", async () => {
    // No ride: that says nothing of the group it goes to.
    click(box(rowOf("bike", BOARDS_AS_WALKS[0]!)));
    const untouched = changeOf("bike").textContent === t("tours.check.change.bike.count", { count: 4 });
    click(since());
    since().focus();
    // On the way to the year there are others.
    typeDay("2020-06-01");
    typeDay(SINCE);
    const waits = days.length === 0;
    pressKey("Enter");
    await until("the longboard tours", () => rowsOf("longboard").length === 4);
    await checked(COUNT);
    return allTrue(
      {
        untouched,
        waits,
        stored: same(days, [SINCE]) && (await api.toursCheck(null)).longboard_since === SINCE,
        boards: same(names("longboard"), [BOARD_AS_RIDE, ...BOARDS_AS_WALKS]),
        ticked: same(ticked("longboard"), BOARDS_AS_WALKS) && changeOf("longboard").textContent === t("tours.check.change.longboard.count", { count: 3 }),
        rides: same(names("bike"), BIKES),
        note_gone: !seen("tour-check-note"),
        nothing_changed: same(await sports(), first),
      },
      { days, longboard: names("longboard"), ticked: ticked("longboard"), bike: names("bike") },
    );
  });

  await run("row_opens_its_tour_and_back", async () => {
    // The last row, so that the view may have to scroll.
    const row = rowOf("partly_car", PARTLY_CAR);
    click(row.querySelector<HTMLElement>(".zg-list-title")!);
    const at = $("tour-check-body").scrollTop;
    await until("the tour", () => seen("track-detail") && $<HTMLInputElement>("track-name").value === PARTLY_CAR);
    const covered = !seen("tour-check") && !seen("tours");
    click($("track-back"));
    await until("the view again", () => seen("tour-check"));
    const place = $("tour-check-body").scrollTop;
    return allTrue(
      { covered, no_list: !seen("tours"), place: Math.abs(place - at) <= 1, focus: document.activeElement === rowOf("partly_car", PARTLY_CAR), rows: rowsOf("longboard").length === 4 },
      { at, place },
    );
  });

  await run("ticked_ones_become_longboard", async () => {
    // A tick taken away in the other group outlasts the check that follows.
    click(box(rowOf("bike", BIKES[1]!)));
    const one = same(ticked("bike"), [BIKES[0]]) && changeOf("bike").textContent === t("tours.check.change.bike.count", { count: 1 });
    click(changeOf("longboard"));
    // The second click of a double click counts for nothing, whatever it meets: here the last tick of the other group.
    box(rowOf("bike", BIKES[0]!)).dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, detail: 2 }));
    await until("the changed rows gone", () => same(names("longboard"), [BOARD_AS_RIDE]));
    await until("what became of them", () => text("message") === t("tours.sports.changed.many", { count: 3, activity: t("activity.longboard") }));
    await checked(COUNT);
    const now = await sports();
    const others = Object.keys(first).filter((name) => !BOARDS_AS_WALKS.includes(name));
    return allTrue(
      {
        one,
        changed: have(now, BOARDS_AS_WALKS, "longboard"),
        others_not: others.length === COUNT - 3 && others.every((name) => now[name] === first[name]),
        locked: changeOf("longboard").disabled,
        rows: same(names("longboard"), [BOARD_AS_RIDE]) && same(names("bike"), BIKES),
        tick_stays_away: same(ticked("bike"), [BIKES[0]]),
      },
      { now },
    );
  });

  await run("list_and_filter_show_them", async () => {
    click($("tour-check-back"));
    await until("the list", () => seen("tours") && !seen("tour-check"));
    const every = same([...listed()].sort(), Object.keys(first).sort());
    choose("tour-kind", "longboard");
    await until("the longboard tours in the list", () => same(listed(), BOARDS_AS_WALKS));
    click(all("#track-list .zg-list-title")[0]!);
    await until("the tour", () => seen("track-detail") && $<HTMLInputElement>("track-name").value === BOARDS_AS_WALKS[0]);
    const chosen = $<HTMLSelectElement>("track-activity").value === "longboard";
    await backToList();
    choose("tour-kind", "all");
    await until("all tours", () => listed().length === COUNT);
    return allTrue({ every, chosen });
  });

  await run("double_click_on_fine_takes_one", async () => {
    await openCheck(COUNT);
    const [row, next] = rowsOf("bike") as [HTMLElement, HTMLElement];
    const button = fineIn(row);
    // Room below, however low the window is: with a row less the view must not scroll back, or the next one is not where this one was.
    const room = document.createElement("div");
    room.style.height = `${$("tour-check-body").clientHeight}px`;
    $("tour-check-body").append(room);
    button.scrollIntoView({ block: "center" });
    const { left, top, width, height } = button.getBoundingClientRect();
    const [x, y] = [left + width / 2, top + height / 2];
    const hit = clickAt(x, y, 1) === button;
    // The next row has moved there: else the second click would prove nothing.
    const moved = clickAt(x, y, 2) === fineIn(next);
    room.remove();
    await untilCore("the first one stored", async () => !(await api.toursCheck(null)).suspects.some(({ id }) => id === row.dataset.id));
    await checked(COUNT);
    const left_over = (await api.toursCheck(null)).suspects.map(({ id }) => tours.item(id)!.record.name);
    return allTrue(
      { hit, moved, one: same(names("bike"), [BIKES[1]]), core: same(left_over.sort(), [BIKES[1], BOARD_AS_RIDE, CAR, PARTLY_CAR].sort()), no_tour: !seen("track-detail"), sport: have(await sports(), BIKES, "hike") },
      { bike: names("bike"), left_over },
    );
  });

  await run("fine_stays_fine", async () => {
    click($("tour-check-back"));
    await until("the list", () => seen("tours"));
    await openCheck(COUNT);
    return allTrue({ bikes: same(names("bike"), [BIKES[1]]), date: since().value === SINCE, boards: same(names("longboard"), [BOARD_AS_RIDE]) }, { bike: names("bike"), date: since().value });
  });

  await run("car_deleted_in_its_tour", async () => {
    const asked: string[] = [];
    tours.autoConfirm = (question) => (asked.push(question), true);
    click(rowOf("car", CAR).querySelector<HTMLElement>(".zg-list-title")!);
    await until("the tour", () => seen("track-detail") && $<HTMLInputElement>("track-name").value === CAR);
    deleteInMenu();
    await until("the view again", () => seen("tour-check") && !seen("track-detail"));
    await checked(COUNT - 1);
    tours.autoConfirm = null;
    return allTrue({ asked: asked.length === 1, gone: rowsOf("car").length === 0 && !(CAR in (await sports())), part: same(names("partly_car"), [PARTLY_CAR]) });
  });

  await run("ticked_in_the_list_get_a_sport", async () => {
    const before = await sports();
    click($("tour-check-back"));
    await until("the list", () => seen("tours"));
    const records = await api.tracksList();
    const tick = async (name: string, on: boolean) => {
      const its = () => listItem("track-list", records.find((track) => track.name === name)!.id)!.querySelector<HTMLInputElement>(TICKED)!;
      click(its());
      await until("the tick", () => its().checked === on);
    };
    for (const name of [...WALKS, BOARD_AS_RIDE]) await tick(name, true);
    const entry = await inMenu("sports");
    const label = !entry.disabled && entry.textContent === t("tours.sports.menu", { count: 3 });
    click(entry);
    await until("the form", () => seen("tour-sports"));
    const save = $<HTMLButtonElement>("tour-sports-save");
    const asks = text("tour-sports-title") === t("tours.sports.title.many", { count: 3 }) && save.disabled;
    choose("tour-sports-activity", "mtb");
    // The list stays usable below the form: what has no tick any more is not changed.
    await tick(BOARD_AS_RIDE, false);
    const follows = text("tour-sports-title") === t("tours.sports.title.many", { count: 2 }) && !save.disabled;
    click(save);
    await until("what became of them", () => text("message") === t("tours.sports.changed.many", { count: 2, activity: t("activity.mtb") }));
    await until("the form closed", () => !seen("tour-sports"));
    choose("tour-kind", "mtb");
    await until("them in the list", () => same(listed(), WALKS));
    choose("tour-kind", "all");
    const now = await sports();
    return allTrue({ label, asks, follows, changed: have(now, WALKS, "mtb"), others_not: Object.keys(now).every((name) => WALKS.includes(name) || now[name] === before[name]) }, { now });
  });

  await run("statistics_count_the_new_sport", async () => {
    // Both changes took the values of the terrain away; the refresh they start brings them back.
    await untilCore("the terrain of the changed tours", async () => (await withTerrain()) === COUNT - 1, LONG_MS);
    await openView("stats");
    click(document.querySelector<HTMLElement>('#stats-period button[data-period="all"]')!);
    const records = await api.tracksList();
    const line = (sport: Activity) => all("#stats-sports li").find((row) => row.querySelector(".stats-sport-name")!.textContent === t(`activity.${sport}`))?.querySelector(".stats-sport-facts")!.textContent ?? "";
    /** Way and ascent as they are shown: "0:20 h · 5,0 km · ↑ 120 m · …". */
    const right = (sport: Activity, wanted: string[]) => {
      const way = records.filter(({ name }) => wanted.includes(name!)).reduce((sum, { stats }) => sum + stats!.distance_m, 0);
      const [, distance, ascent = ""] = line(sport).split(" · ");
      return way > 0 && distance === totalKilometres(way) && /[1-9]/.test(ascent);
    };
    const shown = () => right("longboard", BOARDS_AS_WALKS) && right("mtb", WALKS) && right("hike", BIKES) && right("bike", [BOARD_AS_RIDE, PARTLY_CAR]);
    await until("the sports", shown).catch(() => undefined);
    const now = await sports();
    return allTrue({ shown: shown(), kept: have(now, BOARDS_AS_WALKS, "longboard") && have(now, WALKS, "mtb") }, { lines: all("#stats-sports li").map((row) => row.textContent) });
  });
  api.toursLongboardSince = toursLongboardSince;
}
