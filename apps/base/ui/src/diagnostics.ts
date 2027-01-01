/**
 * Developer diagnostics, inactive unless requested through environment
 * variables of the host process (see docs/ENTWICKELN.md):
 *  - OUTDOOR_FPS_PROBE: animate the map, report frame timing, exit.
 *  - OUTDOOR_STARTUP_PROBE: report when the page was ready and the map drawn, exit.
 *  - OUTDOOR_SELFTEST_SPEED=<factor>: replay speed of OUTDOOR_SELFTEST (default 100).
 *  - OUTDOOR_SNAPSHOT=<png file>: save a picture of the map, exit; with
 *    OUTDOOR_SNAPSHOT_STYLE=window:<what> one of the whole window, see `showForSnapshot`.
 *  - OUTDOOR_SELFTEST_REGIONS=<catalog>: download, show and delete the first
 *    region of a catalog through the real controls, report, exit.
 *  - OUTDOOR_SELFTEST_BUILD=<west>,<south>,<east>,<north>;<name>: choose the
 *    area on the map, build it as a region through the real controls, report,
 *    exit.
 *  - OUTDOOR_SELFTEST_ROUTE=<lat>,<lon>;<lat>,<lon>[;…]: plan a hike through
 *    these points with the real controls, save it, report, exit. Together with
 *    OUTDOOR_SNAPSHOT the picture shows the route.
 *  - OUTDOOR_SELFTEST_SEARCH=<text>;<lat>,<lon>: search around this place and
 *    go through "Route hierher" with real mouse events, report, exit.
 *  - OUTDOOR_SELFTEST_SHARE=1: switch the home-network share on and off with
 *    real clicks, read the catalog and routes from it, report, exit. Together
 *    with OUTDOOR_SNAPSHOT the picture shows the share controls.
 *  - OUTDOOR_SELFTEST_CONNECTIONS=1: open "Einstellungen → Verbindungen" with
 *    real clicks, check its two cards and what moved there, let "Gerät
 *    verbinden" switch the share on, go back, report, exit.
 *  - OUTDOOR_SELFTEST_TRANSFER=<tour package>: switch the share on, pair a
 *    second app ("phone") with the real dialog, send tours from it, check what
 *    Base shows of them (list, message, questions, a note being typed), remove
 *    the device, report, exit. The report holds no addresses, codes or folders.
 *    With OUTDOOR_SELFTEST_TRANSFER_PHASE=prepare|verify: the questions before
 *    and after a restart of Base (see `transferPrepare`, `transferVerify`).
 *  - OUTDOOR_SELFTEST=<gpx file>: drive the real controls through a recording
 *    with a simulated receiver, report what the page shows, exit.
 *  - OUTDOOR_SELFTEST_TOURS=<zip>: import a tour package from Trail twice in
 *    "Touren", check list, sections, map, photo pins, filmstrip and photo
 *    view, the notes with transcription (OUTDOOR_WHISPER: a stand-in
 *    program, or a missing one) and the speech settings, report, exit.
 *  - OUTDOOR_SELFTEST_FLIGHTS=<folder>: import the IGC files of this folder
 *    (`fixtures/flights`) in "Touren", check list, filters, total, starting
 *    value and the questions about them, report, exit, see flight-selftest.ts.
 *  - OUTDOOR_SELFTEST_STATS=<zip>;<folder>: import a tour package, a GPX file
 *    and the IGC files of the folder, go through "Statistik" with real mouse
 *    events (periods, measure, records, the tab "Flüge" with the start value)
 *    and compare with "Touren", report, exit, see stats-selftest.ts.
 *  - OUTDOOR_SELFTEST_BODY=<zip>: import a tour package, enter the body data
 *    and the extra load of its tour with real mouse and keyboard events,
 *    check the energy line, report, exit, see body-selftest.ts.
 *  - OUTDOOR_SELFTEST_GEAR=1: go through "Ausrüstung" with real mouse events
 *    and typed input (items, modules, input errors, deleting), report, exit,
 *    see gear-selftest.ts.
 *  - OUTDOOR_SELFTEST_PACK=1: plan and save a route, go through its
 *    "Packliste" with real mouse events (modules, ticks, striking, adding, a
 *    changed module, reset, removing, a map click with the list open, a
 *    damaged list, the route deleted), report, exit, see
 *    pack-selftest.ts. With OUTDOOR_SNAPSHOT a picture of the sidebar in the
 *    state OUTDOOR_SELFTEST_PACK_SHOT names.
 *  - OUTDOOR_SELFTEST_BOOKS=<zip> with OUTDOOR_SELFTEST_BOOKS_PDF=<file> and
 *    OUTDOOR_WHISPER=<stand-in>: make photo books of a tour package with an
 *    Ollama played in this process, leaf through them, save them as PDF,
 *    remove them with their account, report, exit, see books-selftest.ts.
 *    With OUTDOOR_SELFTEST_BOOKS_PART=change, then =restart: change a book, and
 *    look at it after a new start, see books-selftest-change.ts.
 *  - OUTDOOR_SELFTEST_LIBRARY=1: photo folders and the area "Fotos" with invented
 *    folders and a played Ollama, report, exit, see library-selftest.ts. Then with
 *    OUTDOOR_SELFTEST_LIBRARY_PART=restart: look at them after a new start.
 *  - OUTDOOR_SELFTEST_PEOPLE=1: "Fotos › Personen" and the faces on photos in large
 *    with drawn photos and a finder in place of the model, report, exit, see
 *    people-selftest.ts. Then with OUTDOOR_SELFTEST_PEOPLE_PART=restart: look at them
 *    after a new start.
 *  - OUTDOOR_SELFTEST_CALENDAR=1: make, change, copy and save a photo calendar with
 *    drawn photos and a played Ollama, report, exit, see calendar-selftest.ts. Then
 *    with OUTDOOR_SELFTEST_CALENDAR_PART=restart: look at it after a new start.
 *  - OUTDOOR_SELFTEST_TOUR_PHOTOS=1: import many GPX files, and the photos of a photo
 *    folder in the tours and flights they were taken on, report, exit, see
 *    tour-photos-selftest.ts.
 *  - OUTDOOR_SELFTEST_TOUR_CHECK=1: "Touren prüfen" and the sport of many tours at
 *    once, with invented tours stored with the wrong sport, report, exit, see
 *    tour-check-selftest.ts.
 *  - OUTDOOR_SELFTEST_FLIGHTMAP=<folder>: the flight map (`fixtures`): airspace hint,
 *    drawing and popup, planning before the popup, the automatic switch to the flight map
 *    for flights, then the 3D replay of a flight with real mouse, wheel and keyboard events
 *    (see replay-selftest.ts), report, exit, see flightmap-selftest.ts.
 *  - OUTDOOR_SELFTEST_CLOSE=<zip>;<mode>: type into a note and close the
 *    window at once, see `closeSelfTest`.
 *  - OUTDOOR_SELFTEST_PUBLISH=<address> with OUTDOOR_SELFTEST_PUBLISH_KEY=<key>:
 *    publish the test region to a ZeroGrid server, update and remove it, try a
 *    wrong key and a closed port, all with real clicks in "Karten", report, exit.
 *    The report holds neither address nor key. Together with OUTDOOR_SNAPSHOT the
 *    picture shows the region list and the "Server" part.
 *  - OUTDOOR_SELFTEST_ACCOUNTS=<address> with OUTDOOR_SELFTEST_ACCOUNTS_CODES=<code>,<code>:
 *    sign in, switch and lock with real input, see account-selftest.ts. With
 *    OUTDOOR_SNAPSHOT a picture of the section "Konto", or with
 *    OUTDOOR_SELFTEST_ACCOUNTS_SHOT=signin one of the sign-in page.
 *  - OUTDOOR_SELFTEST_SYNC=<address> with OUTDOOR_SELFTEST_SYNC_CODE=<code>:
 *    sync tours with a second device through a server, see sync-selftest.ts.
 *    With OUTDOOR_SNAPSHOT a picture of the section "Konto", or with
 *    OUTDOOR_SELFTEST_SYNC_SHOT=tours one of the tour list.
 *  - OUTDOOR_SELFTEST_MESSAGES=1: "Nachrichten" against a test server Base
 *    starts itself, with a second device of another account, see
 *    messages-selftest.ts. With OUTDOOR_SNAPSHOT a picture of the whole window
 *    with a filled conversation.
 */
import { invoke } from "@tauri-apps/api/core";
import { LngLat, LngLatBounds } from "maplibre-gl";
import { api, events, type Bbox, type TransferEvent } from "./api";
import type { FlightLog } from "./flight-log";
import { accountSelfTest, type AccountSelftestSetup } from "./account-selftest";
import { syncSelfTest, type SyncSelftestSetup } from "./sync-selftest";
import { messagesSelfTest, type MessagesSelftestSetup } from "./messages-selftest";
import type { MessagesView } from "./messages-view";
import { flightSelfTest } from "./flight-selftest";
import { flightMapSelfTest } from "./flightmap-selftest";
import type { ReplayBar } from "./replay-bar";
import { statsSelfTest } from "./stats-selftest";
import { gearSelfTest } from "./gear-selftest";
import { gpxFile, manyGpxFiles } from "./gpx-selftest";
import { booksSelfTest, type BooksSelftestSetup } from "./books-selftest";
import { photoSelfTest } from "./photo-selftest";
import type { PhotosSelftestSetup } from "./photo-selftest-tools";
import { librarySelfTest, type LibrarySelftestSetup } from "./library-selftest";
import { peopleSelfTest, type PeopleSelftestSetup } from "./people-selftest";
import { calendarSelfTest, calendarSetup } from "./calendar-selftest";
import { reviewSelfTest, reviewSetup } from "./review-selftest";
import { tourCheckSelfTest } from "./tour-check-selftest";
import { tourPhotosSelfTest, type TourPhotosSetup } from "./tour-photos-selftest";
import type { CalendarView } from "./calendar-view";
import type { ReviewView } from "./review-view";
import type { PeopleSettings } from "./people-settings";
import type { LibraryView } from "./library-view";
import type { FoldersPage } from "./folders-view";
import type { BooksView } from "./books-view";
import { bodySelfTest } from "./body-selftest";
import type { BodyForm } from "./body-form";
import type { GearView } from "./gear-view";
import { packSelfTest, type PackSelftestSetup } from "./pack-selftest";
import type { PackListPage } from "./pack-list";
import type { AirspacePanel } from "./airspace";
import type { RegionsPanel } from "./regions";
import { t, type MessageKey } from "./i18n";
import { TOUR_WIDTHS, type MapCamera, type MapView } from "./map";
import type { RoutePanel } from "./route";
import { notePins, type NotesTab } from "./notes";
import { fitPhotoSize, freeMiddleOffset, parseWanted, PHOTO_SIZE_KEY, type Box, type Size } from "./photo-size";
import { SELECTED_TOUR_COLOR, TICKED_TOUR_COLORS, TickedColors } from "./tour-colors";
import { labelsOf, pinsOf, tourPhotos } from "./tour-photos";
import type { PairingPanel } from "./pairing";
import type { PublishPanel } from "./publish";
import { clock, day, type ToursPanel } from "./tours";
import type { SettingsPage } from "./settings";
import { parentOf, VIEWS, type Section, type ViewName } from "./shell";
import { SIDEBAR_WIDTH_KEY } from "./sidebar-size";
import { SIDEBAR_DEFAULT, SIDEBAR_MIN } from "./ui-logic";

export const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

export async function until(what: string, condition: () => boolean, timeoutMs = 15_000): Promise<void> {
  const start = performance.now();
  while (!condition()) {
    if (performance.now() - start > timeoutMs) throw new Error(`timed out waiting for ${what}`);
    await sleep(50);
  }
}

/** The nearest box between `el` and `block` that scrolls up and down, if any. */
function scrolledIn(el: HTMLElement, block: HTMLElement): HTMLElement | null {
  for (let up = el.parentElement; up && up !== block; up = up.parentElement) {
    if (["auto", "scroll"].includes(getComputedStyle(up).overflowY)) return up;
  }
  return null;
}

/** Things in the sidebar that stick out of their section or lie on top of the next one. */
export function layoutProblems(): string[] {
  const problems: string[] = [];
  const blocks = [
    ...document.querySelectorAll<HTMLElement>("#sidebar > *:not(.view), #sidebar > .view:not([hidden]) > *"),
  ].filter((el) => el.offsetParent !== null);
  blocks.forEach((block, i) => {
    const box = block.getBoundingClientRect();
    for (const el of block.querySelectorAll<HTMLElement>("*")) {
      const seen = el.getBoundingClientRect();
      if (seen.width === 0 || seen.height === 0) continue;
      // What a closed <details> holds is not shown, whatever its box says.
      if (el.tagName !== "SUMMARY" && el.closest("details:not([open])")) continue;
      // Nor what a list that scrolls in itself has scrolled out of its sight; the list itself is checked.
      const scroller = scrolledIn(el, block);
      const sight = scroller?.getBoundingClientRect();
      const inner = sight
        ? { left: seen.left, right: seen.right, top: Math.max(seen.top, sight.top), bottom: Math.min(seen.bottom, sight.bottom) }
        : seen;
      if (inner.bottom <= inner.top) continue;
      const name = el.id || el.className || el.tagName;
      if (inner.right > box.right + 0.5 || inner.left < box.left - 0.5) problems.push(`${name} wider than its section`);
      if (inner.bottom > box.bottom + 0.5) problems.push(`${name} below its section`);
    }
    const next = blocks[i + 1]?.getBoundingClientRect();
    if (next && box.bottom > next.top + 0.5) problems.push(`${block.id || block.tagName} overlaps the next block`);
  });
  return [...new Set(problems)];
}

async function fpsProbe(view: MapView): Promise<void> {
  const map = view.map;
  await new Promise<void>((resolve) => (map.loaded() ? resolve() : map.once("idle", () => resolve())));
  const gl = map.getCanvas().getContext("webgl2");
  const info = gl?.getExtension("WEBGL_debug_renderer_info");
  const renderer = gl && info ? String(gl.getParameter(info.UNMASKED_RENDERER_WEBGL)) : "unknown";

  const durationMs = 10_000;
  const frames: number[] = [];
  let last = performance.now();
  const start = last;
  map.easeTo({ zoom: 14.5, bearing: 180, pitch: 45, duration: durationMs, easing: (x: number) => x });
  await new Promise<void>((resolve) => {
    const tick = (now: number) => {
      frames.push(now - last);
      last = now;
      if (now - start < durationMs) requestAnimationFrame(tick);
      else resolve();
    };
    requestAnimationFrame(tick);
  });
  frames.sort((a, b) => a - b);
  const total = frames.reduce((a, b) => a + b, 0);
  await api.probeReport({
    renderer,
    frames: frames.length,
    fps_avg: (frames.length * 1000) / total,
    frame_ms_median: frames[Math.floor(frames.length / 2)],
    frame_ms_p95: frames[Math.floor(frames.length * 0.95)],
    frame_ms_max: frames[frames.length - 1],
    canvas: `${map.getCanvas().width}x${map.getCanvas().height}`,
  });
}

async function selfTest(view: MapView, gpxPath: string): Promise<void> {
  const el = (id: string) => document.getElementById(id) as HTMLElement;
  const click = (id: string) => el(id).click();
  const text = (id: string) => el(id).textContent ?? "";
  const report: Record<string, unknown> = {};
  try {
    await openSettingsPage("advanced");
    const tracksBefore = document.querySelectorAll("#track-list li[data-id]").length;
    (el("activity") as HTMLSelectElement).value = "bike";
    // If the previous run ended mid-recording, take it up again instead of starting anew.
    report.recovery_offered = !el("recovery").hidden;
    if (report.recovery_offered) {
      click("recovery-continue");
      await until("recording continued", () => !el("rec-pause").hidden && el("recovery").hidden === true);
      report.points_recovered = view.liveLinePointCount();
    }
    await api.locationStartReplay(gpxPath, (await invoke<number | null>("selftest_speed")) ?? 100);
    if (!report.recovery_offered) click("rec-start");
    await until("recording phase", () => !el("rec-pause").hidden);
    report.advanced_value_while_recording = text("settings-advanced-value");
    await openView("plan");
    report.badge_while_recording = el("rail-settings").classList.contains("badge");
    await openSettingsPage("advanced");
    const atStart = view.liveLinePointCount();
    await until("live points", () => view.liveLinePointCount() > atStart + 100, 600_000);
    report.marker_on_map = document.querySelector(".position-marker") !== null;
    report.source_status = text("loc-status");

    click("rec-pause");
    await until("paused", () => !el("rec-resume").hidden);
    const atPause = view.liveLinePointCount();
    await sleep(500);
    report.points_added_while_paused = view.liveLinePointCount() - atPause;
    click("rec-resume");
    await until("resumed", () => !el("rec-pause").hidden);
    await until("more live points", () => view.liveLinePointCount() > atPause + 100, 600_000);

    report.live_points = view.liveLinePointCount();
    report.live_stats = text("live-stats");
    click("rec-stop");
    await until("track in list", () => document.querySelectorAll("#track-list li[data-id]").length > tracksBefore);
    await until("track detail", () => !el("track-detail").hidden && text("track-stats") !== "");
    report.phase_after_stop = text("rec-phase");
    report.badge_after_stop = el("rail-settings").classList.contains("badge");
    report.tours_shown_after_stop = !el("view-tours").hidden;
    report.tracks_listed = document.querySelectorAll("#track-list li[data-id]").length;
    report.first_track = text("track-list").slice(0, 80);
    report.track_stats = text("track-stats");
    report.layout_problems = layoutProblems();
    report.legend_entries = document.querySelectorAll("#legend-list li").length;
    report.attribution_lines = document.querySelectorAll("#about-attribution li").length;
    report.message = text("message");
    report.advanced_value_after_stop = text("settings-advanced-value");
    report.ok =
      report.advanced_value_while_recording === "Aufzeichnung läuft" &&
      report.advanced_value_after_stop === "GPS-Wiedergabe, Aufzeichnung" &&
      report.badge_while_recording === true &&
      report.badge_after_stop === false &&
      report.tours_shown_after_stop === true;
  } catch (e) {
    report.ok = false;
    report.error = String(e);
    report.message = text("message");
  }
  await api.probeReport(report);
}

/**
 * Downloads, hides, shows and deletes the first region of `catalog` in "Karten
 * → Meine Karten", all through selecting its row and the bar with real clicks;
 * checks that the selection, the bar and an open menu survive the list being
 * drawn again and that the bar keeps to the selected row.
 */
async function regionsSelfTest(view: MapView, regions: RegionsPanel, publish: PublishPanel, catalog: string): Promise<void> {
  const el = (id: string) => document.getElementById(id) as HTMLElement;
  const LIST = "region-list";
  const first = () => document.querySelector<HTMLElement>(`#${LIST} > li`);
  let id = "";
  const mark = () => rowMark(LIST, id);
  const title = () => listItem(LIST, id)?.querySelector(".zg-list-title")?.textContent ?? "";
  // While a style is being replaced there is none.
  const sources = () => Object.keys(view.map.getStyle()?.sources ?? {});
  const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
  const report: Record<string, unknown> = {};
  try {
    await openSection("maps-regions");
    report.catalog_open_without_source = (el("catalog") as HTMLDetailsElement).open;
    (el("catalog-source") as HTMLInputElement).value = catalog;
    clickElement(el("catalog-apply"));
    await until("catalog listed", () => first() !== null);
    id = first()!.dataset.id!;
    report.offered = `${title()} – ${mark()}`;
    report.bar_before_selection = barState();
    report.sources_before = sources();
    await selectRow(LIST, id);
    report.bar_available = barState()?.primary;
    await barAction("download");
    // At once, before the first progress: the row shows the download with "Abbrechen".
    report.row_buttons_while_loading = rowButtons(LIST, id).length;
    report.cancel_in_row = rowButtons(LIST, id)[0]?.textContent;
    await until("region installed", () => barPrimary() === t("maps.show"), 120_000);
    await until("offline sources", () => sources().includes("basemap"));
    report.row_buttons_after = rowButtons(LIST, id).length;
    report.sources_installed = sources();
    report.message_installed = el("message").textContent;
    const installed = barState();
    report.bar_installed = installed;

    // The bar keeps to the selected row while other rows and the server change.
    regions.onProgress({ region: `${id}-other`, done: 1, total: 2 });
    await publish.refresh();
    report.bar_belongs_to_selection = same(barState(), installed) && barState()?.title === title();

    regions.redraw();
    report.selection_survives_redraw =
      listItem(LIST, id)?.getAttribute("aria-selected") === "true" && same(barState(), installed);
    clickElement(el("action-more"));
    await until("menu", () => document.querySelector(".zg-menu") !== null);
    regions.redraw();
    report.menu_survives_redraw = document.querySelector(".zg-menu") !== null;
    clickElement(el("action-more"));

    // "⋯" from the keyboard: Enter opens it with the focus on its first entry, the arrows,
    // Home and End move among the entries, a redraw keeps the focus, Escape gives it back to "⋯".
    const more = el("action-more");
    const enabled = () =>
      [...(menuShown()?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]') ?? [])]
        .filter((b) => !b.disabled)
        .map((b) => b.dataset.action ?? "");
    const at = () =>
      menuShown()?.contains(document.activeElement) ? ((document.activeElement as HTMLElement).dataset.action ?? null) : null;
    more.focus();
    pressKey("Enter");
    await until("menu by keyboard", () => menuShown() !== null);
    const ids = enabled();
    const keys: Record<string, unknown> = { entries: ids, open: at() };
    pressKey("ArrowDown");
    keys.down = at();
    pressKey("ArrowUp");
    keys.up = at();
    pressKey("ArrowUp");
    keys.wrap_up = at();
    pressKey("ArrowDown");
    keys.wrap_down = at();
    pressKey("End");
    keys.end = at();
    regions.redraw();
    keys.redraw = at();
    pressKey("Home");
    keys.home = at();
    pressKey("Escape");
    keys.escape_closed = menuShown() === null;
    keys.escape_focus = document.activeElement === more;
    pressKey("Enter");
    await until("menu by keyboard again", () => menuShown() !== null);
    pressKey("Tab");
    keys.tab_closed = menuShown() === null;
    keys.tab_focus = document.activeElement === more;
    report.menu_keys = keys;
    report.menu_keys_ok =
      ids.length >= 2 &&
      keys.open === ids[0] &&
      keys.down === ids[1] &&
      keys.up === ids[0] &&
      keys.wrap_up === ids.at(-1) &&
      keys.wrap_down === ids[0] &&
      keys.end === ids.at(-1) &&
      keys.redraw === ids.at(-1) &&
      keys.home === ids[0] &&
      keys.escape_closed === true &&
      keys.escape_focus === true &&
      keys.tab_closed === true &&
      keys.tab_focus === true;

    // Hiding keeps the region in the list but takes it off the map; showing brings it back.
    // "Ausblenden" chosen with the arrows and Enter; the focus goes back to "⋯".
    pressKey("Enter");
    await until("menu for hiding", () => menuShown() !== null);
    for (let i = 0; i < ids.length && at() !== "hide"; i++) pressKey("ArrowDown");
    pressKey("Enter");
    report.menu_enter_focus = document.activeElement === more && menuShown() === null;
    await until("region hidden", () => mark() === t("maps.mark.hidden"));
    await until("sources hidden", () => !sources().includes("basemap"));
    report.hidden_mark = mark();
    report.hidden_dimmed = listItem(LIST, id)?.hasAttribute("data-dimmed");
    report.hidden_menu = barState()?.menu;
    report.sources_hidden = sources();
    await barAction("unhide");
    await until("region shown", () => mark() !== t("maps.mark.hidden"));
    await until("sources back", () => sources().includes("basemap"));
    report.shown_again_mark = mark();

    const asked: string[] = [];
    regions.autoConfirm = (question) => {
      asked.push(question);
      return true;
    };
    await barAction("delete");
    await until("region deleted", () => mark() === t("maps.mark.available"));
    await until("sources gone", () => !sources().includes("basemap"));
    regions.autoConfirm = null;
    report.delete_asked = asked;
    report.bar_after_delete = barState();
    report.after_delete = mark();
    // The bar went away with "⋯" in it: the focus is in the list, not lost.
    report.focus_after_delete = el(LIST).contains(document.activeElement);

    // A second click and `Escape` take the selection back.
    await selectRow(LIST, id);
    clickElement(listItem(LIST, id)!.querySelector<HTMLElement>(".zg-list-head")!);
    const secondClick = barState() === null && !listItem(LIST, id)!.hasAttribute("data-selected");
    await selectRow(LIST, id);
    document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    report.deselected = secondClick && barState() === null && !listItem(LIST, id)!.hasAttribute("data-selected");
    report.layout_problems = layoutProblems();

    const menu = (installed?.menu ?? []).join("|");
    report.ok =
      report.catalog_open_without_source === true &&
      report.bar_before_selection === null &&
      report.bar_available === t("maps.download") &&
      report.row_buttons_while_loading === 1 &&
      report.row_buttons_after === 0 &&
      menu.includes(t("maps.hide")) &&
      menu.includes(t("maps.delete")) &&
      report.bar_belongs_to_selection === true &&
      report.selection_survives_redraw === true &&
      report.menu_survives_redraw === true &&
      report.menu_keys_ok === true &&
      report.menu_enter_focus === true &&
      report.hidden_mark === t("maps.mark.hidden") &&
      report.hidden_dimmed === true &&
      ((report.hidden_menu as string[] | undefined) ?? []).includes(t("maps.unhide")) &&
      !(report.sources_hidden as string[]).includes("basemap") &&
      asked.length === 1 &&
      report.bar_after_delete === null &&
      report.focus_after_delete === true &&
      report.deselected === true &&
      (report.layout_problems as string[]).length === 0;
  } catch (e) {
    report.ok = false;
    report.error = String(e);
    report.message = el("message").textContent;
    report.hint = el("catalog-hint").textContent;
  }
  regions.autoConfirm = null;
  await api.probeReport(report);
}

/**
 * Chooses `bbox` with real mouse events, as a user would: a drag first (must
 * move the map, not set a corner), two corner clicks, then moving the finished
 * rectangle by dragging inside it and back. Notes what happened in `report`.
 */
async function chooseArea(view: MapView, bbox: Bbox, report: Record<string, unknown>): Promise<void> {
  const map = view.map;
  const canvas = map.getCanvas();
  const mouse = (type: string, x: number, y: number) => {
    const box = canvas.getBoundingClientRect();
    const init = { clientX: box.left + x, clientY: box.top + y, bubbles: true, button: 0, buttons: type === "mouseup" || type === "click" ? 0 : 1 };
    canvas.dispatchEvent(new MouseEvent(type, init));
  };
  const drag = async (from: [number, number], to: [number, number]) => {
    mouse("mousedown", ...from);
    for (let i = 1; i <= 5; i++) {
      mouse("mousemove", from[0] + ((to[0] - from[0]) * i) / 5, from[1] + ((to[1] - from[1]) * i) / 5);
      await sleep(30);
    }
    mouse("mouseup", ...to);
    mouse("click", ...to);
    await sleep(300);
  };
  const click = async ([x, y]: [number, number]) => {
    mouse("mousedown", x, y);
    mouse("mouseup", x, y);
    mouse("click", x, y);
    await sleep(150);
  };
  const point = (lng: number, lat: number): [number, number] => {
    const { x, y } = map.project([lng, lat]);
    return [x, y];
  };
  const [w, s, e, n] = bbox;

  map.jumpTo({ center: [(w + e) / 2, (s + n) / 2] });
  const before = map.getCenter();
  await drag([200, 200], [300, 260]);
  report.drag_moved_map = map.getCenter().distanceTo(before) > 1;
  report.drag_set_corner = view.isDrawingArea() || view.currentArea() !== null;

  map.fitBounds([w, s, e, n], { padding: 60, duration: 0 });
  await sleep(300);
  await click(point(w, n));
  report.after_first_click = text("build-hint");
  await click(point(e, s));
  const drawn = view.currentArea();
  report.drawn_area = drawn?.map((v) => v.toFixed(3));

  const centre = point((w + e) / 2, (s + n) / 2);
  const mapBefore = map.getCenter();
  await drag(centre, [centre[0] + 40, centre[1]]);
  const moved = view.currentArea();
  report.area_moved = drawn !== null && moved !== null && moved[0] > drawn[0] && moved[2] > drawn[2];
  report.map_kept_still = map.getCenter().distanceTo(mapBefore) < 1;
  await drag([centre[0] + 40, centre[1]], centre);
  report.hint_with_area = text("build-hint");
}

export function text(id: string): string {
  return document.getElementById(id)?.textContent ?? "";
}

async function buildSelfTest(view: MapView, spec: string): Promise<void> {
  const el = (id: string) => document.getElementById(id) as HTMLElement;
  const text = (id: string) => el(id).textContent ?? "";
  const report: Record<string, unknown> = {};
  const steps: string[] = [];
  let id = "";
  const unlisten = await events.onBuildProgress((progress) => {
    id = progress.region;
    if (progress.index > 0) steps.push(`${progress.index}/${progress.total} ${progress.step}`);
  });
  // The id is made from the name; the list shows the name of the built package.
  const row = () => (id ? listItem("region-list", id) : null) ?? undefined;
  // After "Bauen", Base stands on "Meine Karten" with the new row selected and "Abbrechen" in it.
  let landed = false;
  const lands = new MutationObserver(() => {
    const item = row();
    landed ||=
      !el("view-maps-regions").hidden &&
      item?.getAttribute("aria-selected") === "true" &&
      rowButtons("region-list", id).some((b) => b.textContent === t("maps.cancel"));
  });
  lands.observe(el("region-list"), { subtree: true, childList: true, attributes: true });
  try {
    await openSection("maps-build");
    const [box, name, template] = spec.split(";");
    const bbox = (box ?? "").split(",").map(Number) as Bbox;
    if (bbox.length !== 4 || bbox.some(Number.isNaN) || !name || (template && template !== "urlaub"))
      throw new Error("expected <w>,<s>,<e>,<n>;<name>[;urlaub]");
    await until("build status", () => !(el("build-pick") as HTMLButtonElement).disabled || text("build-hint") !== "");
    report.hint_before = text("build-hint");
    clickElement(el("build-pick"));
    await chooseArea(view, bbox, report);
    const input = el("build-name") as HTMLInputElement;
    input.value = name;
    input.dispatchEvent(new Event("input"));
    if (template) {
      const select = el("build-template") as HTMLSelectElement;
      select.value = template;
      select.dispatchEvent(new Event("change"));
    }
    report.template = (el("build-template") as HTMLSelectElement).value;
    report.template_hint = text("build-template-hint");
    await until("estimate", () => text("build-estimate").startsWith("ca."), 60_000);
    report.estimate = text("build-estimate");
    report.layout_problems = layoutProblems();
    clickElement(el("build-start"));
    await until("build started", () => row() !== undefined, 60_000);
    // A real build of a large area takes a long time; a failed one ends the test at once.
    const installed = () =>
      row() !== undefined && rowButtons("region-list", id).length === 0 && barPrimary() === t("maps.show");
    const ended = () => [t("error.build_failed"), t("maps.build.cancelled")].some((s) => text("message").startsWith(s));
    await until("region built", () => installed() || ended(), 4 * 3600_000);
    if (!installed()) throw new Error("build ended without an installed region");
    report.id = row()?.dataset.id;
    report.lands_on_regions = landed;
    report.facts = row()?.querySelector(".zg-list-facts")?.textContent;
    report.bar = barState();
    report.row_buttons = rowButtons("region-list", id).map((b) => b.textContent);
    report.message = text("message");
    report.layout_problems_after = layoutProblems();
    report.ok = landed;
  } catch (e) {
    report.ok = false;
    report.error = String(e);
    report.message = text("message");
    report.hint = text("build-hint");
    report.estimate = text("build-estimate");
  }
  lands.disconnect();
  unlisten();
  report.steps_seen = steps;
  await api.probeReport(report);
}

async function routeSelfTest(view: MapView, panel: RoutePanel, spec: string, exit: boolean): Promise<void> {
  const el = (id: string) => document.getElementById(id) as HTMLElement;
  const text = (id: string) => el(id).textContent ?? "";
  const report: Record<string, unknown> = {};
  try {
    await openView("plan");
    const points = spec.split(";").map((pair) => pair.split(",").map(Number));
    const saved = document.querySelectorAll("#route-list li[data-id]").length;
    report.profiles = [...el("route-profile").querySelectorAll("option")].map((o) => o.textContent);
    // Longboard: offered after the bikes, with their three controls at its own defaults.
    {
      const select = el("route-profile") as HTMLSelectElement;
      const before = select.value;
      const choose = (value: string) => {
        select.value = value;
        select.dispatchEvent(new Event("change", { bubbles: true }));
      };
      choose("longboard");
      const controls = [...el("route-options").querySelectorAll("input")].map((input) => Number(input.value));
      const values = [...select.options].map((o) => o.value);
      report.longboard = {
        chosen: select.value === "longboard",
        after_road_bike: values.indexOf("longboard") === values.indexOf("road_bike") + 1,
        before_car: values.indexOf("longboard") + 1 === values.indexOf("car"),
        name: select.selectedOptions[0]?.textContent ?? "",
        controls,
        defaults: controls.join() === "0,0.2,1",
      };
      choose(before);
    }
    el("route-edit").click();
    const places = points.map(([lat, lon]) => new LngLat(lon ?? 0, lat ?? 0));
    const first = places[0];
    if (!first) throw new Error("no waypoints given");
    view.map.fitBounds(
      places.reduce((bounds, place) => bounds.extend(place), new LngLatBounds(first, first)),
      { padding: 80, duration: 0 },
    );
    await sleep(300);
    // Real mouse events on the map, as a user would cause them.
    const canvas = view.map.getCanvas();
    const box = canvas.getBoundingClientRect();
    const clickAt = async (place: LngLat) => {
      const { x, y } = view.map.project(place);
      for (const type of ["mousedown", "mouseup", "click"]) {
        const init = { clientX: box.left + x, clientY: box.top + y, bubbles: true, button: 0 };
        canvas.dispatchEvent(new MouseEvent(type, init));
      }
      await sleep(100);
    };
    // With four or more points: all but the last on foot, the last leg by
    // mountain bike, a stage ending at the second point, then one point undone.
    const legs = places.length >= 4;
    for (const place of legs ? places.slice(0, -1) : places) await clickAt(place);
    if (legs) {
      await until("hiking legs drawn", () => view.routeColors().length === places.length - 2);
      const select = el("route-profile") as HTMLSelectElement;
      select.value = "mtb";
      select.dispatchEvent(new Event("change"));
      const last = places[places.length - 1];
      if (last) await clickAt(last);
      await until("all legs drawn", () => view.routeColors().length === places.length - 1);
      const second = document.querySelectorAll<HTMLElement>(".waypoint-marker")[1];
      second?.dispatchEvent(new MouseEvent("click", { bubbles: true }));
      await until("waypoint menu", () => document.querySelector(".waypoint-menu") !== null);
      report.menu = [...document.querySelectorAll(".waypoint-menu button")].map((b) => b.textContent);
      document.querySelector<HTMLElement>(".waypoint-menu .stage-toggle")?.click();
      await until("stages shown", () => !el("route-stages").hidden);
      await sleep(300);
      report.leg_colors = view.routeColors();
      report.stage_markers = document.querySelectorAll(".waypoint-marker.stage-end").length;
      report.stages = [...el("route-stages").querySelectorAll("li")].map((row) => row.textContent);
      report.legend = [...el("route-legend").querySelectorAll("span > span")].map((s) => s.parentElement?.textContent);
      report.chart_areas = el("route-chart").querySelectorAll("path").length;
      report.chart_stage_lines = el("route-chart").querySelectorAll("line.stage").length;
      report.stats_with_legs = [...el("route-stats").querySelectorAll("div")].map((row) => row.textContent);
      report.layout_problems_legs = layoutProblems();
      el("route-undo").click();
      await until("last leg undone", () => view.routeColors().length === places.length - 2);
      report.after_undo = { colors: view.routeColors(), waypoints: document.querySelectorAll(".waypoint-marker").length };
    }
    await until("route shown", () => !el("route-result").hidden || text("message").includes("("));
    report.waypoints = document.querySelectorAll(".waypoint-marker").length;
    report.stats = [...el("route-stats").querySelectorAll("div")].map((row) => row.textContent);
    report.chart = el("route-chart").querySelector("path") !== null;
    report.chart_scale = el("route-chart").querySelector(".scale")?.textContent;
    report.note = text("route-note");
    report.name = (el("route-name") as HTMLInputElement).value;
    report.layout_problems = layoutProblems();
    // Waypoints can be moved only in "Planen".
    await openView("tours");
    const locked = view.waypointsDraggable();
    report.waypoints_locked_outside_plan = locked.length > 0 && locked.every((d) => !d);
    await openView("plan");
    report.waypoints_editable_in_plan = view.waypointsDraggable().every((d) => d);
    // Save what the panel shows, before the timing below plans another route.
    if (!el("route-result").hidden) {
      el("route-save").click();
      await until("route saved", () => document.querySelectorAll("#route-list li[data-id]").length > saved);
      report.saved = text("route-list");
      await routeListSteps(view, panel, report);
    }
    // How long the core takes for the same route, without the page around it.
    const request = {
      waypoints: places.map((place) => ({ lat: place.lat, lon: place.lng })),
      legs: places.slice(1).map(() => ({ profile: "hike" as const, options: {} })),
      stage_ends: [] as number[],
    };
    const times: number[] = [];
    for (let i = 0; i < 5; i++) {
      const before = performance.now();
      await api.routePlan(request);
      times.push(Math.round(performance.now() - before));
    }
    report.plan_ms = times;
    report.message = text("message");
    el("route-edit").click();
    const longboard = report.longboard as Record<string, unknown>;
    report.ok =
      !el("route-result").hidden &&
      ["chosen", "after_road_bike", "before_car", "defaults"].every((key) => longboard[key] === true) &&
      longboard.name === "Longboard" &&
      report.waypoints_locked_outside_plan === true &&
      report.waypoints_editable_in_plan === true &&
      report.route_row_buttons === 0 &&
      report.route_bar_ok === true &&
      report.route_bar_main_action === true &&
      report.not_loaded_by_one_click === true &&
      report.loaded_by_bar === true &&
      report.loaded_stays_selected === true &&
      report.selection_survives_refresh === true &&
      report.menu_survives_refresh === true &&
      report.deleted_by_menu === true &&
      report.loaded_by_double_click === true &&
      report.escape_in_field_keeps_selection === true &&
      report.escape_drops_selection === true;
  } catch (e) {
    report.ok = false;
    report.error = String(e);
    report.message = text("message");
  }
  if (exit) await api.probeReport(report);
  else api.log("info", JSON.stringify(report));
}

/**
 * The list of saved routes, with the newest route saved: a click selects and
 * loads nothing, "Laden" in the bar loads, the selection and an open menu
 * outlast a redraw of the list, a double click loads at once and "Löschen" in
 * "⋯" deletes (without an account without asking) and hides the bar.
 */
async function routeListSteps(view: MapView, panel: RoutePanel, report: Record<string, unknown>): Promise<void> {
  const el = (id: string) => document.getElementById(id) as HTMLElement;
  const rows = () => [...document.querySelectorAll<HTMLElement>("#route-list > li[data-id]")];
  const row = rows()[0];
  if (!row) throw new Error("no saved route listed");
  const id = row.dataset.id!;
  const name = (el("route-name") as HTMLInputElement).value;
  const shown = () => view.routeColors().length > 0 && !el("route-result").hidden;
  report.route_row_buttons = rowButtons("route-list", id).length;
  clickElement(el("route-clear"));
  await until("route cleared", () => !shown());
  await selectRow("route-list", id);
  report.route_bar = barState();
  const bar = report.route_bar as ReturnType<typeof barState>;
  report.route_bar_ok =
    bar?.title === name &&
    bar.primary === t("route.load") &&
    JSON.stringify(bar.actions) === JSON.stringify([t("route.pack"), t("sendTo.title")]) &&
    JSON.stringify(bar.menu) === JSON.stringify([t("route.delete")]);
  // The bar's "Laden" is the one main action while a route is selected.
  report.route_bar_main_action = visiblePrimaries().length === 1 && barPrimary() === t("route.load");
  await sleep(500);
  report.not_loaded_by_one_click = !shown() && view.waypointPositions().length === 0;
  await barAction("load");
  await until("route loaded", shown);
  report.loaded_by_bar = (el("route-name") as HTMLInputElement).value === name;
  report.loaded_stays_selected = listItem("route-list", id)?.hasAttribute("data-selected") === true && barPrimary() === t("route.load");
  // Drawn again as after a round of the sync, with the menu open: both stay.
  clickElement(el("action-more"));
  await until("menu", () => document.querySelector(".zg-menu") !== null);
  const before = listItem("route-list", id);
  panel.refreshStates();
  await panel.synced([]);
  const after = listItem("route-list", id);
  report.selection_survives_refresh =
    before !== after && after?.hasAttribute("data-selected") === true && barState()?.title === name;
  report.menu_survives_refresh = document.querySelector(".zg-menu [data-action='delete']") !== null;
  // Leave the menu open for "Löschen".
  clickElement(document.querySelector<HTMLElement>(".zg-menu [data-action='delete']")!);
  await until("route deleted", () => rows().length === 0);
  report.deleted_by_menu = barState() === null && el("route-list").querySelector(".empty") !== null;
  // Saved again and double-clicked after "Verwerfen": loaded at once and selected.
  clickElement(el("route-save"));
  await until("saved again", () => rows().length === 1);
  const again = rows()[0]!.dataset.id!;
  clickElement(el("route-clear"));
  await until("cleared again", () => !shown());
  doubleClick(listItem("route-list", again)!.querySelector<HTMLElement>(".zg-list-head") ?? listItem("route-list", again)!);
  await until("loaded by double click", shown);
  report.loaded_by_double_click = listItem("route-list", again)?.hasAttribute("data-selected") === true && barState()?.title === name;
  // `Escape` typed in a field belongs to the field; elsewhere it takes the selection back.
  const escape = (target: HTMLElement) =>
    target.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
  const field = el("route-name");
  field.focus();
  escape(field);
  report.escape_in_field_keeps_selection = barState()?.title === name;
  field.blur();
  escape(document.body);
  report.escape_drops_selection = barState() === null && !listItem("route-list", again)?.hasAttribute("data-selected");
  report.route_layout_problems = layoutProblems();
}

/**
 * Presses `key` on whatever has the focus. Keys of a script click nothing by
 * themselves: an Enter or Space that nothing took clicks the focused button,
 * as the browser would.
 */
export function pressKey(key: string, repeat = false): void {
  const target = (document.activeElement as HTMLElement | null) ?? document.body;
  const taken = !target.dispatchEvent(new KeyboardEvent("keydown", { key, repeat, bubbles: true, cancelable: true }));
  if (!taken && (key === "Enter" || key === " ") && target instanceof HTMLButtonElement) target.click();
}

/** Clicks `el` with real mouse events at its centre, as a user would. */
export function clickElement(el: HTMLElement): void {
  el.scrollIntoView({ block: "center" });
  const box = el.getBoundingClientRect();
  const init = { clientX: box.left + box.width / 2, clientY: box.top + box.height / 2, bubbles: true, cancelable: true, button: 0 };
  el.dispatchEvent(new MouseEvent("mousedown", { ...init, buttons: 1 }));
  el.dispatchEvent(new MouseEvent("mouseup", init));
  el.dispatchEvent(new MouseEvent("click", init));
}

/**
 * Draws the element `id` with the page's style sheets into a PNG through an
 * SVG image, since the snapshot of the map does not show the sidebar.
 */
export async function elementPng(id: string): Promise<number[]> {
  const source = document.getElementById(id);
  if (!source) return [];
  return drawPng(source, Math.ceil(source.getBoundingClientRect().width) + 24, Math.ceil(source.scrollHeight) + 40, 12);
}

/**
 * A picture of the whole window as it is now; the map is left out, as in an
 * area that hides it. `adjust` changes the copy, e.g. to show where a box was
 * scrolled to (a copy starts at the top).
 */
export async function pagePng(adjust?: (copy: HTMLElement) => void): Promise<number[]> {
  return drawPng(document.body, innerWidth, innerHeight, 0, adjust, 1);
}

/**
 * Draws a copy of `source` at `width` × `height` into a PNG, `scale` times as large.
 * The copy keeps the theme of the page (its variables are set on `:root`,
 * which inside the picture would be the SVG) and what was typed; pictures that
 * are shown get copied in, since an SVG image loads nothing.
 */
async function drawPng(
  source: HTMLElement,
  width: number,
  height: number,
  padding: number,
  adjust?: (copy: HTMLElement) => void,
  scale = 2,
  beneath?: (context: CanvasRenderingContext2D) => void,
): Promise<number[]> {
  const copy = source.cloneNode(true) as HTMLElement;
  // What the user entered lives in properties, which a copy does not keep.
  const fields = source.querySelectorAll<HTMLInputElement | HTMLSelectElement>("input, select");
  copy.querySelectorAll<HTMLInputElement | HTMLSelectElement>("input, select").forEach((field, i) => {
    const original = fields[i];
    if (!original) return;
    if (field instanceof HTMLInputElement && original instanceof HTMLInputElement) {
      field.setAttribute("value", original.value);
      if (original.checked) field.setAttribute("checked", "");
    } else {
      field.querySelectorAll("option").forEach((option) => {
        if (option.value === original.value) option.setAttribute("selected", "");
      });
    }
  });
  const images = source.querySelectorAll<HTMLImageElement>("img");
  copy.querySelectorAll<HTMLImageElement>("img").forEach((image, i) => {
    const original = images[i];
    if (!original?.complete || original.naturalWidth === 0 || original.src.startsWith("data:")) return;
    const canvas = document.createElement("canvas");
    canvas.width = original.naturalWidth;
    canvas.height = original.naturalHeight;
    try {
      canvas.getContext("2d")?.drawImage(original, 0, 0);
      image.src = canvas.toDataURL("image/jpeg", 0.85);
    } catch {
      // A picture from elsewhere that may not be read stays empty.
    }
  });
  adjust?.(copy);
  const css = [...document.styleSheets]
    .flatMap((sheet) => [...sheet.cssRules].map((rule) => rule.cssText))
    .join("\n")
    .replaceAll(":root", ":root, [data-snapshot]");
  const page = document.createElement("div");
  page.setAttribute("xmlns", "http://www.w3.org/1999/xhtml");
  page.dataset.snapshot = "";
  const theme = document.documentElement.dataset.zgTheme;
  if (theme) page.dataset.zgTheme = theme;
  // What is drawn beneath shows through where the copy has no ground of its own.
  const ground = beneath ? "transparent" : "var(--panel)";
  page.style.cssText = `width:${width}px;height:${height}px;padding:${padding}px;background:${ground}`;
  const style = document.createElement("style");
  style.textContent = css;
  page.append(style, copy);
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="${width * scale}" height="${height * scale}" viewBox="0 0 ${width} ${height}">` +
    `<foreignObject x="0" y="0" width="${width}" height="${height}">${new XMLSerializer().serializeToString(page)}</foreignObject></svg>`;
  const image = new Image();
  await new Promise<void>((resolve, reject) => {
    image.onload = () => resolve();
    image.onerror = () => reject(new Error("cannot draw the element"));
    image.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
  });
  const canvas = document.createElement("canvas");
  canvas.width = width * scale;
  canvas.height = height * scale;
  const context = canvas.getContext("2d");
  if (!context) return [];
  beneath?.(context);
  context.drawImage(image, 0, 0);
  const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
  return blob ? Array.from(new Uint8Array(await blob.arrayBuffer())) : [];
}

async function shareSelfTest(shot: boolean): Promise<void> {
  const el = (id: string) => document.getElementById(id) as HTMLElement;
  const toggle = () => el("share-on") as HTMLInputElement;
  const url = () => (el("share-details").hidden ? "" : text("share-url"));
  const get = (target: string) => invoke<string>("selftest_fetch", { url: target });
  const report: Record<string, unknown> = {};
  let png: number[] = [];
  try {
    await openConnections();
    await until("share controls", () => !toggle().disabled);
    report.running_before = toggle().checked;
    clickElement(toggle());
    await until("share url shown", () => url() !== "" || text("share-none") !== "", 15_000);
    report.running_after_on = toggle().checked && (await invoke<{ running: boolean }>("share_status")).running;
    report.url = url();
    report.addresses = (el("share-address") as HTMLSelectElement).options.length;
    report.address_choice_shown = el("share-address-field").offsetParent !== null;
    // The one code a device scans is the pairing code; the share shows none.
    report.plain_qr_gone = document.getElementById("share-qr") === null;
    report.firewall_hint = text("share-firewall");
    const middle = (id: string) => {
      const box = el(id).getBoundingClientRect();
      return box.top + box.height / 2;
    };
    report.switch_beside_label = Math.abs(middle("share-on") - middle("share-on-label")) < 4;
    report.port_locked = (el("share-port") as HTMLInputElement).disabled;
    const base = String(report.url);
    const catalog = JSON.parse(await get(`${base}catalog.json`)) as { regions: unknown[] };
    report.catalog_regions = catalog.regions.length;
    const routes = JSON.parse(await get(`${base}routes.json`)) as unknown[];
    report.routes = routes.length;
    report.layout_problems = layoutProblems();
    if (shot) png = await elementPng("view-connections");
    clickElement(toggle());
    await until("share off", () => !toggle().checked && el("share-details").hidden && !toggle().disabled);
    report.running_after_off = (await invoke<{ running: boolean }>("share_status")).running;
    report.fetch_after_off_failed = await get(`${base}catalog.json`).then(
      () => false,
      () => true,
    );
    report.message = text("message");
    report.ok =
      report.running_after_on === true &&
      Number(report.catalog_regions) >= 1 &&
      report.plain_qr_gone === true &&
      report.fetch_after_off_failed === true;
  } catch (e) {
    report.ok = false;
    report.error = String(e);
    report.message = text("message");
  }
  if (shot) {
    api.log("info", JSON.stringify(report));
    await api.snapshotSave(png);
  } else {
    await api.probeReport(report);
  }
}

/** The port the self-tests share on. */
const TEST_SHARE_PORT = "38765";

/**
 * Opens a section through the rail and, for a subpage, the row of its
 * overview, as a user does; "Konto" needs an account.
 */
export async function openSection(section: Section): Promise<void> {
  const area = parentOf(section);
  await openView(area);
  if (section === area) return;
  const row =
    section === "creative-new"
      ? "books-new"
      : section === "creative-calendar-new"
        ? "calendars-new"
        : section === "creative-review-new"
          ? "reviews-new"
          : area === "maps"
            ? `maps-row-${section.slice("maps-".length)}`
            : `settings-${section}`;
  clickElement(document.getElementById(row) as HTMLElement);
  await until(`section ${section}`, () => !(document.getElementById(`view-${section}`) as HTMLElement).hidden);
}

/** Opens a page of "Einstellungen" through the rail and its row, as a user does; "Konto" needs an account. */
export async function openSettingsPage(page: Exclude<SettingsPage, "account">): Promise<void> {
  await openSection(page);
}

/** The row `key` of the list `listId`. */
export const listItem = (listId: string, key: string) =>
  document.querySelector<HTMLElement>(`#${listId} > li[data-id="${CSS.escape(key)}"]`);

/** Selects the row `key` of the list `listId` with a click, unless it is selected already. */
export async function selectRow(listId: string, key: string): Promise<void> {
  const row = () => listItem(listId, key);
  await until(`row ${key.replace(/[^a-z0-9 ]/gi, " ")}`, () => row() !== null);
  if (row()!.hasAttribute("data-selected")) return;
  clickElement(row()!.querySelector<HTMLElement>(".zg-list-head")!);
  await until("row selected", () => row()?.hasAttribute("data-selected") === true);
}

/** Goes back from an open tour to the list with "‹", as a user does; nothing if the list is shown. */
export async function backToList(): Promise<void> {
  const list = document.getElementById("tours") as HTMLElement;
  if (!list.hidden) return;
  clickElement(document.getElementById("track-back") as HTMLElement);
  await until("tour list", () => !list.hidden);
}

/** Opens a tour with a click on its row; an open tour is left with "‹" first. */
export async function openTour(id: string): Promise<void> {
  await backToList();
  const row = () => listItem("track-list", id);
  await until("row of the tour", () => row() !== null);
  clickElement(row()!.querySelector<HTMLElement>(".zg-list-title")!);
  await until("tour open", () => !(document.getElementById("track-detail") as HTMLElement).hidden);
}

/** "Löschen" in the menu "⋯" of the open tour, both clicked at once. */
export function deleteInMenu(): void {
  const more = document.getElementById("track-more") as HTMLElement;
  if (more.getAttribute("aria-expanded") !== "true") clickElement(more);
  const item = document.querySelector<HTMLElement>('.zg-menu [role="menuitem"][data-action="delete"]');
  if (!item) throw new Error("no delete in the menu of the tour");
  clickElement(item);
}

const barShown = () => {
  const bar = document.getElementById("action-bar") as HTMLElement;
  return bar.hidden ? null : bar;
};
const menuShown = () => document.querySelector<HTMLElement>(".zg-menu");

/** The main action of the bar, without opening anything; `null`: none or no bar. */
export const barPrimary = () => barShown()?.querySelector(".zg-action-bar-buttons .primary")?.textContent ?? null;

/** Clicks the action `id` in the bar, or opens "⋯" and clicks it there. */
export async function barAction(id: string): Promise<void> {
  const bar = barShown();
  if (!bar) throw new Error("no action bar");
  const button = bar.querySelector<HTMLElement>(`.zg-action-bar-buttons [data-action="${id}"]`);
  if (button) {
    clickElement(button);
    return;
  }
  if (!menuShown()) clickElement(document.getElementById("action-more") as HTMLElement);
  await until("menu", () => menuShown() !== null);
  const item = menuShown()!.querySelector<HTMLElement>(`[role="menuitem"][data-action="${id}"]`);
  if (!item) throw new Error(`no action ${id}`);
  clickElement(item);
}

/** What the bar shows; the entries of "⋯" are read by opening it, unless it is open. `null`: no bar. */
export function barState(): {
  title: string;
  primary: string | null;
  actions: string[];
  menu: string[];
  note: string | null;
  error: string | null;
} | null {
  const bar = barShown();
  if (!bar) return null;
  const shownText = (selector: string) => {
    const el = bar.querySelector<HTMLElement>(selector);
    return el && !el.hidden ? (el.textContent ?? "") : null;
  };
  const buttons = [...bar.querySelectorAll<HTMLElement>(".zg-action-bar-buttons button[data-action]")];
  const more = document.getElementById("action-more") as HTMLElement;
  let menu: string[] = [];
  if (bar.contains(more)) {
    const wasOpen = menuShown() !== null;
    if (!wasOpen) clickElement(more);
    menu = [...(menuShown()?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? [])].map((b) => b.textContent ?? "");
    if (!wasOpen) clickElement(more);
  }
  return {
    title: shownText(".zg-action-bar-title") ?? "",
    primary: buttons.find((b) => b.classList.contains("primary"))?.textContent ?? null,
    actions: buttons.filter((b) => !b.classList.contains("primary")).map((b) => b.textContent ?? ""),
    menu,
    note: shownText(".zg-action-bar-note"),
    error: shownText(".zg-action-bar-error"),
  };
}

/** The mark of the row `key` of the list `listId`; `null`: none. */
export const rowMark = (listId: string, key: string) =>
  listItem(listId, key)?.querySelector(".zg-list-mark")?.textContent ?? null;

/** Buttons in the row `key` of the list `listId` ("Abbrechen" while something runs). */
export const rowButtons = (listId: string, key: string) =>
  [...(listItem(listId, key)?.querySelectorAll<HTMLButtonElement>("button") ?? [])];

/** Opens "Einstellungen → Verbindungen" through the rail and the row, as a user does. */
export async function openConnections(): Promise<void> {
  await openSettingsPage("connections");
  // Not the usual port: a Base that runs beside the test may share on it.
  if (!(document.getElementById("share-on") as HTMLInputElement).checked) {
    (document.getElementById("share-port") as HTMLInputElement).value = TEST_SHARE_PORT;
  }
}

/** What each subpage of "Einstellungen" holds; every control there keeps its id. */
const SETTINGS_PAGE_IDS: Record<string, string[]> = {
  connections: [
    "publish-status", "publish-address", "publish-key", "publish-check", "account-first-login", "account-first-invite",
    "share-state", "pair-open", "share-on", "share-autostart", "share-port", "share-none", "share-address", "share-url",
    "share-url-copy", "share-firewall", "share-firewall-copy", "device-list",
  ],
  account: [
    "account-notice", "account-line", "account-sync", "account-devices", "account-add-device", "account-device-code",
    "account-change-password", "account-remove", "account-password-form", "account-panel-message", "account-lock",
  ],
  speech: ["speech-status", "speech-help", "whisper-download", "whisper-cancel", "whisper-progress", "whisper-language"],
  "creative-models": [
    "book-models-address", "book-models-check", "book-models-judge", "book-models-writer", "book-models-status", "creative-days-open",
  ],
  folders: ["folders-failed", "folders-add", "folders-list", "folders-live"],
  people: ["people-forget"],
  advanced: [
    "activity", "rec-start", "rec-pause", "rec-resume", "rec-stop", "rec-phase", "live-stats", "loc-replay", "loc-speed",
    "loc-gpsd", "loc-stop", "follow", "loc-status",
  ],
  about: ["about-attribution"],
};

/**
 * "Einstellungen" is only rows: "Konto", "Verbindungen", "Körperdaten" (no
 * account is open), "Spracherkennung", "Kreativ", "Fotoordner", "Personen", "Erweitert" and "Über ZeroGrid", each
 * opening its own page; "Verbindungen"
 * holds the server and the share, each on a card, and "Gerät verbinden"
 * switches the share on by itself and says what its code is for. No address
 * goes into the report.
 */
async function connectionsSelfTest(): Promise<void> {
  const el = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
  const inside = (id: string, view: string) => el(view)?.contains(el(id)) ?? false;
  const report: Record<string, unknown> = {};
  try {
    await openView("settings");
    const rows = [...document.querySelectorAll<HTMLElement>("#view-settings .zg-row .zg-row-title")];
    report.rows = rows.map((row) => row.textContent);
    report.only_rows = el("view-settings").querySelector(":is(input, select, section):not(#messages-full-images)") === null;
    report.rows_first_in_view = el("view-settings").firstElementChild === el("settings-overview");
    report.account_row = text("settings-account-value");
    report.advanced_value = text("settings-advanced-value");

    // Each new row opens its page alone, under its title, and "‹ Einstellungen" leads back.
    const subpages: Record<string, unknown> = {};
    for (const page of ["body", "speech", "creative-models", "folders", "people", "advanced", "about"] as const) {
      clickElement(el(`settings-${page}`));
      await until(`section ${page}`, () => !el(`view-${page}`).hidden);
      const shown = [...document.querySelectorAll<HTMLElement>("#sidebar > .view:not([hidden])")].map((view) => view.id);
      const back = el(`view-${page}`).querySelector<HTMLElement>("[data-back]")!;
      const result = {
        alone: JSON.stringify(shown) === JSON.stringify([`view-${page}`]),
        title: text("view-title") === t(`title.${page}`),
        back_text: back.textContent === "‹ Einstellungen",
        layout: layoutProblems().length === 0,
        back: false,
      };
      clickElement(back);
      await until("back in settings", () => !el("view-settings").hidden && Boolean(el(`view-${page}`).hidden));
      result.back = true;
      subpages[page] = result;
    }
    report.subpages = subpages;
    report.moved = Object.fromEntries(
      Object.entries(SETTINGS_PAGE_IDS).map(([page, ids]) => [page, ids.filter((id) => !inside(id, `view-${page}`))]),
    );

    // Nobody is signed in: "Konto" leads to the server, which offers to sign in.
    clickElement(el("settings-account"));
    await until("a section", () => Boolean(el("view-settings").hidden));
    report.account_row_opens = !el("view-connections").hidden && Boolean(el("view-account").hidden);
    clickElement(el("connections-back"));
    await until("back in settings", () => !el("view-settings").hidden);

    clickElement(el("settings-connections"));
    await until("section connections", () => !el("view-connections").hidden);
    report.title = text("view-title");
    report.settings_pressed = el("rail-settings").getAttribute("aria-pressed");
    const cards = [...document.querySelectorAll<HTMLElement>("#view-connections .zg-card")];
    report.cards = cards.map((card) => [
      card.querySelector(".zg-card-title")?.textContent,
      card.querySelector(".zg-card-text")?.textContent,
    ]);
    report.plain_qr_gone = document.getElementById("share-qr") === null;
    report.stayed = inside("region-list", "view-maps-regions") && inside("publish-server-only", "view-maps-regions");

    // "Gerät verbinden" is there with the share off, and switches it on itself.
    const toggle = el<HTMLInputElement>("share-on");
    await until("share controls", () => !toggle.disabled);
    report.share_off_before = !toggle.checked;
    report.share_state_off = [text("share-state"), el("share-state").dataset.state];
    report.pair_button_while_off = el("pair-open").offsetParent !== null;
    report.pair_button_text = text("pair-open");
    report.pair_hint = el("pair-open-hint").offsetParent !== null ? text("pair-open-hint") : null;
    const dialog = el<HTMLDialogElement>("pair-dialog");
    el<HTMLInputElement>("share-port").value = TEST_SHARE_PORT;
    const before = text("message");
    clickElement(el("pair-open"));
    await until("share on or told why not", () => (toggle.checked && !toggle.disabled) || text("message") !== before, 15_000);
    const reachable = toggle.checked && !el("share-details").hidden;
    report.reachable = reachable;
    if (reachable) {
      await until("pair dialog", () => dialog.open && dialog.querySelector("#pair-qr svg") !== null);
      report.dialog_opened = true;
      report.steps = text("pair-steps");
      // Shown in the open dialog: what the code is for, and where the other one is.
      const seen = (id: string) => (el(id).getClientRects().length > 0 ? text(id) : null);
      report.pair_purpose = seen("pair-purpose");
      report.pair_other = seen("pair-other");
      report.pair_title = text("pair-title");
      report.share_state_on = [text("share-state"), el("share-state").dataset.state];
      clickElement(el("pair-close"));
      await until("dialog closed", () => !dialog.open);
    } else {
      // No address in the home network: the hint instead of a code.
      report.dialog_opened = dialog.open;
      report.message = text("message");
    }
    report.overview_line = text("settings-connections-value");
    report.layout_problems = layoutProblems();

    clickElement(el("connections-back"));
    await until("back in settings", () => !el("view-settings").hidden && Boolean(el("view-connections").hidden));
    clickElement(el("settings-connections"));
    await until("section connections", () => !el("view-connections").hidden);

    if (toggle.checked) clickElement(toggle);
    await until("share off", () => !toggle.checked && !toggle.disabled);

    report.ok =
      JSON.stringify(report.rows) ===
        JSON.stringify(["Konto", "Verbindungen", "Körperdaten", "Spracherkennung", "Kreativ", "Fotoordner", "Personen", "Erweitert", "Über ZeroGrid"]) &&
      report.only_rows === true &&
      report.rows_first_in_view === true &&
      report.advanced_value === "GPS-Wiedergabe, Aufzeichnung" &&
      Object.values(subpages).every((page) => Object.values(page as object).every((value) => value === true)) &&
      Object.values(report.moved as Record<string, string[]>).every((missing) => missing.length === 0) &&
      report.pair_hint === "im Heimnetz, ohne Server" &&
      report.account_row === "Nicht angemeldet" &&
      report.account_row_opens === true &&
      report.title === "Verbindungen" &&
      report.settings_pressed === "true" &&
      JSON.stringify(report.cards) ===
        JSON.stringify([
          ["Server", "Gleicht Touren ab und stellt Karten für unterwegs bereit."],
          ["Geräte im Heimnetz", "Trail und Sky laden Karten und Routen von hier und senden Touren."],
        ]) &&
      report.plain_qr_gone === true &&
      report.stayed === true &&
      report.share_off_before === true &&
      JSON.stringify(report.share_state_off) === JSON.stringify(["○ Freigabe aus", "off"]) &&
      report.pair_button_while_off === true &&
      report.pair_button_text === "Gerät verbinden" &&
      (reachable
        ? report.dialog_opened === true &&
          (report.share_state_on as string[])[1] === "on" &&
          report.pair_title === "Gerät verbinden · Heimnetz" &&
          report.pair_purpose ===
            "Dieser Code verbindet Trail oder Sky mit dieser Base im selben WLAN: Karten und Routen laden, Touren und Flüge herschicken – ohne Server." &&
          report.pair_other === "Für das Konto unterwegs: Einstellungen → Konto → „Gerät hinzufügen“."
        : report.dialog_opened === false && report.message === t("share.no_address")) &&
      (report.layout_problems as string[]).length === 0;
  } catch (e) {
    report.ok = false;
    report.error = String(e);
    report.message = text("message");
  }
  await api.probeReport(report);
}

/**
 * Publishes the region `mini` to the server at `target.address` with real
 * clicks: connect in "Verbindungen", then select its row in "Meine Karten" and
 * use the bar: publish, update after a newer version, remove, a wrong key and
 * a closed port; at last publish it again, delete it here and remove it from
 * "Nur auf dem Server". Neither address nor key, nor any message that could
 * hold them, goes into the report.
 */
async function publishSelfTest(
  regions: RegionsPanel,
  panel: PublishPanel,
  target: { address: string; key: string },
  shot: boolean,
): Promise<void> {
  const el = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
  const ID = "mini";
  const LIST = "region-list";
  const steps: Record<string, unknown> = {};
  const report: Record<string, unknown> = { steps };
  const run = async (name: string, check: () => Promise<unknown>) => {
    try {
      steps[name] = await check();
    } catch (e) {
      steps[name] = errorCode(e);
    }
  };
  const row = () => listItem(LIST, ID);
  const mark = () => rowMark(LIST, ID);
  /** The marks in the order they were seen, each once in a row. */
  const marks: string[] = [];
  const noteMark = () => {
    const now = mark();
    // While it uploads the row shows its progress instead of a mark.
    if (now !== null && marks[marks.length - 1] !== now) marks.push(now);
  };
  const bar = () => document.getElementById("action-bar") as HTMLElement;
  const barButton = (id: string) => bar().querySelector<HTMLButtonElement>(`.zg-action-bar-buttons [data-action="${id}"]`);
  const status = () => text("publish-status");
  /** Types like a person: into the focused field. */
  const typeInto = (input: HTMLInputElement, value: string) => {
    input.focus();
    input.select();
    document.execCommand(value === "" ? "delete" : "insertText", false, value);
  };
  /** Back on "Meine Karten" with `mini` selected. */
  const select = async () => {
    await openSection("maps-regions");
    await selectRow(LIST, ID);
  };
  const connect = async (address: string, key: string, wanted: string) => {
    await openConnections();
    typeInto(el<HTMLInputElement>("publish-address"), address);
    typeInto(el<HTMLInputElement>("publish-key"), key);
    clickElement(el("publish-check"));
    const checked = () => !el<HTMLButtonElement>("publish-check").disabled && status().startsWith(wanted);
    await until("status after check", checked, 20_000);
    await select();
  };
  const markIs = (key: MessageKey, timeoutMs = 30_000) =>
    until(`mark ${key.slice("maps.mark.".length).replace(/_/g, " ")}`, () => mark() === t(key), timeoutMs);
  const base = /^https?:\/\//.test(target.address) ? target.address : `http://${target.address}`;
  const catalog = async () => {
    const url = `${base.replace(/\/?$/, "/")}catalog.json`;
    const listed = JSON.parse(await invoke<string>("selftest_fetch", { url })) as {
      regions: { id: string; version: string }[];
    };
    return listed.regions.find((region) => region.id === ID) ?? null;
  };
  /**
   * Watches row and bar from a click until the mark says "auf dem Server": the
   * row must never go back to the mark before the upload with its action usable.
   */
  const stale: string[] = [];
  const watchRow = (before: MessageKey, action: string) => {
    const look = () => {
      noteMark();
      const button = barButton(action);
      if (mark() === t(before) && button !== null && !button.disabled) stale.push(action);
    };
    const observer = new MutationObserver(look);
    for (const target of [el(LIST), bar()]) {
      observer.observe(target, { subtree: true, childList: true, characterData: true, attributes: true });
    }
    return () => observer.disconnect();
  };
  const asked: string[] = [];
  const answer = (question: string) => {
    asked.push(question);
    return true;
  };
  panel.autoConfirm = answer;
  regions.autoConfirm = answer;
  let png: number[] = [];
  try {
    await openSection("maps-regions");
    await until("region mini", () => row() !== null);
    await until("server overview", () => panel.loaded());
    await selectRow(LIST, ID);
    await run("nothing_without_address", async () => {
      const state = barState();
      return mark() === null && status() === t("connections.off") && !JSON.stringify(state).includes(t("publish.publish"));
    });

    await run("connected", async () => {
      await connect(target.address, target.key, t("publish.connected"));
      const key = el<HTMLInputElement>("publish-key");
      const hidden = key.value === "" && key.placeholder === t("publish.key_saved");
      noteMark();
      return hidden && mark() === t("maps.mark.only_here") && barButton("publish") !== null;
    });

    await run("published", async () => {
      const stopWatching = watchRow("maps.mark.only_here", "publish");
      await barAction("publish");
      // Before the core answers, the region waits, says so in the bar and cannot be deleted.
      const waiting = barState();
      report.note_while_waiting = waiting;
      const cancelInRow = rowButtons(LIST, ID).map((b) => b.textContent);
      const fine =
        waiting?.note === t("publish.waiting") &&
        !waiting.menu.includes(t("maps.delete")) &&
        JSON.stringify(cancelInRow) === JSON.stringify([t("maps.cancel")]);
      await markIs("maps.mark.on_server");
      stopWatching();
      const after = barState();
      return (
        fine &&
        (after?.menu.includes(t("maps.delete")) ?? false) &&
        (after?.menu.includes(t("publish.remove")) ?? false) &&
        after?.error === null &&
        rowButtons(LIST, ID).length === 0
      );
    });

    await run("catalog_lists_mini", async () => (await catalog()) !== null);

    let bumped = "";
    await run("server_older", async () => {
      bumped = await invoke<string>("selftest_publish_bump");
      await regions.refresh();
      await markIs("maps.mark.server_older");
      noteMark();
      return barButton("publish_update")?.textContent === t("publish.update");
    });

    await run("layout", async () => {
      report.layout_problems = layoutProblems();
      return (report.layout_problems as string[]).length === 0;
    });
    if (shot) png = await elementPng("view-maps-regions");

    await run("updated", async () => {
      const stopWatching = watchRow("maps.mark.server_older", "publish_update");
      await barAction("publish_update");
      await markIs("maps.mark.on_server");
      stopWatching();
      return (await catalog())?.version === bumped;
    });

    await run("no_stale_action_after_done", async () => stale.length === 0 || stale.join(" "));

    await run("removed", async () => {
      await barAction("unpublish");
      await markIs("maps.mark.only_here");
      noteMark();
      const name = row()!.querySelector(".zg-list-title")?.textContent ?? "";
      return (
        asked.length === 1 &&
        asked[0] === t("publish.remove_confirm", { name }) &&
        (await catalog()) === null &&
        barButton("publish") !== null
      );
    });
    report.marks = marks;

    const blocked = (wanted: string) => {
      const button = barButton("publish");
      return button !== null && button.disabled && button.title === wanted;
    };
    await run("wrong_key", async () => {
      const wanted = t("publish.problem.wrong_key");
      await connect(target.address, "not-the-key", wanted);
      return status() === wanted && blocked(wanted) && el<HTMLInputElement>("publish-key").value === "";
    });

    await run("unreachable", async () => {
      const wanted = t("publish.problem.unreachable");
      // Port 1 of this machine: nothing listens there.
      await connect("127.0.0.1:1", "", wanted);
      return status() === wanted && blocked(wanted);
    });

    await run("server_only", async () => {
      await connect(target.address, target.key, t("publish.connected"));
      await barAction("publish");
      await markIs("maps.mark.on_server");
      const before = asked.length;
      const name = row()!.querySelector(".zg-list-title")?.textContent ?? "";
      await barAction("delete");
      await until("deleted here", () => row() === null);
      const deleteAsked = asked[before] === t("maps.delete.confirm", { name });
      await until("listed as server only", () => !el("publish-server-only").hidden);
      const barGone = barState() === null;
      await selectRow("publish-server-only-list", ID);
      const offered = barState();
      await barAction("unpublish");
      await until("gone from the server", () => el("publish-server-only").hidden === true);
      report.server_only_bar = offered;
      return (
        deleteAsked &&
        barGone &&
        JSON.stringify(offered?.actions) === JSON.stringify([t("publish.remove")]) &&
        asked[before + 1] === t("publish.remove_confirm", { name }) &&
        barState() === null &&
        (await catalog()) === null
      );
    });
    const wantedMarks = ["only_here", "on_server", "server_older", "on_server", "only_here"].map((key) =>
      t(`maps.mark.${key}` as MessageKey),
    );
    report.marks_ok = JSON.stringify(marks) === JSON.stringify(wantedMarks);
    report.ok = Object.values(steps).every((value) => value === true) && report.marks_ok === true;
  } catch (e) {
    report.ok = false;
    report.error = errorCode(e);
  }
  panel.autoConfirm = null;
  regions.autoConfirm = null;
  if (shot) {
    api.log("info", JSON.stringify(report));
    await api.snapshotSave(png);
  } else {
    await api.probeReport(report);
  }
}

/**
 * What may go into a self-test report about a failure: the code of a command
 * error, or the fixed name of a step that timed out. Never a message, which can
 * hold folders, addresses or what the page shows.
 */
export function errorCode(e: unknown): string {
  const code = (e as { code?: unknown } | null)?.code;
  if (typeof code === "string" && /^[a-z_]+$/.test(code)) return code;
  const message = e instanceof Error ? e.message : "";
  return /^timed out waiting for [a-z0-9 ]+$/.test(message) ? message : "unexpected";
}

/** What the transfer self-test looks at besides the dialog. */
interface TransferTools {
  pairing: PairingPanel;
  tours: ToursPanel;
  notes: NotesTab;
  view: MapView;
  /** The tour package the "phone" takes in. */
  zip: string;
}

/** Where the transfer self-test keeps what it knows while the page is loaded again. */
const TRANSFER_KEY = "zerogrid.selftest.transfer";
/** The name of the "phone": shown as text, never as markup. */
const PHONE_NAME = "<b>x</b>";
/** Names of the tours the "phone" makes: quotes, markup and `$&` are text. */
const PHONE_TOURS = ['Zwei „Gipfel“ <i>$&</i>', 'Drei <b>Seen</b> $1 "x"', "Vier '$&' & mehr"];

/** What the first part of the transfer self-test hands to the one after the page was loaded again. */
interface TransferStage {
  report: Record<string, unknown>;
  /** The ids of the tours the "phone" made. */
  tours: string[];
  /** The questions shown before: their ids and texts. */
  questions: { id: string; text: string }[];
}

type ReceivedEvent = Extract<TransferEvent, { kind: "received" }>;
type FailedEvent = Extract<TransferEvent, { kind: "failed" }>;

const byId = (id: string) => document.getElementById(id) as HTMLElement;
const trackIds = () => [...document.querySelectorAll<HTMLElement>("#track-list li[data-id]")].map((li) => li.dataset.id!);
/** The questions on the page, not those whose answer was stored. */
const questionItems = () => [...document.querySelectorAll<HTMLElement>("#transfer-questions li")].filter((li) => !li.hidden);
const questionText = (item: Element) => item.querySelector(".text")?.textContent ?? "";
const questionButtons = (item: Element) => [...item.querySelectorAll<HTMLButtonElement>("button")];
/** The text of the message line without its button. */
const messageLabel = () => byId("message").querySelector("span")?.textContent ?? byId("message").textContent ?? "";
const showButton = () => byId("message").querySelector("button");
const photoCount = () => document.querySelectorAll("#filmstrip button[data-id]").length;
const receivedText = (name: string, device: string) => `Tour „${name}“ von „${device}“ empfangen`;
const updatedText = (name: string, device: string) => `Tour „${name}“ von „${device}“ aktualisiert`;
const changedText = (name: string, device: string) =>
  `„${name}“ von ${device}: Der Track hat sich in Trail geändert. Track aus Trail übernehmen? Fotos und Notizen bleiben.`;
const deletedText = (name: string, device: string) =>
  `„${name}“ von ${device}: Diese Tour wurde in Base gelöscht. Neu anlegen?`;
/** The name "Sky" pairs with, as Sky gives it. */
const SKY_NAME = "Test <i>x</i> (Sky)";
/** When a flight began, as the messages about it say. */
const flightDate = (ms: number) => `${day(ms)}, ${clock(ms)}`;
const flightReceivedText = (ms: number, device: string) => `Flug vom ${flightDate(ms)} von „${device}“ empfangen`;
const flightDeletedText = (ms: number, device: string) =>
  `Der Flug vom ${flightDate(ms)} von „${device}“ wurde in Base gelöscht. Neu anlegen?`;

/** The code of the error the "phone" met, or null if it worked. */
const phoneCall = (command: string, args: Record<string, unknown> = {}) =>
  invoke(command, args).then(
    () => null,
    (e: unknown) => errorCode(e),
  );

/** The "phone" sends all its tours; a failure ends the test. */
async function phoneResend(): Promise<void> {
  const sent = await invoke<{ tours: number; error: string | null }>("selftest_phone_resend");
  if (sent.error !== null) throw Object.assign(new Error("the phone could not send"), { code: "phone_send_failed" });
}

/** What the events say about received and failed tours. */
async function watchTransfer(): Promise<{ received: ReceivedEvent[]; failed: FailedEvent[] }> {
  const seen = { received: [] as ReceivedEvent[], failed: [] as FailedEvent[] };
  await events.onTransfer((event) => {
    if (event.kind === "received") seen.received.push(event);
    else if (event.kind === "failed") seen.failed.push(event);
  });
  return seen;
}

/** What the user would see change: section, selection, ticks, map, open photo and place in the list. */
function pageState(view: MapView, tours: ToursPanel): string {
  const center = view.map.getCenter();
  return JSON.stringify({
    section: VIEWS.find((name) => !byId(`view-${name}`).hidden),
    selected: tours.selected()?.record.id ?? null,
    ticked: [...document.querySelectorAll<HTMLInputElement>("#track-list li[data-id] input:checked")]
      .filter((input) => !input.disabled)
      .map((input) => input.closest("li")!.dataset.id),
    map: [center.lng, center.lat, view.map.getZoom(), view.map.getBearing(), view.map.getPitch()],
    photo: byId("photo-viewer").hidden ? null : byId("photo-image").getAttribute("src"),
    scroll: byId("track-list").scrollTop,
  });
}

/**
 * Pairs a second app (the "phone") with Base through the real dialog and
 * controls, lets it send tours, and checks what Base shows of what it
 * receives: list, message, questions. It looks at the page, not at the pairing
 * key: the phone gets the code on the Rust side. Around a restart it runs in
 * two parts, see OUTDOOR_SELFTEST_TRANSFER_PHASE in docs/ENTWICKELN.md.
 */
async function transferSelfTest(tools: TransferTools): Promise<void> {
  const phase = await invoke<string | null>("selftest_transfer_phase");
  const kept = sessionStorage.getItem(TRANSFER_KEY);
  if (kept !== null) {
    sessionStorage.removeItem(TRANSFER_KEY);
    return transferSecond(tools, JSON.parse(kept) as TransferStage);
  }
  if (phase === "prepare") return transferPrepare(tools);
  if (phase === "verify") return transferVerify(tools);
  return transferFirst(tools);
}

/** Switches the share on and pairs the "phone" through the dialog. */
async function pairThePhone(): Promise<void> {
  const toggle = byId("share-on") as HTMLInputElement;
  await openConnections();
  await until("share controls", () => !toggle.disabled);
  clickElement(toggle);
  await until("share url shown", () => !byId("share-details").hidden, 15_000);
  const dialog = byId("pair-dialog") as HTMLDialogElement;
  clickElement(byId("pair-open"));
  await until("pair dialog", () => dialog.open && dialog.querySelector("#pair-qr svg") !== null);
  const error = await phoneCall("selftest_phone_pair", { name: PHONE_NAME });
  if (error !== null) throw Object.assign(new Error("pairing failed"), { code: "phone_pair_failed" });
  await until("paired", () => !byId("pair-done").hidden, 15_000);
  clickElement(byId("pair-close"));
  await until("dialog closed", () => !dialog.open);
}

/** Switches the share off again. */
async function shareOff(): Promise<void> {
  const toggle = byId("share-on") as HTMLInputElement;
  await openConnections();
  if (toggle.checked) clickElement(toggle);
  await until("share off", () => !toggle.checked && byId("share-details").hidden && !toggle.disabled);
}

/** The tour the "phone" has not sent yet is sent, deleted in Base and sent again: Base asks. */
async function transferPrepare(tools: TransferTools): Promise<void> {
  const report: Record<string, unknown> = {};
  try {
    const used =
      (await api.tracksList()).length > 0 ||
      (await api.transferDevices()).length > 0 ||
      (await api.transferQuestions()).length > 0;
    if (used) throw Object.assign(new Error("test data"), { code: "folder_has_test_data" });
    await pairThePhone();
    const seen = await watchTransfer();
    const first = await invoke<{ error: string | null }>("selftest_phone_send", { zip: tools.zip });
    if (first.error !== null) throw Object.assign(new Error("send"), { code: "phone_send_failed" });
    await until("first tour", () => seen.received.length >= 1);
    const [changed] = seen.received;
    // A changed track, and a tour that is deleted in Base: two questions.
    await invoke("selftest_phone_track", { tour: changed!.track_id });
    const [other] = await invoke<string[]>("selftest_phone_new_tours", { names: [PHONE_TOURS[0]] });
    await phoneResend();
    await until("second tour", () => seen.received.length >= 2);
    await api.trackDelete(other!);
    await tools.tours.refresh();
    await phoneResend();
    await until("two questions", () => questionItems().length === 2, 20_000);
    const questions = await api.transferQuestions();
    report.questions_prepared =
      questions.length === 2 &&
      questions.map((question) => question.kind).sort().join() === "changed,deleted" &&
      questions.every((question) => question.device === PHONE_NAME);
    await shareOff();
    report.ok = report.questions_prepared === true;
  } catch (e) {
    report.ok = false;
    report.error = errorCode(e);
  }
  await api.probeReport(report);
}

/** After a real restart of Base: the questions of `transferPrepare` are still there, on the page too. */
async function transferVerify(tools: TransferTools): Promise<void> {
  const report: Record<string, unknown> = {};
  try {
    if ((await api.transferDevices()).length === 0) {
      throw Object.assign(new Error("no test data"), { code: "folder_has_no_test_data" });
    }
    const questions = await api.transferQuestions();
    await openView("tours");
    await until("questions shown", () => questionItems().length === questions.length, 20_000);
    const shown = questionItems();
    const expected = questions.map((question) =>
      (question.kind === "changed" ? changedText : deletedText)(question.name ?? "", question.device),
    );
    report.questions_after_restart =
      questions.length === 2 &&
      questions.map((question) => question.kind).sort().join() === "changed,deleted" &&
      questions.every((question) => question.name !== null && question.device === PHONE_NAME) &&
      // In the order of the core, which is the order of the page.
      shown.map(questionText).join("\n") === expected.join("\n") &&
      shown.every(
        (item) =>
          item.getClientRects().length > 0 &&
          questionButtons(item).length === 2 &&
          questionButtons(item).every((b) => !b.disabled),
      ) &&
      document.querySelector("dialog[open]") === null &&
      tools.tours.selected() === null;
    report.ok = report.questions_after_restart === true;
  } catch (e) {
    report.ok = false;
    report.error = errorCode(e);
  }
  await api.probeReport(report);
}

/** The first part of the whole self-test: pairing, receiving and the questions, up to the new page. */
async function transferFirst(tools: TransferTools): Promise<void> {
  const { pairing, tours, view, notes, zip } = tools;
  const el = byId;
  const text = (id: string) => el(id).textContent ?? "";
  const toggle = () => el("share-on") as HTMLInputElement;
  const dialog = () => el("pair-dialog") as HTMLDialogElement;
  const qrShown = () => dialog().querySelector("#pair-qr svg") !== null;
  const rows = () => [...document.querySelectorAll<HTMLElement>("#device-list li")];
  const shareUrlShown = () => !el("share-details").hidden;
  const phone = phoneCall;
  const report: Record<string, unknown> = {};
  const asked: string[] = [];
  pairing.autoConfirm = (question) => {
    asked.push(question);
    return true;
  };
  const name = PHONE_NAME;
  const closeCalls = { count: 0 };
  const closeCode = api.transferPairClose;
  const countCloses: typeof api.transferPairClose = (id) => {
    closeCalls.count++;
    return closeCode(id);
  };
  const realSetText = api.mediaSetText;
  const realDetail = api.trackDetail;
  const realAnswer = api.transferAnswer;
  const realSetTours = view.setTours.bind(view);
  try {
    await openConnections();
    await until("share controls", () => !toggle().disabled);
    // "Gerät verbinden" is there with the share off: it would switch it on.
    report.pairing_offered_while_off = el("pair-open").offsetParent !== null;
    clickElement(toggle());
    await until("share url shown", shareUrlShown, 15_000);

    // The switch for the start with Base only stores the setting.
    const autostart = el("share-autostart") as HTMLInputElement;
    const stored = async () => api.shareStatus();
    const first = await stored();
    clickElement(autostart);
    for (let i = 0; i < 40 && (await stored()).autostart === first.autostart; i++) await sleep(50);
    const second = await stored();
    clickElement(autostart);
    await sleep(300);
    const third = await stored();
    report.autostart_saved =
      second.autostart === !first.autostart &&
      third.autostart === first.autostart &&
      second.running === first.running &&
      third.running === first.running &&
      autostart.checked === first.autostart;

    // A code of an earlier page load is closed when the page starts, also if the
    // subscription to the events fails. The code is made behind the page's back
    // (as a page that was loaded before would have), then `start()` runs as on
    // a load. This is no real reload and cannot tell how late `start()` is
    // called in `main.ts`.
    await api.transferPairStart();
    const subscribe = events.onTransfer;
    events.onTransfer = () => Promise.reject(new Error("subscription failed"));
    try {
      await pairing.start();
    } catch {
      // Starting may fail; the code must be closed all the same.
    }
    events.onTransfer = subscribe;
    const reloadError = await phone("selftest_phone_pair", { name: "old code" });
    report.reload_error = reloadError;
    report.old_code_closed_on_load =
      reloadError !== null && reloadError !== "transfer_unreachable" && (await api.transferDevices()).length === 0;

    // A code that was closed is no good any more.
    // As with the keyboard: the button has the focus, which the dialog gives back.
    el("pair-open").focus();
    clickElement(el("pair-open"));
    await until("pair dialog", () => dialog().open && qrShown());
    const titleId = dialog().getAttribute("aria-labelledby") ?? "";
    report.pair_dialog =
      text(titleId) === t("pair.title") &&
      text("pair-steps") === t("pair.steps") &&
      text("pair-warning") === t("pair.warning") &&
      // The key is not on the page as text, only in the picture.
      !/[0-9a-f]{32}/i.test(dialog().textContent ?? "") &&
      el("pair-expired").hidden &&
      el("pair-done").hidden &&
      el("pair-open").textContent === t("pair.open");
    // "Code kopieren" only with OUTDOOR_PAIR_CODE_COPY=1.
    report.copy_button_as_asked = (el("pair-copy").hidden !== true) === (await invoke<boolean>("selftest_pair_copy"));
    clickElement(el("pair-close"));
    await until("dialog closed", () => !dialog().open);
    report.focus_back = document.activeElement === el("pair-open");
    report.qr_gone_after_close = !qrShown();
    const closedError = await phone("selftest_phone_pair", { name: "closed" });
    report.closed_code_error = closedError;
    report.code_gone_after_close =
      closedError !== null && closedError !== "transfer_unreachable" && (await api.transferDevices()).length === 0;

    // The page notices the end of a code by itself, and keeps the dialog.
    api.transferPairClose = countCloses;
    pairing.now = () => Date.now() + 11 * 60_000;
    clickElement(el("pair-open"));
    await until("expired hint", () => !el("pair-expired").hidden);
    report.expired_hint =
      text("pair-expired-text") === t("pair.expired") &&
      text("pair-renew") === t("pair.renew") &&
      dialog().open &&
      !qrShown() &&
      closeCalls.count === 0;
    pairing.now = Date.now;
    clickElement(el("pair-renew"));
    await until("new code", () => qrShown() && el("pair-expired").hidden === true);
    report.expired_renewed = true;
    api.transferPairClose = closeCode;

    // A phone pairs: the dialog shows its name instead of the code.
    const pairError = await phone("selftest_phone_pair", { name });
    report.pair_error = pairError;
    await until("paired", () => !el("pair-done").hidden, 15_000);
    report.paired_name =
      pairError === null &&
      text("pair-done-text") === t("pair.done", { name }) &&
      el("pair-done-text").querySelector("b") === null &&
      !qrShown();
    clickElement(el("pair-close"));
    await until("dialog closed", () => !dialog().open);
    await until("device listed", () => rows().length === 1);
    const row = rows()[0]!;
    report.device_listed =
      text("devices-title") === t("devices.title") &&
      row.querySelector(".name")?.textContent === name &&
      (row.querySelector(".meta")?.textContent ?? "").startsWith(t("devices.paired", { date: "" }).trim()) &&
      (row.querySelector(".meta")?.textContent ?? "").includes(t("devices.never"));
    report.names_are_text = row.querySelector("b") === null && row.textContent?.includes(name) === true;
    report.layout_problems = layoutProblems();

    // It sends a tour while "Karten" is shown and nothing is selected; the list shows when.
    const seen = await watchTransfer();
    const kept = pageState(view, tours);
    const sent = await invoke<{ tours: number; error: string | null }>("selftest_phone_send", { zip });
    report.sent = sent;
    await until("last sent shown", () => (rows()[0]?.textContent ?? "").includes(t("devices.sent", { date: "" }).trim()));
    report.last_sent_shown = !(rows()[0]?.textContent ?? "").includes(t("devices.never"));

    // --- a tour is received -------------------------------------------------
    await until("first tour received", () => seen.received.length >= 1 && showButton() !== null);
    const one = seen.received[0]!;
    const tour1 = one.track_id;
    const name1 = one.name ?? "";
    await until("first message", () => messageLabel() === receivedText(name1, name));
    const item1 = document.querySelector<HTMLElement>(`#track-list li[data-id="${tour1}"]`);
    report.received_listed =
      one.is_new &&
      name1 !== "" &&
      trackIds().join() === tour1 &&
      item1?.querySelector(".zg-list-title")?.textContent === name1 &&
      messageLabel() === `Tour „${name1}“ von „${name}“ empfangen` &&
      showButton()?.textContent === "Anzeigen" &&
      el("message").querySelector("b") === null &&
      pageState(view, tours) === kept;
    let selectionKept = pageState(view, tours) === kept;

    // "Anzeigen" opens the tour from "Karten".
    clickElement(showButton()!);
    await until("tour shown", () => tours.selected()?.record.id === tour1 && !el("view-tours").hidden);
    await until("filmstrip", () => photoCount() >= 1);
    await idle(view);
    const fromMaps =
      el("view-maps").hidden &&
      listItem("track-list", tour1)?.hasAttribute("data-selected") === true &&
      !el("track-detail").hidden &&
      !showButton()?.disabled;

    // A second tour, ticked, then the first one is selected with a photo open.
    const [tour2] = await invoke<string[]>("selftest_phone_new_tours", { names: [PHONE_TOURS[0]] });
    await phoneResend();
    await until("second tour received", () => seen.received.length >= 2 && trackIds().includes(tour2!));
    // Ticked in the list, then the first one is opened again.
    await backToList();
    const tick = document.querySelector<HTMLInputElement>(`#track-list li[data-id="${tour2}"] input`)!;
    clickElement(tick);
    await openTour(tour1);
    await until("second tour on the map", () => view.tourCount() === 2);
    await until("filmstrip again", () => photoCount() >= 1);
    clickElement(document.querySelector<HTMLElement>("#filmstrip button[data-id]")!);
    await until("photo open", () => !el("photo-viewer").hidden);
    await idle(view);

    // --- a note is being written in the tour that is received ------------------
    // The text is being saved when the tour arrives; more is typed while it is loaded.
    const saves: string[] = [];
    const saveGate = gate();
    let failSaves = false;
    api.mediaSetText = async (id, text) => {
      saves.push(text);
      await saveGate.opened;
      if (failSaves) throw { code: "storage", message: "refused by the self-test" };
      return realSetText(id, text);
    };
    const loadGate = gate();
    let holdLoads = false;
    let held = 0;
    api.trackDetail = async (id) => {
      const detail = await realDetail(id);
      if (holdLoads) {
        held++;
        await loadGate.opened;
      }
      return detail;
    };
    clickElement(el("tab-button-notes"));
    clickElement(document.querySelector<HTMLElement>('#note-list li[data-kind="text"]')!);
    await until("note open", () => !el("note-editor").hidden);
    const area = el("note-text") as HTMLTextAreaElement;
    const typed = `${area.value} – Zusatz`;
    area.focus();
    area.value = typed;
    area.setSelectionRange(2, 6);
    area.dispatchEvent(new Event("input", { bubbles: true }));
    await until("save under way", () => saves.length === 1, 5000);
    const before = pageState(view, tours);
    const photosBefore = photoCount();
    holdLoads = true;
    await invoke("selftest_phone_photos", { tour: tour1, found: 1, lost: 0 });
    await phoneResend();
    await until("load under way", () => held >= 1);
    holdLoads = false;
    const more = typed.slice(0, 6) + "B" + typed.slice(6);
    area.setRangeText("B", 6, 6, "end");
    area.dispatchEvent(new Event("input", { bubbles: true }));
    loadGate.open();
    await until("new photo shown", () => photoCount() === photosBefore + 1);
    await until("update shown", () => messageLabel() === updatedText(name1, name));
    await idle(view);
    const kept4 = {
      text: area.value === more,
      cursor: area.selectionStart === 7 && area.selectionEnd === 7,
      focus: document.activeElement === area,
    };
    selectionKept = selectionKept && pageState(view, tours) === before;
    saveGate.open();
    // Without the second text (it was lost) this ends the wait and the report says so.
    await until("saves done", () => saves.length >= 2, 10_000).catch(() => undefined);
    const flushed = await notes.flush(5000);
    const note = (await api.trackDetail(tour1)).media.find((m) => m.record.kind === "text");
    report.note_untouched =
      kept4.text &&
      kept4.cursor &&
      kept4.focus &&
      area.value === more &&
      saves.every((text) => text === typed || text === more) &&
      flushed === "saved" &&
      note?.record.text === more &&
      photoCount() === photosBefore + 1;
    api.trackDetail = realDetail;

    // A name that is being typed (the field has the focus, nothing is committed yet) stays when tours arrive.
    const nameField = el("track-name") as HTMLInputElement;
    nameField.focus();
    nameField.select();
    document.execCommand("insertText", false, "Getippt");
    const typedName1 = nameField.value;

    // Photos that Base cannot take over are counted.
    await invoke("selftest_phone_photos", { tour: tour1, found: 1, lost: 1 });
    await phoneResend();
    await until("one missing", () => messageLabel().endsWith(t("incoming.missing.one")));
    const singular = seen.received.at(-1)!;
    const singularText = messageLabel();
    await invoke("selftest_phone_photos", { tour: tour1, found: 1, lost: 2 });
    await phoneResend();
    await until("three missing", () => messageLabel().endsWith("3 Fotos oder Notizen konnten nicht übernommen werden"));
    const plural = seen.received.at(-1)!;
    report.missing_shown =
      singular.missing === 1 &&
      singularText === `${updatedText(name1, name)} · 1 Foto oder Notiz konnte nicht übernommen werden` &&
      plural.missing === 3 &&
      messageLabel() === `${updatedText(name1, name)} · 3 Fotos oder Notizen konnten nicht übernommen werden`;
    report.name_untouched =
      typedName1 === "Getippt" && nameField.value === typedName1 && document.activeElement === nameField;
    // Leaving the field commits it (the next steps do not depend on the name).
    nameField.blur();
    await idle(view);
    selectionKept = selectionKept && pageState(view, tours) === before;

    // Two tours at once: both are listed, the message names the one that came last. One has a photo.
    const [tour3, tour4] = await invoke<string[]>("selftest_phone_new_tours", { names: [PHONE_TOURS[1], PHONE_TOURS[2]] });
    await invoke("selftest_phone_photos", { tour: tour4, found: 1, lost: 0 });
    const receivedBefore = seen.received.length;
    await phoneResend();
    await until("two tours received", () => seen.received.length >= receivedBefore + 2);
    const last = seen.received.at(-1)!;
    const lastName = last.track_id === tour3 ? PHONE_TOURS[1]! : PHONE_TOURS[2]!;
    await until("message of the last", () => messageLabel() === receivedText(lastName, name));
    report.two_receives_at_once =
      trackIds().includes(tour3!) &&
      trackIds().includes(tour4!) &&
      [tour3, tour4].every((id) => seen.received.some((e) => e.track_id === id && e.is_new)) &&
      showButton() !== null &&
      el("message").querySelector("b") === null &&
      el("message").querySelector("i") === null;

    // "Anzeigen" saves an open note first. If that fails, nothing changes and it says so.
    area.setRangeText("Z", 0, 0, "end");
    area.dispatchEvent(new Event("input", { bubbles: true }));
    failSaves = true;
    const beforeShow = pageState(view, tours);
    clickElement(showButton()!);
    await until("refused", () => messageLabel() === t("incoming.unsaved"));
    await idle(view);
    const refused = pageState(view, tours) === beforeShow && showButton() === null && tours.selected()?.record.id === tour1;
    failSaves = false;
    // The next update of the tour brings the button again; now the note is saved first.
    await invoke("selftest_phone_photos", { tour: last.track_id, found: 1, lost: 0 });
    await phoneResend();
    await until("update message", () => showButton() !== null && messageLabel().startsWith("Tour „"));
    clickElement(showButton()!);
    await until("tour shown from tours", () => tours.selected()?.record.id === last.track_id);
    const saved = (await api.trackDetail(tour1)).media.find((m) => m.record.kind === "text");
    // The other tour was open: the new one takes its place.
    report.show_opens_tour =
      fromMaps &&
      refused &&
      saved?.record.text === `Z${more}` &&
      el("view-maps").hidden &&
      !el("view-tours").hidden &&
      !el("track-detail").hidden &&
      el("tours").hidden;
    await idle(view);

    // --- questions ---------------------------------------------------------------
    // The track of the ticked tour is changed: a question, which does not take the focus.
    api.mediaSetText = realSetText;
    const name2 = PHONE_TOURS[0]!;
    const answers: string[] = [];
    api.transferAnswer = (id, yes) => {
      answers.push(`${id}:${yes}`);
      return realAnswer(id, yes);
    };
    const drawn: { id: string }[][] = [];
    view.setTours = (lines) => {
      drawn.push(lines.map(({ id }) => ({ id })));
      realSetTours(lines);
    };
    const field = el("track-name") as HTMLInputElement;
    field.focus();
    const typedName = `${field.value} neu`;
    field.value = typedName;
    await invoke("selftest_phone_track", { tour: tour2 });
    await phoneResend();
    await until("question", () => questionItems().length === 1, 20_000);
    const [asking] = questionItems();
    const [yes, no] = questionButtons(asking!);
    report.questions_shown_without_dialog =
      questionText(asking!) === changedText(name2, name) &&
      yes?.textContent === "Ja" &&
      no?.textContent === "Nein" &&
      !yes!.disabled &&
      !no!.disabled &&
      asking!.getClientRects().length > 0 &&
      (el("transfer-questions").compareDocumentPosition(el("track-list")) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0 &&
      document.querySelector("dialog[open]") === null &&
      document.activeElement === field &&
      field.value === typedName &&
      asking!.querySelector("b") === null;
    // The tour stays open, and the question is in sight above it.
    report.question_visible_with_open_tour =
      (asking!.getClientRects().length > 0 &&
        !el("track-detail").hidden &&
        tours.selected() !== null &&
        (asking!.compareDocumentPosition(el("track-detail")) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0) ||
      "question not in sight";
    // "Ja", clicked twice: one answer, both buttons disabled at once.
    const detailCalls: string[] = [];
    api.trackDetail = async (id) => {
      detailCalls.push(id);
      return realDetail(id);
    };
    const receivedAt = seen.received.length;
    const drawnAt = drawn.length;
    clickElement(yes!);
    const disabledAtOnce = yes!.disabled && no!.disabled;
    clickElement(yes!);
    await until("answered", () => seen.received.length > receivedAt);
    await until("updated message", () => messageLabel() === updatedText(name2, name));
    const replaced = seen.received.at(-1)!;
    // The tour is only ticked: its line is drawn again from a new load, and no other tour is loaded.
    const ticked =
      replaced.track_id === tour2 &&
      !replaced.is_new &&
      replaced.added === 0 &&
      detailCalls.includes(tour2!) &&
      detailCalls.every((id) => id === tour2) &&
      drawn.slice(drawnAt).some((lines) => lines.some(({ id }) => id === tour2));
    api.trackDetail = realDetail;
    const yesAnswered = answers.length === 1 && disabledAtOnce && questionItems().length === 0;
    selectionKept = selectionKept && ticked && field.value === typedName;
    await idle(view);

    // --- what was loaded or read before must not win over what is newer -------------------
    const tickOf = (id: string) => document.querySelector<HTMLInputElement>(`#track-list li[data-id="${id}"] input`)!;
    const nameInList = (id: string) => listItem("track-list", id)?.querySelector(".zg-list-title")?.textContent ?? null;
    const selectInList = async (id: string) => {
      await openTour(id);
      await until("tour selected", () => tours.selected()?.record.id === id);
    };
    /** Types like a person: into the focused field, so that leaving it fires `change`. */
    const typeInto = (input: HTMLInputElement | HTMLTextAreaElement, value: string) => {
      input.focus();
      input.select();
      document.execCommand(value === "" ? "delete" : "insertText", false, value);
    };
    const injected = { code: "storage", message: "refused by the self-test" };
    // Every read of a tour can be held back, made to fail, or let through, as a script.
    let detailMode: "pass" | "hold" | "fail" = "pass";
    let detailGate = gate();
    let detailHeld = 0;
    api.trackDetail = async (id) => {
      const mode = detailMode;
      detailMode = "pass";
      if (mode === "fail") throw injected;
      const detail = await realDetail(id);
      if (mode === "hold") {
        detailHeld++;
        await detailGate.opened;
      }
      return detail;
    };
    const holdNextDetail = () => {
      detailGate = gate();
      detailMode = "hold";
      return detailHeld;
    };
    // The same for the list: how many reads run at once, and how many were made.
    let listScript: ("pass" | "hold" | "fail")[] = [];
    let listGate = gate();
    let listHeld = 0;
    let listCalls = 0;
    let listActive = 0;
    let listMostActive = 0;
    const realList = api.toursOverview;
    api.toursOverview = async () => {
      const mode = listScript.shift() ?? "pass";
      listCalls++;
      listActive++;
      listMostActive = Math.max(listMostActive, listActive);
      try {
        if (mode === "fail") throw injected;
        const list = await realList();
        if (mode === "hold") {
          listHeld++;
          await listGate.opened;
        }
        return list;
      } finally {
        listActive--;
      }
    };
    // And for renames: the names asked for, in the order they came.
    let renameScript: ("pass" | "hold" | "failhold")[] = [];
    let renameGate = gate();
    const renameCalls: string[] = [];
    let renameDone = 0;
    const realRename = api.trackRename;
    api.trackRename = async (id, newName) => {
      const mode = renameScript.shift() ?? "pass";
      renameCalls.push(newName);
      try {
        if (mode !== "pass") await (renameGates.shift() ?? renameGate).opened;
        if (mode === "failhold") throw injected;
        return await realRename(id, newName);
      } finally {
        renameDone++;
      }
    };
    const renamesDone = () => until("renames done", () => renameDone === renameCalls.length, 8000).then(() => sleep(0));
    // One gate for each call that is held, in the order of the calls.
    let renameGates: ReturnType<typeof gate>[] = [];
    const holdRenames = (...modes: ("hold" | "failhold" | "pass")[]) => {
      renameGates = modes.filter((mode) => mode !== "pass").map(() => gate());
      renameGate = renameGates[0] ?? gate();
      renameScript = modes;
      return renameCalls.length;
    };
    const dbName = async (id: string) => (await realList()).tracks.find((r) => r.id === id)?.name ?? null;
    let lastShown: { record: { id: string }; media: unknown[] }[] = [];
    tours.onShown((details) => {
      lastShown = details;
    });
    const realReceived = tours.received.bind(tours);
    const receivedRuns: Promise<void>[] = [];
    tours.received = (id) => {
      const run = realReceived(id);
      receivedRuns.push(run);
      return run;
    };
    /** Waits until the page has dealt with the last receive. */
    const receivedDone = async () => {
      await until("receive started", () => receivedRuns.length > 0);
      await receivedRuns.at(-1)!.catch(() => undefined);
    };
    /** The "phone" makes a tour and sends it; its message with "Anzeigen" is shown. */
    const messageFor = async (newName: string) => {
      const [id] = await invoke<string[]>("selftest_phone_new_tours", { names: [newName] });
      await phoneResend();
      await until("message with button", () => showButton() !== null && messageLabel() === receivedText(newName, name));
      return id!;
    };
    const nameBox = el("track-name") as HTMLInputElement;
    const ok = (run: Promise<unknown>) => run.then(() => "ok", () => "error");

    // I1: the name is committed while the tour is being loaded: the load must not bring the old name back.
    await selectInList(tour1);
    const photosThen = photoCount();
    const heldThen = holdNextDetail();
    await invoke("selftest_phone_photos", { tour: tour1, found: 1, lost: 0 });
    await phoneResend();
    await until("old load held", () => detailHeld > heldThen);
    typeInto(nameBox, "Neuer Name");
    nameBox.blur();
    await untilCore("renamed", async () => (await dbName(tour1)) === "Neuer Name");
    await until("renamed in the list", () => nameInList(tour1) === "Neuer Name");
    detailGate.open();
    await receivedDone();
    await until("new photo shown", () => photoCount() === photosThen + 1);
    report.name_kept_over_load =
      nameBox.value === "Neuer Name" &&
      tours.selected()?.record.name === "Neuer Name" &&
      nameInList(tour1) === "Neuer Name" &&
      (await dbName(tour1)) === "Neuer Name";

    // The list is read one at a time: calls during a running read share the one read that follows.
    listScript = ["hold"];
    listGate = gate();
    let listCallsThen = listCalls;
    let listHeldThen = listHeld;
    listMostActive = 0;
    const firstRead = tours.refresh();
    await until("read held", () => listHeld > listHeldThen);
    const receivesThen = receivedRuns.length;
    const [fifth] = await invoke<string[]>("selftest_phone_new_tours", { names: ["Fünf"] });
    await phoneResend();
    await until("fifth arrived", () => receivedRuns.length > receivesThen);
    const queued = [tours.refresh(), tours.refresh()];
    let timerFired = false;
    window.setTimeout(() => {
      timerFired = true;
    }, 20);
    await until("timer fires while a read runs", () => timerFired, 3000).catch(() => undefined);
    const whileHeld = { calls: listCalls - listCallsThen, active: listActive };
    listGate.open();
    const together = await Promise.all([firstRead, ...queued].map(ok));
    await until("fifth listed", () => trackIds().includes(fifth!), 5000).catch(() => undefined);
    report.list_reads_one_at_a_time =
      timerFired &&
      whileHeld.calls === 1 &&
      whileHeld.active === 1 &&
      listCalls - listCallsThen === 2 &&
      listMostActive === 1 &&
      together.every((one) => one === "ok") &&
      trackIds().includes(fifth!);

    // A read that fails while more calls wait: they all return, with the error, and the next read works.
    listScript = ["hold", "fail"];
    listGate = gate();
    listHeldThen = listHeld;
    listMostActive = 0;
    const early = tours.refresh();
    await until("read held again", () => listHeld > listHeldThen);
    const late = [tours.refresh(), tours.refresh()];
    listGate.open();
    const outcomes = await Promise.all([early, ...late].map(ok));
    const later = await ok(tours.refresh());
    report.list_failure_reaches_callers = outcomes.join() === "ok,error,error" && later === "ok" && listMostActive === 1;

    // A local change (a rename) while a read runs, and then the reads fail: the list keeps the change.
    // The old name typed again is really sent (the list does not decide that).
    const oldName = "Neuer Name";
    listScript = ["hold", "fail", "fail"];
    listGate = gate();
    listHeldThen = listHeld;
    listCallsThen = listCalls;
    const older = ok(tours.refresh());
    await until("old read held", () => listHeld > listHeldThen);
    typeInto(nameBox, "Dritter Eins");
    nameBox.blur();
    await untilCore("renamed again", async () => (await dbName(tour1)) === "Dritter Eins", 4000).catch(() => undefined);
    await until("patched in the list", () => nameInList(tour1) === "Dritter Eins", 4000).catch(() => undefined);
    listGate.open();
    const olderOutcome = await older;
    await until("reads done", () => listCalls - listCallsThen >= 3 && listActive === 0, 5000).catch(() => undefined);
    const keptRename =
      olderOutcome === "error" &&
      nameInList(tour1) === "Dritter Eins" &&
      tours.selected()?.record.name === "Dritter Eins";
    const sentThen = renameCalls.length;
    typeInto(nameBox, oldName);
    nameBox.blur();
    await untilCore("old name stored", async () => (await dbName(tour1)) === oldName, 4000).catch(() => undefined);
    report.local_changes_survive_failed_reads =
      keptRename && renameCalls.length === sentThen + 1 && renameCalls.at(-1) === oldName;

    // Renames of a tour run in the order they were asked for: A, then B, then A again, so A is stored.
    let callsThen = holdRenames("hold");
    typeInto(nameBox, "Beta");
    nameBox.blur();
    typeInto(nameBox, oldName);
    nameBox.blur();
    await until("first rename sent", () => renameCalls.length === callsThen + 1);
    const heldOnly = renameCalls.length === callsThen + 1;
    renameGate.open();
    await until("second rename sent", () => renameCalls.length === callsThen + 2);
    await untilCore("A stored", async () => (await dbName(tour1)) === oldName);
    const plainOrder =
      heldOnly && renameCalls.slice(callsThen).join() === `Beta,${oldName}` && nameBox.value === oldName;
    // The same while "Anzeigen" is clicked with both of them pending.
    const ninth = await messageFor("Neun");
    const button9 = showButton() ?? document.createElement("button");
    callsThen = holdRenames("hold");
    typeInto(nameBox, "Beta");
    nameBox.blur();
    typeInto(nameBox, oldName);
    button9.focus();
    clickElement(button9);
    await until("first sent", () => renameCalls.length === callsThen + 1);
    renameGate.open();
    await until("ninth shown", () => tours.selected()?.record.id === ninth, 8000).catch(() => undefined);
    report.names_in_order =
      plainOrder &&
      renameCalls.slice(callsThen).join() === `Beta,${oldName}` &&
      tours.selected()?.record.id === ninth &&
      (await dbName(tour1)) === oldName;
    await selectInList(tour1);

    // A rename that is pending, the user goes to another tour and back, the load still has the old name:
    // the field shows the new name, and "Anzeigen" sends nothing more.
    const tenth = await messageFor("Zehn");
    const button10 = showButton() ?? document.createElement("button");
    callsThen = holdRenames("hold");
    typeInto(nameBox, "Gamma");
    nameBox.blur();
    await until("gamma sent", () => renameCalls.length === callsThen + 1);
    // Not through the list: a click there clears the message, and with it the button.
    await tours.select(tour2!);
    await tours.select(tour1);
    const showsNew = nameBox.value === "Gamma";
    clickElement(button10);
    renameGate.open();
    await until("tenth shown", () => tours.selected()?.record.id === tenth, 8000).catch(() => undefined);
    report.rename_survives_switch =
      showsNew &&
      renameCalls.length === callsThen + 1 &&
      tours.selected()?.record.id === tenth &&
      (await dbName(tour1)) === "Gamma";
    await selectInList(tour1);

    // Failed renames: one with a newer one in the queue, one with text typed after it, one with nothing typed after it.
    callsThen = holdRenames("failhold", "pass");
    typeInto(nameBox, "F1");
    nameBox.blur();
    typeInto(nameBox, "F2");
    nameBox.blur();
    await until("f1 sent", () => renameCalls.length === callsThen + 1);
    renameGate.open();
    await until("f2 sent", () => renameCalls.length === callsThen + 2);
    await untilCore("F2 stored", async () => (await dbName(tour1)) === "F2");
    const newerRuns = renameCalls.slice(callsThen).join() === "F1,F2" && nameBox.value === "F2";
    callsThen = holdRenames("failhold");
    typeInto(nameBox, "G1");
    nameBox.blur();
    await until("g1 sent", () => renameCalls.length === callsThen + 1);
    typeInto(nameBox, "G2");
    renameGate.open();
    await renamesDone();
    const typedAfter = (await tours.commitName()) && (await dbName(tour1)) === "G2";
    callsThen = holdRenames("failhold");
    typeInto(nameBox, "H1");
    nameBox.blur();
    await until("h1 sent", () => renameCalls.length === callsThen + 1);
    renameGate.open();
    await renamesDone();
    // Nothing was typed after it: what is in the field counts as typed again, and is sent with the next commit.
    const sameAgain = (await tours.commitName()) && (await dbName(tour1)) === "H1" && renameCalls.at(-1) === "H1";
    report.failed_renames_handled = newerRuns && typedAfter && sameAgain;

    // I3: leaving the name field for "Anzeigen" must not take the button away; the typed name is saved first.
    const fifthShown = await messageFor("Elf");
    const button = showButton() ?? document.createElement("button");
    callsThen = holdRenames("hold");
    typeInto(nameBox, "Zweiter Name");
    button.focus();
    const kept1 = showButton() === button && button.isConnected;
    clickElement(button);
    await until("rename sent", () => renameCalls.length === callsThen + 1);
    await sleep(0);
    // The rename is not done: nothing is opened yet.
    const waits = tours.selected()?.record.id === tour1;
    renameGate.open();
    await until("eleventh shown", () => tours.selected()?.record.id === fifthShown, 8000).catch(() => undefined);
    report.show_survives_name_change =
      kept1 && waits && tours.selected()?.record.id === fifthShown && (await dbName(tour1)) === "Zweiter Name";
    await selectInList(tour1);
    // A name that cannot be saved: the error is shown, nothing is opened, the typed name stays.
    const twelfth = await messageFor("Zwölf");
    const button2 = showButton() ?? document.createElement("button");
    callsThen = holdRenames("failhold");
    typeInto(nameBox, "Dritter Name");
    button2.focus();
    clickElement(button2);
    await until("rename sent", () => renameCalls.length === callsThen + 1);
    renameGate.open();
    await renamesDone();
    report.show_after_failed_rename =
      tours.selected()?.record.id === tour1 &&
      nameBox.value === "Dritter Name" &&
      (await dbName(tour1)) === "Zweiter Name" &&
      twelfth !== tour1;
    await selectInList(tour2!);
    await selectInList(tour1);
    // A blank note: leaving it keeps its notice, which comes beside the button; the note itself keeps its text.
    const eighth = await messageFor("Acht");
    clickElement(el("tab-button-notes"));
    clickElement(document.querySelector<HTMLElement>('#note-list li[data-kind="text"]')!);
    await until("note open", () => !el("note-editor").hidden);
    const noteBefore = (await realDetail(tour1)).media.find((m) => m.record.kind === "text")!.record.text;
    const button3 = showButton() ?? document.createElement("button");
    typeInto(area, "");
    button3.focus();
    const kept3 = showButton() === button3 && button3.isConnected && el("message").textContent!.includes(t("notes.text_required"));
    clickElement(button3);
    await until("eighth shown", () => tours.selected()?.record.id === eighth, 8000).catch(() => undefined);
    const noteAfter = (await realDetail(tour1)).media.find((m) => m.record.kind === "text")!.record.text;
    report.show_survives_blank_note = kept3 && tours.selected()?.record.id === eighth && noteAfter === noteBefore;

    // "Anzeigen" and names: a name asked for while it waits, or typed while it waits, opens nothing.
    // B is pending, "Anzeigen" is clicked, C is committed, B succeeds: nothing opens while C is pending.
    await selectInList(tour1);
    const thirteenth = await messageFor("Dreizehn");
    const btn13 = showButton() ?? document.createElement("button");
    callsThen = holdRenames("hold", "hold");
    let [gateB, gateC] = renameGates;
    typeInto(nameBox, "BB");
    btn13.focus();
    clickElement(btn13);
    typeInto(nameBox, "CC");
    // The button is disabled while it runs, so the field is left by hand.
    nameBox.blur();
    await until("B sent", () => renameCalls.length === callsThen + 1);
    gateB!.open();
    await until("C sent", () => renameCalls.length === callsThen + 2);
    await until("button usable again", () => !btn13.disabled);
    const closedWhileC = tours.selected()?.record.id === tour1 && btn13.isConnected;
    gateC!.open();
    await renamesDone();
    clickElement(btn13);
    await until("thirteenth shown", () => tours.selected()?.record.id === thirteenth, 8000).catch(() => undefined);
    const cStored = tours.selected()?.record.id === thirteenth && (await dbName(tour1)) === "CC";
    // The same, C fails: the error is shown, C stays in the field as typed, nothing opens.
    await selectInList(tour1);
    const fourteenth = await messageFor("Vierzehn");
    const btn14 = showButton() ?? document.createElement("button");
    callsThen = holdRenames("hold", "failhold");
    [gateB, gateC] = renameGates;
    typeInto(nameBox, "DD");
    btn14.focus();
    clickElement(btn14);
    typeInto(nameBox, "EE");
    nameBox.blur();
    await until("DD sent", () => renameCalls.length === callsThen + 1);
    gateB!.open();
    await until("EE sent", () => renameCalls.length === callsThen + 2);
    gateC!.open();
    await renamesDone();
    const failedKept =
      tours.selected()?.record.id === tour1 &&
      el("message").classList.contains("error") &&
      nameBox.value === "EE" &&
      tours.selected()?.record.id !== fourteenth;
    // It counts as typed again: the next commit sends it.
    const resent = (await tours.commitName()) && (await dbName(tour1)) === "EE";
    report.show_waits_for_newer_names = closedWhileC && cStored && failedKept && resent;

    // C is typed during the rename wait: nothing opens, text, cursor and focus stay, the button works.
    await selectInList(tour1);
    const fifteenth = await messageFor("Fünfzehn");
    const btn15 = showButton() ?? document.createElement("button");
    callsThen = holdRenames("hold");
    typeInto(nameBox, "FF");
    btn15.focus();
    clickElement(btn15);
    await until("FF sent", () => renameCalls.length === callsThen + 1);
    typeInto(nameBox, "GG");
    nameBox.setSelectionRange(1, 1);
    renameGate.open();
    await until("button usable again", () => !btn15.disabled);
    const keptDuringRename =
      tours.selected()?.record.id === tour1 &&
      nameBox.value === "GG" &&
      document.activeElement === nameBox &&
      nameBox.selectionStart === 1 &&
      nameBox.selectionEnd === 1 &&
      btn15.isConnected;
    btn15.focus();
    clickElement(btn15);
    await until("fifteenth shown", () => tours.selected()?.record.id === fifteenth, 8000).catch(() => undefined);
    const typedStoredThen = tours.selected()?.record.id === fifteenth && (await dbName(tour1)) === "GG";
    // The same during the wait for the note: it is held, the name is typed, then the note is released.
    await selectInList(tour1);
    const sixteenth = await messageFor("Sechzehn");
    const btn16 = showButton() ?? document.createElement("button");
    clickElement(el("tab-button-notes"));
    clickElement(document.querySelector<HTMLElement>('#note-list li[data-kind="text"]')!);
    await until("note open", () => !el("note-editor").hidden);
    const holdSave = gate();
    api.mediaSetText = async (id, text) => {
      await holdSave.opened;
      return realSetText(id, text);
    };
    typeInto(area, "Notiz im Warten");
    btn16.focus();
    clickElement(btn16);
    typeInto(nameBox, "HH");
    nameBox.setSelectionRange(1, 1);
    holdSave.open();
    await until("button usable again", () => !btn16.disabled);
    const keptDuringNote =
      tours.selected()?.record.id === tour1 &&
      nameBox.value === "HH" &&
      document.activeElement === nameBox &&
      nameBox.selectionStart === 1 &&
      btn16.isConnected;
    btn16.focus();
    clickElement(btn16);
    await until("sixteenth shown", () => tours.selected()?.record.id === sixteenth, 8000).catch(() => undefined);
    report.show_keeps_typed_name =
      keptDuringRename &&
      typedStoredThen &&
      keptDuringNote &&
      tours.selected()?.record.id === sixteenth &&
      (await dbName(tour1)) === "HH";
    // Note text typed while the note is saved first is saved when the tour is left (guard: notes.ts does it).
    await selectInList(tour1);
    const seventeenth = await messageFor("Siebzehn");
    const btn17 = showButton() ?? document.createElement("button");
    clickElement(el("tab-button-notes"));
    clickElement(document.querySelector<HTMLElement>('#note-list li[data-kind="text"]')!);
    await until("note open", () => !el("note-editor").hidden);
    const holdNote = gate();
    api.mediaSetText = async (id, text) => {
      await holdNote.opened;
      return realSetText(id, text);
    };
    typeInto(area, "Erster Text");
    btn17.focus();
    clickElement(btn17);
    typeInto(area, "Zweiter Text im Warten");
    holdNote.open();
    await until("seventeenth shown", () => tours.selected()?.record.id === seventeenth, 8000).catch(() => undefined);
    await untilCore(
      "note stored",
      async () => (await realDetail(tour1)).media.find((m) => m.record.kind === "text")?.record.text === "Zweiter Text im Warten",
      5000,
    ).catch(() => undefined);
    report.note_typed_during_wait_saved =
      (await realDetail(tour1)).media.find((m) => m.record.kind === "text")?.record.text === "Zweiter Text im Warten";
    api.mediaSetText = realSetText;
    // An emptied name is not sent and does not block "Anzeigen".
    await selectInList(tour1);
    const eighteenth = await messageFor("Achtzehn");
    const btn18 = showButton() ?? document.createElement("button");
    const nameThen = await dbName(tour1);
    callsThen = renameCalls.length;
    typeInto(nameBox, "");
    btn18.focus();
    clickElement(btn18);
    await until("eighteenth shown", () => tours.selected()?.record.id === eighteenth, 8000).catch(() => undefined);
    report.show_with_emptied_name =
      tours.selected()?.record.id === eighteenth && renameCalls.length === callsThen && (await dbName(tour1)) === nameThen;
    await selectInList(tour1);

    // I4: a tour that was received while the user went elsewhere must not stay cached with old content.
    const mediaOf = async (id: string) => (await realDetail(id)).media.length;
    const shownRight = async (id: string) => {
      await until("tour on the map", () => lastShown.some((d) => d.record.id === id), 5000).catch(() => undefined);
      return lastShown.find((d) => d.record.id === id)?.media.length === (await mediaOf(id));
    };
    const away = async () => {
      // Back to the list, so that this one is only ticked, or not shown at all.
      await backToList();
    };
    const receiveWith = async (mode: "hold" | "fail"): Promise<void> => {
      await selectInList(tour1);
      const held0 = mode === "hold" ? holdNextDetail() : detailHeld;
      if (mode === "fail") detailMode = "fail";
      await invoke("selftest_phone_photos", { tour: tour1, found: 1, lost: 0 });
      await phoneResend();
      if (mode === "hold") await until("load held", () => detailHeld > held0);
      else await until("load failed", () => receivedRuns.length > 0 && el("message").classList.contains("error"));
    };
    // (a) deselected during the load, ticked afterwards
    await receiveWith("hold");
    await away();
    detailGate.open();
    await receivedDone();
    clickElement(tickOf(tour1));
    const a = await shownRight(tour1);
    clickElement(tickOf(tour1));
    // (b) deselected and ticked again while the load is running
    await receiveWith("hold");
    await away();
    clickElement(tickOf(tour1));
    detailGate.open();
    await receivedDone();
    const b = await shownRight(tour1);
    clickElement(tickOf(tour1));
    // (c) the load fails
    await receiveWith("fail");
    await receivedDone();
    await away();
    clickElement(tickOf(tour1));
    const c = await shownRight(tour1);
    clickElement(tickOf(tour1));
    report.abandoned_load_not_cached = a && b && c;
    await selectInList(tour1);
    api.trackDetail = realDetail;
    api.toursOverview = realList;
    api.trackRename = realRename;
    tours.received = realReceived;

    // A question replaced by a newer one is a new line with usable buttons.
    await invoke("selftest_phone_track", { tour: tour2 });
    await phoneResend();
    await until("second question", () => questionItems().length === 1, 20_000);
    const oldItem = questionItems()[0]!;
    const oldId = oldItem.dataset.id!;
    const hold = gate();
    api.transferAnswer = async () => {
      await hold.opened;
      throw { code: "storage", message: "gone" };
    };
    clickElement(questionButtons(oldItem)[0]!);
    const oldBusy = questionButtons(oldItem).every((button) => button.disabled);
    await invoke("selftest_phone_track", { tour: tour2 });
    await phoneResend();
    await until("replacing question", () => questionItems().some((item) => item.dataset.id !== oldId), 20_000);
    const newItem = questionItems().find((item) => item.dataset.id !== oldId)!;
    const replacedAt = questionItems().length === 1 && !oldItem.isConnected;
    hold.open();
    await until("old answer ended", () => !questionButtons(oldItem).some((button) => button.disabled) || !oldItem.isConnected);
    api.transferAnswer = (id, yes) => {
      answers.push(`${id}:${yes}`);
      return realAnswer(id, yes);
    };
    report.question_replaced =
      oldBusy &&
      replacedAt &&
      newItem.getClientRects().length > 0 &&
      questionButtons(newItem).length === 2 &&
      questionButtons(newItem).every((button) => !button.disabled) &&
      questionItems().length === 1 &&
      questionText(newItem) === changedText(name2, name);

    // Two tours are deleted in Base and sent again: two more questions, three in all.
    await api.trackDelete(tour3!);
    await api.trackDelete(tour4!);
    await tours.refresh();
    await phoneResend();
    await until("three questions", () => questionItems().length === 3, 20_000);
    const shown = questionItems().map((item) => ({ id: item.dataset.id!, text: questionText(item) }));
    // In the order the core lists them, which is not the order they came in.
    const wantedTexts = [
      changedText(name2, name),
      deletedText(PHONE_TOURS[1]!, name),
      deletedText(PHONE_TOURS[2]!, name),
    ];
    report.questions_texts_right = shown.map((one) => one.text).sort().join("\n") === wantedTexts.sort().join("\n");
    report.selection_kept = selectionKept;
    report.yes_answered_once = yesAnswered;
    api.transferAnswer = realAnswer;
    view.setTours = realSetTours;

    // The page is loaded again: the questions come back.
    const stage: TransferStage = { report, tours: [tour1, tour2!, tour3!, tour4!], questions: shown };
    sessionStorage.setItem(TRANSFER_KEY, JSON.stringify(stage));
    location.reload();
    return;
  } catch (e) {
    report.ok = false;
    // Only the code or the fixed name of the step: messages can hold paths and addresses.
    report.error = errorCode(e);
    // The log is for whoever runs the test, not part of the report.
    api.log("error", `transfer self-test: ${String(e)}`);
  }
  api.mediaSetText = realSetText;
  api.trackDetail = realDetail;
  api.transferAnswer = realAnswer;
  view.setTours = realSetTours;
  api.transferPairClose = closeCode;
  await api.probeReport(report);
}

type FlightReceivedEvent = Extract<TransferEvent, { kind: "flight_received" }>;

/**
 * "Sky" (Sky's sender in the folder `sky`) pairs through the dialog and sends
 * an invented flight: the message with "Anzeigen" opens it with its altitude
 * profile; another file of the same flight leads to the question whether it
 * is the same one. The flight is deleted and sent again: Base asks, "Nein" is
 * clicked. The share must be on; the result is in `report`.
 */
async function skyFlight(tours: ToursPanel, report: Record<string, unknown>): Promise<void> {
  const el = byId;
  const dialog = () => el("pair-dialog") as HTMLDialogElement;
  const flights: FlightReceivedEvent[] = [];
  await events.onTransfer((event) => {
    if (event.kind === "flight_received") flights.push(event);
  });
  const send = (copy: boolean) => invoke<{ status: string | null; error: string | null }>("selftest_sky_send", { copy });
  const flightIds = async () =>
    (await api.toursOverview()).flights.map((flight) => flight.id);

  await openConnections();
  clickElement(el("pair-open"));
  await until("pair dialog", () => dialog().open && dialog().querySelector("#pair-qr svg") !== null);
  if ((await phoneCall("selftest_sky_pair", { name: SKY_NAME })) !== null) {
    throw Object.assign(new Error("pairing failed"), { code: "sky_pair_failed" });
  }
  await until("paired", () => !el("pair-done").hidden, 15_000);
  clickElement(el("pair-close"));
  await until("dialog closed", () => !dialog().open);
  const skyListed = [...document.querySelectorAll("#device-list li .name")].some((name) => name.textContent === SKY_NAME);

  // --- the flight is received; "Anzeigen" opens it under "Flüge" -------------------
  const sent = await send(false);
  await until("flight received", () => flights.length >= 1 && showButton() !== null).catch(() => undefined);
  const first = flights[0];
  report.flight_received =
    skyListed &&
    sent.error === null &&
    sent.status === "sent" &&
    first !== undefined &&
    first.flight !== null &&
    first.device === SKY_NAME &&
    messageLabel() === flightReceivedText(first.start_ms, SKY_NAME) &&
    showButton()?.textContent === "Anzeigen" &&
    el("message").querySelector("i") === null &&
    (await flightIds()).includes(first.flight);
  if (report.flight_received !== true || first?.flight == null) {
    throw Object.assign(new Error("no flight"), { code: "flight_not_received" });
  }
  const flight = first.flight;
  const kind = el("tour-kind") as HTMLSelectElement;
  const profileShown = () => {
    const chart = el("flight-chart");
    return !el("flight-pane").hidden && chart.offsetParent !== null && chart.querySelector("svg") !== null;
  };
  clickElement(showButton()!);
  await until("flight shown", () => tours.selected()?.record.id === flight && profileShown()).catch(() => undefined);
  const openedRight =
    tours.selected()?.record.id === flight &&
    !el("view-tours").hidden &&
    kind.value === "flight" &&
    listItem("track-list", flight)?.hasAttribute("data-selected") === true &&
    !el("track-detail").hidden &&
    profileShown();

  // Another file of the same flight waits for "Derselbe Flug?": "Anzeigen" leads there.
  await openView("maps");
  const copy = await send(true);
  await until("copy received", () => flights.length >= 2 && showButton() !== null).catch(() => undefined);
  const waiting = flights[1];
  const recording = waiting?.recording ?? "";
  let waitingShown = false;
  if (waiting !== undefined && waiting.flight === null && copy.error === null) {
    const label = messageLabel();
    clickElement(showButton()!);
    const line = () => document.querySelector<HTMLElement>(`#flight-questions li[data-recording="${recording}"]`);
    await until("question shown", () => !el("view-tours").hidden && line() !== null && !el("flight-questions").hidden).catch(
      () => undefined,
    );
    const box = line()?.getBoundingClientRect();
    // The question is in sight, also while the flight before stays open.
    report.question_visible = (line()?.getClientRects().length ?? 0) > 0;
    waitingShown =
      report.question_visible === true &&
      label === flightReceivedText(waiting.start_ms, SKY_NAME) &&
      box !== undefined &&
      box.top >= 0 &&
      box.bottom <= window.innerHeight &&
      // Nothing here takes the focus.
      !line()!.contains(document.activeElement);
    if (waitingShown) {
      // "Nein, eigener Flug", after the pause in which no question takes a click.
      await sleep(800);
      clickElement(questionButtons(line()!)[1]!);
      await until("own flight", () => line() === null, 10_000).catch(() => undefined);
      waitingShown = line() === null && (await flightIds()).length === 2;
    }
  }
  report.flight_shown = openedRight && waitingShown;

  // --- deleted in Base and sent again: the question, "Nein" -----------------------
  await openView("tours");
  if (tours.selected()?.record.id !== flight) {
    await openTour(flight);
    await until("flight selected", () => tours.selected()?.record.id === flight);
  }
  tours.autoConfirm = () => true;
  deleteInMenu();
  await until("flight deleted", () => !trackIds().includes(flight));
  tours.autoConfirm = null;
  const before = await flightIds();
  const again = await send(false);
  await until("flight question", () => questionItems().length === 1, 20_000).catch(() => undefined);
  const [question] = questionItems();
  const asked = (await api.transferQuestions())[0];
  let answeredNo = false;
  if (question !== undefined && asked !== undefined) {
    const buttons = questionButtons(question);
    const textRight =
      asked.item === "flight" &&
      asked.kind === "deleted" &&
      asked.start_ms === first.start_ms &&
      questionText(question) === flightDeletedText(first.start_ms, SKY_NAME) &&
      buttons.map((button) => button.textContent).join() === "Neu anlegen,Nein" &&
      question.querySelector("i") === null;
    clickElement(buttons[1]!);
    await until("question answered", () => questionItems().length === 0).catch(() => undefined);
    answeredNo =
      textRight &&
      again.error === null &&
      questionItems().length === 0 &&
      (await api.transferQuestions()).length === 0 &&
      (await flightIds()).join() === before.join() &&
      !trackIds().includes(flight);
  }
  report.flight_question = answeredNo;
}

/** The second part: the page was loaded again; answers, the failing one, and the end of the pairing checks. */
async function transferSecond(tools: TransferTools, stage: TransferStage): Promise<void> {
  const { pairing, tours } = tools;
  const el = byId;
  const toggle = () => el("share-on") as HTMLInputElement;
  const dialog = () => el("pair-dialog") as HTMLDialogElement;
  const qrShown = () => dialog().querySelector("#pair-qr svg") !== null;
  const rows = () => [...document.querySelectorAll<HTMLElement>("#device-list li")];
  const shareUrlShown = () => !el("share-details").hidden;
  const { report } = stage;
  const name = PHONE_NAME;
  const asked: string[] = [];
  pairing.autoConfirm = (question) => {
    asked.push(question);
    return true;
  };
  const closeCode = api.transferPairClose;
  const realAnswer = api.transferAnswer;
  const answers: string[] = [];
  api.transferAnswer = (id, yes) => {
    answers.push(`${id}:${yes}`);
    return realAnswer(id, yes);
  };
  try {
    const seen = await watchTransfer();
    // --- after loading the page again ----------------------------------------------
    const find = (wanted: string) => stage.questions.find((one) => one.text === wanted)!;
    const changed = find(changedText(PHONE_TOURS[0]!, name));
    const deleted3 = find(deletedText(PHONE_TOURS[1]!, name));
    const deleted4 = find(deletedText(PHONE_TOURS[2]!, name));
    const there = questionItems();
    report.questions_after_reload =
      there.map((item) => item.dataset.id).join() === stage.questions.map((one) => one.id).join() &&
      there.map(questionText).join("\n") === stage.questions.map((one) => one.text).join("\n") &&
      there.every(
        (item) =>
          item.getClientRects().length > 0 &&
          questionButtons(item).length === 2 &&
          questionButtons(item).every((b) => !b.disabled),
      ) &&
      document.querySelector("dialog[open]") === null;
    const item = (id: string) => document.querySelector<HTMLElement>(`#transfer-questions li[data-id="${id}"]`);
    const answer = async (id: string, yes: boolean) => {
      const line = item(id)!;
      const [ja, nein] = questionButtons(line);
      const before = answers.length;
      clickElement(yes ? ja! : nein!);
      const disabled = ja!.disabled && nein!.disabled;
      clickElement(yes ? ja! : nein!);
      clickElement(yes ? nein! : ja!);
      await until("answer sent", () => answers.length > before);
      return disabled && answers.length === before + 1;
    };

    // "Nein" to the changed track and to the deleted tour: nothing is changed.
    const recordsBefore = (await api.tracksList()).length;
    const noChanged = await answer(changed.id, false);
    const noDeleted = await answer(deleted3.id, false);
    await until("two answered", () => questionItems().length === 1);
    const stillAsked = (await api.transferQuestions()).map((question) => question.upload_id);
    const declined = noChanged && noDeleted && stillAsked.join() === deleted4.id;
    const unchanged = (await api.tracksList()).length === recordsBefore;

    // "Ja" to the deleted tour fails: its photo cannot be stored. The question is there again.
    await invoke("selftest_media_readonly", { on: true });
    let again = false;
    try {
      const old = item(deleted4.id)!;
      const failedBefore = seen.failed.length;
      clickElement(questionButtons(old)[0]!);
      await until("failure", () => seen.failed.length > failedBefore, 20_000);
      await until("question again", () => {
        const line = item(deleted4.id);
        return line !== null && line !== old && !line.hidden;
      });
      const line = item(deleted4.id)!;
      again =
        messageLabel().startsWith(`Etwas von „${name}“ konnte nicht übernommen werden`) &&
        el("message").classList.contains("error") &&
        questionItems().length === 1 &&
        questionButtons(line).every((button) => !button.disabled) &&
        questionText(line) === deleted4.text;
    } finally {
      await invoke("selftest_media_readonly", { on: false });
    }
    report.failed_answer_shown_again = again;
    const yesDeleted = await answer(deleted4.id, true);
    await until("tour created again", () => seen.received.some((e) => e.is_new && e.track_id === stage.tours[3]) && trackIds().includes(stage.tours[3]!));
    await until("question gone", () => questionItems().length === 0);
    report.answers_work =
      declined &&
      unchanged &&
      yesDeleted &&
      stage.report.yes_answered_once === true &&
      trackIds().includes(stage.tours[3]!) &&
      !trackIds().includes(stage.tours[2]!) &&
      (await api.transferQuestions()).length === 0 &&
      el("transfer-questions").hidden;

    // A tour is deleted while a read of the list runs and the reads after it fail: it stays gone from the list.
    const realList = api.toursOverview;
    let script: ("hold" | "fail")[] = ["hold", "fail", "fail"];
    let listHeld = 0;
    const listGate = gate();
    api.toursOverview = async () => {
      const mode = script.shift();
      if (mode === "fail") throw { code: "storage", message: "refused by the self-test" };
      const list = await realList();
      if (mode === "hold") {
        listHeld++;
        await listGate.opened;
      }
      return list;
    };
    const t4 = stage.tours[3]!;
    await openTour(t4);
    await until("tour selected", () => tours.selected()?.record.id === t4);
    tours.autoConfirm = () => true;
    const older = tours.refresh().then(() => "ok", () => "error");
    await until("read held", () => listHeld > 0);
    deleteInMenu();
    await until("deleted in the list", () => !trackIds().includes(t4), 8000).catch(() => undefined);
    listGate.open();
    const olderOutcome = await older;
    await until("reads done", () => script.length === 0, 5000).catch(() => undefined);
    await sleep(0);
    tours.autoConfirm = null;
    api.toursOverview = realList;
    script = [];
    report.local_changes_survive_failed_reads =
      report.local_changes_survive_failed_reads === true &&
      olderOutcome === "error" &&
      !trackIds().includes(t4) &&
      tours.selected() === null &&
      !(await api.tracksList()).some((track) => track.id === t4);

    // --- the rest of the pairing --------------------------------------------------
    await openConnections();
    await until("device listed", () => rows().length === 1);
    // A device that was removed can send nothing any more.
    clickElement(rows()[0]!.querySelector("button") as HTMLElement);
    await until("device removed", () => rows().length === 0);
    report.remove_asked = asked.length === 1 && asked[0] === t("devices.remove.confirm", { name });
    report.devices_after_remove = (await api.transferDevices()).length;
    const again2 = await invoke<{ tours: number; error: string | null }>("selftest_phone_send", { zip: tools.zip }).catch(
      (e: unknown) => ({ tours: 0, error: errorCode(e) }),
    );
    report.removed_error = again2.error;
    report.device_removed_cannot_send =
      again2.error !== null && again2.error !== "transfer_unreachable" && report.devices_after_remove === 0;

    // The share goes off while a code is shown, and the page's request to close it is lost.
    clickElement(el("pair-open"));
    await until("pair dialog", () => dialog().open && qrShown());
    api.transferPairClose = () => Promise.resolve();
    clickElement(toggle());
    await until("share off", () => !toggle().checked && !shareUrlShown() && !toggle().disabled);
    api.transferPairClose = closeCode;
    report.qr_gone_after_share_off = !dialog().open && !qrShown();
    clickElement(toggle());
    await until("share url shown", shareUrlShown, 15_000);
    const offError = await phoneCall("selftest_phone_pair", { name: "after off" });
    report.off_code_error = offError;
    report.code_gone_after_share_off =
      report.qr_gone_after_share_off === true &&
      offError !== null &&
      offError !== "transfer_unreachable" &&
      (await api.transferDevices()).length === 0;

    // A flight from "Sky", which pairs while the share is on.
    await skyFlight(tours, report);

    // And off for good.
    await openConnections();
    clickElement(toggle());
    await until("share off", () => !toggle().checked && !shareUrlShown() && !toggle().disabled);
    report.running_after_off = (await invoke<{ running: boolean }>("share_status")).running;
    const sent = report.sent as { tours: number; error: string | null };
    report.ok =
      report.pairing_offered_while_off === true &&
      report.autostart_saved === true &&
      report.old_code_closed_on_load === true &&
      report.copy_button_as_asked === true &&
      report.pair_dialog === true &&
      report.focus_back === true &&
      report.qr_gone_after_close === true &&
      report.code_gone_after_close === true &&
      report.expired_hint === true &&
      report.paired_name === true &&
      report.device_listed === true &&
      report.names_are_text === true &&
      (report.layout_problems as string[]).length === 0 &&
      sent.error === null &&
      sent.tours === 1 &&
      report.last_sent_shown === true &&
      report.remove_asked === true &&
      report.device_removed_cannot_send === true &&
      report.code_gone_after_share_off === true &&
      report.running_after_off === false &&
      report.received_listed === true &&
      report.selection_kept === true &&
      report.name_untouched === true &&
      report.show_opens_tour === true &&
      report.name_kept_over_load === true &&
      report.list_reads_one_at_a_time === true &&
      report.list_failure_reaches_callers === true &&
      report.local_changes_survive_failed_reads === true &&
      report.names_in_order === true &&
      report.rename_survives_switch === true &&
      report.failed_renames_handled === true &&
      report.show_survives_name_change === true &&
      report.show_waits_for_newer_names === true &&
      report.show_keeps_typed_name === true &&
      report.note_typed_during_wait_saved === true &&
      report.show_with_emptied_name === true &&
      report.show_after_failed_rename === true &&
      report.show_survives_blank_note === true &&
      report.abandoned_load_not_cached === true &&
      report.note_untouched === true &&
      report.questions_shown_without_dialog === true &&
      report.question_visible_with_open_tour === true &&
      report.questions_texts_right === true &&
      report.questions_after_reload === true &&
      report.answers_work === true &&
      report.failed_answer_shown_again === true &&
      report.question_replaced === true &&
      report.missing_shown === true &&
      report.two_receives_at_once === true &&
      report.flight_received === true &&
      report.flight_shown === true &&
      report.flight_question === true;
  } catch (e) {
    report.ok = false;
    report.error = errorCode(e);
  }
  await invoke("selftest_media_readonly", { on: false }).catch(() => undefined);
  api.transferAnswer = realAnswer;
  api.transferPairClose = closeCode;
  await api.probeReport(report);
}


/**
 * Saves a picture of the map once everything in view is drawn (OUTDOOR_SNAPSHOT).
 * With the style `window:<what>` it is a picture of the whole window instead,
 * after opening `what` with real clicks (see `showForSnapshot`).
 */
async function snapshot(
  view: MapView,
  tours: ToursPanel,
  target: [number, number, number] | null,
  style: string | null,
): Promise<void> {
  const map = view.map;
  if (style?.startsWith("window:")) {
    await windowSnapshot(view, tours, style.slice("window:".length), target);
    return;
  }
  if (style) {
    const select = document.getElementById("map-style") as HTMLSelectElement;
    select.value = style;
    select.dispatchEvent(new Event("change"));
    await sleep(1000);
  }
  if (target) map.jumpTo({ center: [target[0], target[1]], zoom: target[2] });
  await sleep(500);
  await until("map drawn", () => map.loaded() && map.areTilesLoaded(), 30_000).catch(() => undefined);
  await sleep(1500);
  // The drawing buffer is only readable while a frame is being presented.
  const blob = await new Promise<Blob | null>((resolve) => {
    map.once("render", () => map.getCanvas().toBlob(resolve, "image/png"));
    map.triggerRepaint();
  });
  await api.snapshotSave(blob ? Array.from(new Uint8Array(await blob.arrayBuffer())) : []);
}

/**
 * Opens what a picture of the window is to show, with real clicks: a section
 * (`tours`, `maps-regions`, `connections`, …), `tour` or `flight` (the first
 * one of the list, open; `tour-sections` with its tab "Abschnitte"; `flight-3d` with its 3D replay
 * played for 10 s and paused), `region` (the first row of "Meine Karten" selected),
 * `region-menu` (and its "⋯" open), `route` (the first saved route selected),
 * `pair` (the dialog "Gerät verbinden"), `stats-flights` (the statistics on
 * the tab "Flüge"; the statistics go back with "‹" to the latest year with
 * bars), `gear` or `gear-modules` ("Ausrüstung" on the tab "Gegenstände" or
 * "Module") or `gear-module-form` (there the first module open, else a new
 * one). A suffix `/light`, `/base` or `/oled` draws the page in that theme
 * (Base itself always uses `base`), e.g. `stats/light`.
 */
async function showForSnapshot(tours: ToursPanel, shown: string): Promise<void> {
  const el = (id: string) => document.getElementById(id) as HTMLElement;
  const [what = "", theme] = shown.split("/");
  if (theme === "light" || theme === "base" || theme === "oled") document.documentElement.dataset.zgTheme = theme;
  const firstRow = (list: string, wanted: (id: string) => boolean = () => true) => {
    const ids = [...document.querySelectorAll<HTMLElement>(`#${list} > li[data-id]`)].map((row) => row.dataset.id!);
    const id = ids.find(wanted);
    if (!id) throw new Error(`nothing to show in ${list}`);
    return id;
  };
  if (what === "tour" || what === "tour-sections" || what === "flight" || what === "flight-3d") {
    const flight = what.startsWith("flight");
    await openView("tours");
    await until("tours listed", () => document.querySelector("#track-list > li[data-id]") !== null);
    await openTour(firstRow("track-list", (id) => (tours.item(id)?.flight != null) === flight));
    if (what === "tour-sections") clickElement(el("tab-button-sections"));
    if (what === "flight-3d") {
      const replay = el("flight-replay") as HTMLButtonElement;
      await until("replay button active", () => !replay.hidden && !replay.disabled);
      clickElement(replay);
      await until("replay open", () => !el("replay-bar").hidden);
      const play = el("replay-play");
      clickElement(play);
      await sleep(10_000);
      clickElement(play);
    }
  } else if (what === "region" || what === "region-menu") {
    await openSection("maps-regions");
    await selectRow("region-list", firstRow("region-list"));
    if (what === "region-menu") clickElement(document.getElementById("action-more") as HTMLElement);
  } else if (what === "route") {
    await openView("plan");
    await selectRow("route-list", firstRow("route-list"));
  } else if (what === "pair") {
    await openConnections();
    clickElement(document.getElementById("pair-open") as HTMLElement);
    await until("pairing code", () => document.querySelector("#pair-qr svg") !== null, 15_000);
  } else if (what === "stats" || what === "stats-flights") {
    await openView("stats");
    const shownStats = () => document.querySelector("#stats-tiles .zg-tile") !== null || !el("stats-empty").hidden;
    await until("statistics shown", shownStats);
    if (what === "stats-flights") {
      await until("tab Flüge", () => !el("stats-tab-flights").hidden);
      clickElement(el("stats-tab-flights"));
      await until("flights shown", () => el("stats-tiles").textContent?.includes(t("statistics.tile.sites")) === true);
    }
    // Back with "‹" to the latest year with bars, so that the picture shows the page filled.
    const prev = el("stats-year-prev") as HTMLButtonElement;
    const filled = () => document.querySelector("#stats-chart rect.zg-bars-bar") !== null;
    while (!filled() && !prev.hidden && !prev.disabled) {
      const before = el("stats-tiles").firstElementChild;
      clickElement(prev);
      await until("year before", () => el("stats-tiles").firstElementChild !== before);
    }
  } else if (what === "gear" || what === "gear-modules" || what === "gear-module-form") {
    await openView("gear");
    if (what !== "gear") clickElement(el("gear-tab-modules"));
    const list = what === "gear" ? "#gear-list li" : "#module-list li";
    const empty = what === "gear" ? "gear-empty" : "modules-empty";
    await until("gear shown", () => document.querySelector(list) !== null || !el(empty).hidden);
    if (what === "gear-module-form") {
      const head = document.querySelector<HTMLElement>("#module-list .zg-list-head");
      clickElement(head ?? el("module-add"));
    }
  } else {
    await openSection(what as Section);
  }
}

/** A picture of the whole window after `showForSnapshot(what)`; the map is copied in as a picture. */
async function windowSnapshot(
  view: MapView,
  tours: ToursPanel,
  what: string,
  target: [number, number, number] | null,
): Promise<void> {
  await showForSnapshot(tours, what);
  if (target) view.map.jumpTo({ center: [target[0], target[1]], zoom: target[2] });
  await api.snapshotSave(await windowPng(view));
}

/** A picture of the whole window as it is now: with the map copied in as a picture, or the conversation in its place. */
export async function windowPng(view: MapView): Promise<number[]> {
  const map = view.map;
  if (map.getContainer().clientHeight === 0) {
    // A conversation stands in its place: the copy begins at its top, so it is moved to where it is scrolled to.
    const at = document.getElementById("messages-thread")?.scrollTop ?? 0;
    return pagePng((copy) => {
      const inner = copy.querySelector<HTMLElement>("#messages-thread > *");
      if (inner) inner.style.marginTop = `${-at}px`;
    });
  }
  await sleep(500);
  await until("map drawn", () => map.loaded() && map.areTilesLoaded(), 30_000).catch(() => undefined);
  await sleep(1500);
  // A copy of the canvas would be empty: the drawing buffer is only readable while a frame is presented.
  const blob = await new Promise<Blob | null>((resolve) => {
    map.once("render", () => map.getCanvas().toBlob(resolve, "image/png"));
    map.triggerRepaint();
  });
  const mapPicture = await createImageBitmap(blob ?? new Blob());
  const mapBox = map.getContainer().getBoundingClientRect();
  // What the canvas leaves undrawn shows the container's background (the haze of the 3D replay).
  const mapBackground = getComputedStyle(map.getContainer()).backgroundColor;
  // Where the sidebar was scrolled to, as the copy is drawn from its top.
  const scrolled = (document.getElementById("sidebar") as HTMLElement).scrollTop;
  const drawMap = (context: CanvasRenderingContext2D) => {
    context.fillStyle = mapBackground;
    context.fillRect(mapBox.left, mapBox.top, mapBox.width, mapBox.height);
    context.drawImage(mapPicture, mapBox.left, mapBox.top, mapBox.width, mapBox.height);
  };
  return drawPng(document.body, innerWidth, innerHeight, 0, (copy) => {
    copy.style.background = "transparent";
    const mapCopy = copy.querySelector<HTMLElement>(`#${CSS.escape(map.getContainer().id)}`);
    if (mapCopy) mapCopy.style.background = "transparent";
    const top = copy.querySelector<HTMLElement>("#sidebar > *");
    if (top && scrolled > 0) top.style.marginTop = `${-scrolled}px`;
    // A dialog opened as modal would lie in the middle above a dimmed window.
    for (const dialog of copy.querySelectorAll<HTMLElement>("dialog[open]")) {
      dialog.style.cssText = "position:fixed;inset:0;margin:auto;height:fit-content;z-index:1000";
    }
  }, 1, drawMap);
}

async function startupProbe(view: MapView): Promise<void> {
  const ready = performance.now();
  const map = view.map;
  await until("map drawn", () => map.loaded() && map.areTilesLoaded(), 30_000).catch(() => undefined);
  await api.probeReport({ page_ready_ms: Math.round(ready), map_drawn_ms: Math.round(performance.now()) });
}

/** Search and "Route hierher" through the real controls. */
async function searchSelfTest(view: MapView, panel: RoutePanel, spec: string): Promise<void> {
  const el = (id: string) => document.getElementById(id) as HTMLElement;
  const text = (id: string) => el(id).textContent ?? "";
  const action = (name: string) => document.querySelector<HTMLElement>(`#route-here-actions [data-action="${name}"]`);
  const report: Record<string, unknown> = {};
  const realNow = Date.now;
  try {
    await openView("plan");
    const [query = "", place = ""] = spec.split(";");
    const [lat = 0, lon = 0] = place.split(",").map(Number);
    const centre = { lat, lon };
    const fixAt = (at: { lat: number; lon: number }, time_ms = realNow()) => ({
      ...at, ele: null, time_ms, h_accuracy_m: 5, speed_mps: null, course_deg: null,
    });
    const waypoints = () => view.waypointPositions();
    const hits = () => [...document.querySelectorAll<HTMLElement>("#search-results .search-hit")];
    const type = async (value: string) => {
      const input = el("search-input") as HTMLInputElement;
      input.focus();
      input.value = value;
      input.dispatchEvent(new Event("input", { bubbles: true }));
      if (value) await until(`hits for ${value}`, () => hits().length > 0);
    };
    /** Searches, opens hit `index` and presses "Route hierher"; returns the map position of the hit. */
    const routeToHit = async (index: number) => {
      view.map.jumpTo({ center: [centre.lon, centre.lat], zoom: 14 });
      await type("");
      await type(query);
      const hit = hits()[index];
      if (!hit) throw new Error(`no hit ${index}`);
      clickElement(hit);
      await until("result card", () => !el("search-card").hidden);
      view.map.stop();
      const target = view.searchPinPosition();
      if (!target) throw new Error("no pin on the map");
      await sleep(100);
      clickElement(el("search-route"));
      return target;
    };
    const clickMap = async (at: { lat: number; lon: number }) => {
      view.map.jumpTo({ center: [at.lon, at.lat] });
      await sleep(250);
      await clickCanvas(at);
    };
    const clickCanvas = async (at: { lat: number; lon: number }) => {
      const canvas = view.map.getCanvas();
      const box = canvas.getBoundingClientRect();
      const { x, y } = view.map.project([at.lon, at.lat]);
      for (const type of ["mousedown", "mouseup", "click"]) {
        canvas.dispatchEvent(new MouseEvent(type, { clientX: box.left + x, clientY: box.top + y, bubbles: true, button: 0 }));
      }
      await sleep(150);
    };
    const clearRoute = async () => {
      if (!(el("route-clear") as HTMLButtonElement).disabled) clickElement(el("route-clear"));
      await until("route cleared", () => waypoints().length === 0);
      await sleep(100);
    };
    const near = (a: { lat: number; lon: number }, b: { lat: number; lon: number }) =>
      Math.abs(a.lat - b.lat) < 1e-5 && Math.abs(a.lon - b.lon) < 1e-5;
    const hereShown = () => !el("route-here").hidden;
    const nearby = { lat: lat + 0.002, lon: lon + 0.002 };

    /**
     * One main action in "Planen" whatever is open, by its order: a choice of
     * "Route hierher", "Route" of the search card, "Laden" of the selected
     * route, "Wegpunkte setzen". Opened and closed in both orders with clicks;
     * after each step exactly one accent, and the one the order names.
     */
    const mainActionOrder = async () => {
      const routeRows = () => [...document.querySelectorAll<HTMLElement>("#route-list > li[data-id]")];
      const before = new Set(routeRows().map((r) => r.dataset.id));
      clickElement(el("route-save"));
      await until("route saved", () => routeRows().some((r) => !before.has(r.dataset.id)));
      // The route stays open: "Route hierher" offers its choice only then.
      const id = routeRows().find((r) => !before.has(r.dataset.id))!.dataset.id!;
      const accent = () => visiblePrimaries().map((b) => b.id || b.dataset.action || "?").join();
      const steps: string[] = [];
      let fine = true;
      const expect = async (step: string, want: string) => {
        await sleep(100);
        const got = accent();
        steps.push(`${step}:${got}`);
        if (got !== want) fine = false;
      };
      const select = () => selectRow("route-list", id);
      const deselect = async () => {
        clickElement(listItem("route-list", id)!.querySelector<HTMLElement>(".zg-list-head")!);
        await until("row deselected", () => listItem("route-list", id)?.hasAttribute("data-selected") === false);
      };
      const openCard = async () => {
        view.map.jumpTo({ center: [centre.lon, centre.lat], zoom: 14 });
        await type("");
        await type(query);
        clickElement(hits()[0] as HTMLElement);
        await until("card", () => !el("search-card").hidden);
      };
      const openChoice = async () => {
        await routeToHit(0);
        await until("choice", () => action("new") !== null);
      };
      const cancelChoice = async () => {
        clickElement(action("cancel") as HTMLElement);
        await until("choice gone", () => !hereShown());
      };
      // Search card and a selected route, closed card first and route first.
      await select();
      await expect("route", "load");
      await openCard();
      await expect("route+card", "search-route");
      await pressBack();
      await expect("route", "load");
      await deselect();
      await expect("none", "route-edit");
      await openCard();
      await expect("card", "search-route");
      await select();
      await expect("card+route", "search-route");
      await deselect();
      await expect("card", "search-route");
      await pressBack();
      await expect("none", "route-edit");
      // A choice of "Route hierher" and a selected route, in both orders.
      await select();
      await openChoice();
      await expect("route+choice", "new");
      await cancelChoice();
      await expect("route+card", "search-route");
      await pressBack();
      await expect("route", "load");
      await deselect();
      await expect("none", "route-edit");
      await openChoice();
      await expect("choice", "new");
      await select();
      await expect("choice+route", "new");
      await deselect();
      await expect("choice", "new");
      await cancelChoice();
      await expect("card", "search-route");
      await pressBack();
      await expect("none", "route-edit");
      report.main_action_steps = steps;
      report.main_action_order = fine;
      // The saved route goes again, through "⋯".
      await select();
      await barAction("delete");
      await until("route deleted", () => listItem("route-list", id) === null);
    };

    view.map.jumpTo({ center: [centre.lon, centre.lat], zoom: 14 });
    await type(query);
    const rows = hits();
    report.hit_count = rows.length;
    report.found = rows.length > 0;
    report.category_word_found = rows.some((row) => {
      const [title, details] = [row.querySelector("span")?.textContent ?? "", row.querySelector("small")?.textContent ?? ""];
      return !title.toLowerCase().includes(query.toLowerCase()) && details.includes(t("search.category.lodging"));
    });

    // The hits on the map.
    const dots = () => view.searchHitPositions();
    const titles = () => hits().map((row) => row.querySelector("span")?.textContent ?? "");
    const settled = async () => {
      await sleep(700);
      await until("map at rest", () => !view.map.isMoving());
      await sleep(150);
    };
    /** A dot that no other dot covers, so that a click can only mean this one. */
    const loneDot = () => {
      const at = dots().map((p) => view.map.project([p.lon, p.lat]));
      const index = at.findIndex((a, i) => at.every((b, j) => i === j || Math.hypot(a.x - b.x, a.y - b.y) > 16));
      if (index < 0) throw new Error("no dot stands alone");
      return index;
    };
    const research = async () => {
      await type("");
      await type(query);
      await settled();
    };
    report.dots_match_list = rows.length > 0 && dots().length === rows.length;
    await settled();
    const shown = view.map.getBounds();
    report.dots_fit_in_view = dots().every((p) => shown.contains([p.lon, p.lat]));
    const listed = titles().join("|");
    await type(`${query} `);
    await sleep(450);
    report.typing_keeps_anchor = titles().join("|") === listed;
    await settled();

    let index = loneDot();
    let expected = titles()[index];
    await clickCanvas(dots()[index] as { lat: number; lon: number });
    await until("card from a dot", () => !el("search-card").hidden);
    report.dot_click_opens_hit = text("search-card-title") === expected;

    await research();
    const style = el("map-style") as HTMLSelectElement;
    const styleBefore = style.value;
    const count = dots().length;
    style.value = styleBefore === "winter" ? "topo" : "winter";
    style.dispatchEvent(new Event("change", { bubbles: true }));
    await sleep(400);
    await until("new style", () => view.map.isStyleLoaded() === true && view.map.getLayer("search-hits") !== undefined);
    await sleep(400);
    index = loneDot();
    expected = titles()[index];
    await clickCanvas(dots()[index] as { lat: number; lon: number });
    await until("card after style change", () => !el("search-card").hidden);
    report.dots_survive_style_change = dots().length === count && text("search-card-title") === expected;
    style.value = styleBefore;
    style.dispatchEvent(new Event("change", { bubbles: true }));
    await sleep(400);
    await until("old style", () => view.map.isStyleLoaded() === true && view.map.getLayer("search-hits") !== undefined);

    await research();
    clickElement(el("route-edit"));
    await clickCanvas(dots()[loneDot()] as { lat: number; lon: number });
    await until("waypoint from a click on a dot", () => waypoints().length === 1);
    report.picking_ignores_dot = el("search-card").hidden;
    clickElement(el("route-edit"));
    await clearRoute();

    // "Zurück" from a chosen hit.
    const sameCamera = (a: MapCamera, b: MapCamera) =>
      Math.abs(a.center[0] - b.center[0]) < 1e-4 && Math.abs(a.center[1] - b.center[1]) < 1e-4 && Math.abs(a.zoom - b.zoom) < 0.01;
    const pressBack = async () => {
      clickElement(el("search-back"));
      await until("list is back", () => el("search-card").hidden && !el("search-results").hidden);
      await settled();
    };
    const freshOverview = async () => {
      view.map.jumpTo({ center: [centre.lon, centre.lat], zoom: 14 });
      await research();
      return view.camera();
    };
    let overview = await freshOverview();
    const listBefore = titles().join("|");
    const notesBefore = text("search-notes");
    const realSearchText = api.searchText;
    let searches = 0;
    api.searchText = (...args) => {
      searches++;
      return realSearchText(...args);
    };
    await clickCanvas(dots()[loneDot()] as { lat: number; lon: number });
    await until("card", () => !el("search-card").hidden);
    await settled();
    // "Route hierher" is the one main action while the card is open; "Route bearbeiten" gives way.
    report.card_is_main_action = visiblePrimaries().map((b) => b.id).join() === "search-route";
    await pressBack();
    report.edit_main_again = visiblePrimaries().map((b) => b.id).join() === "route-edit";
    api.searchText = realSearchText;
    report.back_restores_list = titles().join("|") === listBefore && text("search-notes") === notesBefore && dots().length > 0;
    report.back_restores_camera = sameCamera(view.camera(), overview);
    report.back_keeps_query = (el("search-input") as HTMLInputElement).value === query && searches === 0;

    // A second hit opened from the first still leads back to the overview.
    const firstDot = loneDot();
    await clickCanvas(dots()[firstDot] as { lat: number; lon: number });
    await until("first card", () => !el("search-card").hidden);
    await settled();
    view.map.jumpTo({ center: overview.center, zoom: overview.zoom });
    await sleep(250);
    const at = dots().map((p) => view.map.project([p.lon, p.lat]));
    const secondDot = at.findIndex((a, i) => i !== firstDot && at.every((b, j) => i === j || Math.hypot(a.x - b.x, a.y - b.y) > 16));
    if (secondDot < 0) throw new Error("no second dot stands alone");
    const secondTitle = titles()[secondDot];
    await clickCanvas(dots()[secondDot] as { lat: number; lon: number });
    await until("second card", () => text("search-card-title") === secondTitle);
    await settled();
    await pressBack();
    report.back_after_two_hits = sameCamera(view.camera(), overview);

    // A hit opened while the map is still fitting leads back to where the fit was heading.
    overview = await freshOverview();
    view.map.jumpTo({ center: [centre.lon, centre.lat], zoom: 14 });
    await type("");
    await type(query);
    await until("fit under way", () => view.map.isMoving());
    clickElement(hits()[0] as HTMLElement);
    await until("card during fit", () => !el("search-card").hidden);
    await settled();
    await pressBack();
    report.back_during_fit = sameCamera(view.camera(), overview);

    // "Zurück" while the app asks where the route starts.
    clickElement(hits()[0] as HTMLElement);
    await until("card before route", () => !el("search-card").hidden);
    await sleep(100);
    clickElement(el("search-route"));
    await until("asked for start", hereShown);
    await pressBack();
    report.back_cancels_route_here = !hereShown() && waypoints().length === 0;

    // Leaving "Planen" while the app asks where the route starts ends the question.
    clickElement(hits()[0] as HTMLElement);
    await until("card before leaving", () => !el("search-card").hidden);
    await sleep(100);
    clickElement(el("search-route"));
    await until("asked for start", hereShown);
    await openView("tours");
    await openView("plan");
    report.route_here_cancelled_on_leave = !hereShown() && waypoints().length === 0;
    await pressBack();

    // No route open, no position: straight to choosing the start.
    const first = await routeToHit(0);
    await until("asked for start", hereShown);
    report.new_route_without_prompt = action("new") === null;
    report.no_position_asks_for_tap = text("route-here-text") === t("route.here.tap");
    await clickMap(nearby);
    await until("route of two points", () => waypoints().length === 2);
    report.tap_is_start = near(waypoints()[0] ?? first, nearby) && near(waypoints()[1] ?? nearby, first);
    await until("route shown", () => !el("route-result").hidden);
    report.dots_gone_after_route = dots().length === 0;

    // A route is open and unsaved: choice with warning, appending keeps it.
    const before = waypoints();
    const second = await routeToHit(1);
    await until("choice", () => action("append") !== null);
    report.choice_warns_when_unsaved = text("route-here-text") === t("route.here.unsaved");
    clickElement(action("append") as HTMLElement);
    await until("appended", () => waypoints().length === 3);
    const after = waypoints();
    const kept = before.every((point, i) => near(point, after[i] ?? { lat: 0, lon: 0 })) && near(after[2] ?? first, second);

    // Appending to a route of a single point.
    await clearRoute();
    clickElement(el("route-edit"));
    await clickMap(nearby);
    clickElement(el("route-edit"));
    await until("one point", () => waypoints().length === 1);
    const one = await routeToHit(0);
    await until("choice", () => action("append") !== null);
    clickElement(action("append") as HTMLElement);
    await until("appended to one point", () => waypoints().length === 2);
    report.append_keeps_waypoints = kept && near(waypoints()[0] ?? one, nearby) && near(waypoints()[1] ?? nearby, one);

    // Waiting for a position; a position after "Start selbst wählen" changes nothing.
    await clearRoute();
    panel.setSourceStatus({ state: "connecting" });
    await routeToHit(0);
    await until("waiting", () => action("choose-start") !== null);
    report.wait_shows_choose_start = text("route-here-text") === t("route.here.waiting");
    clickElement(action("choose-start") as HTMLElement);
    await until("asked for start", () => text("route-here-text") === t("route.here.tap"));
    panel.setPosition(fixAt(nearby));
    await sleep(300);
    report.late_fix_ignored_after_choose = waypoints().length === 0 && text("route-here-text") === t("route.here.tap");
    clickElement(action("cancel") as HTMLElement);

    // The same after "Abbrechen", with the position above grown old.
    Date.now = () => realNow() + 200_000;
    await routeToHit(0);
    await until("waiting", () => action("choose-start") !== null);
    clickElement(action("cancel") as HTMLElement);
    Date.now = realNow;
    panel.setPosition(fixAt(nearby));
    await sleep(300);
    report.late_fix_ignored_after_cancel = waypoints().length === 0 && !hereShown();

    // A replayed fix has an old time stamp but has just arrived.
    panel.setSourceStatus({ state: "active" });
    panel.setPosition(fixAt(nearby, 1000));
    const target = await routeToHit(0);
    await until("route from the position", () => waypoints().length === 2);
    report.replay_age_from_receipt = near(waypoints()[0] ?? target, nearby) && near(waypoints()[1] ?? nearby, target);
    await clearRoute();

    // A start outside every region: no routing data, a straight line on request.
    panel.setSourceStatus(null);
    Date.now = () => realNow() + 200_000;
    await routeToHit(0);
    await until("asked for start", () => text("route-here-text") === t("route.here.tap"));
    Date.now = realNow;
    await clickMap({ lat: lat + 5, lon: lon + 5 });
    await until("straight line offered", () => !el("route-straight").hidden);
    report.straight_offered_on_failed_leg = text("route-straight-text") === t("route.straight.no_data");
    clickElement(el("route-straight-button"));
    await until("straight line drawn", () => el("route-straight").hidden && !el("route-result").hidden);
    await until("manual leg", () => text("route-legend").includes(t("route.profile.manual")));
    report.straight_makes_manual_leg = true;
    await clearRoute();

    // A slow answer leaves a map the user has dragged in the meantime alone.
    const realSearchCategory = api.searchCategory;
    const lodgingButton = () => document.querySelector<HTMLElement>('#search-categories [data-category="lodging"]') as HTMLElement;
    const dragMap = async () => {
      const canvas = view.map.getCanvas();
      const box = canvas.getBoundingClientRect();
      const [x, y] = [box.left + box.width / 2, box.top + box.height / 2];
      const mouse = (type: string, dx: number) =>
        canvas.dispatchEvent(new MouseEvent(type, { clientX: x + dx, clientY: y, bubbles: true, button: 0, buttons: type === "mouseup" ? 0 : 1 }));
      mouse("mousedown", 0);
      for (let i = 1; i <= 6; i++) {
        mouse("mousemove", i * 20);
        await sleep(30);
      }
      await sleep(200);
      mouse("mouseup", 120);
      await sleep(300);
      await until("drag at rest", () => !view.map.isMoving());
    };
    view.map.jumpTo({ center: [centre.lon, centre.lat], zoom: 14 });
    await type("");
    await sleep(100);
    api.searchCategory = async (...args) => {
      await sleep(1500);
      return realSearchCategory(...args);
    };
    clickElement(lodgingButton());
    await sleep(50);
    const cameraBeforeDrag = view.camera();
    await dragMap();
    const afterDrag = view.camera();
    await until("slow answer", () => hits().length > 0);
    await sleep(900);
    api.searchCategory = realSearchCategory;
    report.drag_moved_map = !sameCamera(afterDrag, cameraBeforeDrag);
    report.slow_answer_keeps_drag = sameCamera(view.camera(), afterDrag);

    // A move made by the app, like following the position, starts a new search area.
    view.map.jumpTo({ center: [centre.lon, centre.lat], zoom: 14 });
    await type("");
    await sleep(100);
    clickElement(lodgingButton());
    await until("category hits", () => hits().length > 0);
    await settled();
    const movedTo = { lat: lat + 0.05, lon };
    let searchedAt: { lat: number; lon: number } | null = null;
    api.searchCategory = (category, around, radiusM, limit) => {
      searchedAt = around;
      return realSearchCategory(category, around, radiusM, limit);
    };
    view.map.jumpTo({ center: [movedTo.lon, movedTo.lat] });
    await sleep(200);
    clickElement(lodgingButton());
    await until("search after the move", () => searchedAt !== null);
    api.searchCategory = realSearchCategory;
    report.app_move_starts_new_area = near(searchedAt ?? centre, movedTo);
    await settled();

    // After a route from a category the quick choices are there again.
    view.map.jumpTo({ center: [centre.lon, centre.lat], zoom: 14 });
    await type("");
    await sleep(100);
    clickElement(lodgingButton());
    await until("category hits", () => hits().length > 0);
    Date.now = () => realNow() + 200_000;
    clickElement(hits()[0] as HTMLElement);
    await until("card", () => !el("search-card").hidden);
    await sleep(100);
    clickElement(el("search-route"));
    await until("asked for start", () => text("route-here-text") === t("route.here.tap"));
    Date.now = realNow;
    await clickMap(nearby);
    await until("route of two points", () => waypoints().length === 2);
    await until("card closed", () => el("search-card").hidden === true);
    report.categories_back_after_route = !el("search-categories").hidden && lodgingButton().getAttribute("aria-pressed") === "false";
    await mainActionOrder();
    await clearRoute();

    report.layout_problems = layoutProblems();
    report.ok = [
      "found", "category_word_found", "new_route_without_prompt", "no_position_asks_for_tap", "tap_is_start",
      "choice_warns_when_unsaved", "append_keeps_waypoints", "wait_shows_choose_start",
      "late_fix_ignored_after_choose", "late_fix_ignored_after_cancel", "replay_age_from_receipt",
      "straight_offered_on_failed_leg", "straight_makes_manual_leg",
      "dots_match_list", "dots_fit_in_view", "typing_keeps_anchor", "dot_click_opens_hit",
      "dots_survive_style_change", "picking_ignores_dot", "dots_gone_after_route",
      "back_restores_list", "back_restores_camera", "back_keeps_query", "back_after_two_hits",
      "back_during_fit", "back_cancels_route_here", "route_here_cancelled_on_leave", "drag_moved_map", "slow_answer_keeps_drag",
      "app_move_starts_new_area", "categories_back_after_route", "card_is_main_action", "edit_main_again",
      "main_action_order",
    ].every((key) => report[key] === true);
  } catch (e) {
    report.ok = false;
    report.error = String(e);
    report.message = text("message");
    report.route_here = text("route-here-text");
  } finally {
    Date.now = realNow;
  }
  await api.probeReport(report);
}

/** WCAG contrast ratio of two computed colours (`rgb(...)` / `rgba(...)`). */
function contrast(a: string, b: string): number {
  const luminance = (colour: string) => {
    const [r, g, bl] = (colour.match(/[\d.]+/g) ?? ["0", "0", "0"]).slice(0, 3).map((c) => {
      const v = Number(c) / 255;
      return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * r + 0.7152 * g + 0.0722 * bl;
  };
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

/** Opens a section of the sidebar through its button in the rail, as a person would. */
export async function openView(view: ViewName): Promise<void> {
  clickElement(document.getElementById(`rail-${view}`) as HTMLElement);
  await until(`section ${view}`, () => !(document.getElementById(`view-${view}`) as HTMLElement).hidden);
}

/** The buttons in accent that the sidebar shows now: its main actions. */
export const visiblePrimaries = () =>
  [...document.querySelectorAll<HTMLElement>("#sidebar .primary")].filter((button) => button.getClientRects().length > 0);

/** Where the shell self-test keeps its report while the page is loaded again. */
const SHELL_RELOAD_KEY = "zerogrid.selftest.shell";

/** The section the sidebar shows. */
const visibleSection = () =>
  document.querySelector<HTMLElement>("#sidebar > .view:not([hidden])")?.id.slice("view-".length) ?? null;

const sidebarWidth = (): number => (document.getElementById("sidebar") as HTMLElement).getBoundingClientRect().width;

/** Drags, double-clicks and keys the edge of the sidebar; each entry is `true` or what was seen instead. */
async function sidebarSelfTest(): Promise<Record<string, unknown>> {
  const grip = document.getElementById("sidebar-grip");
  if (!grip) throw new Error('no element "sidebar-grip"');
  const result: Record<string, unknown> = {};
  const check = (name: string, seen: unknown, expected: unknown) => {
    result[name] = seen === expected || { seen, expected };
  };
  // The map starts where the sidebar ends (the grip lies over the edge and takes no room).
  const mapFollows = () =>
    (document.getElementById("map") as HTMLElement).getBoundingClientRect().left ===
    (document.getElementById("sidebar") as HTMLElement).getBoundingClientRect().right;
  const saved = () => localStorage.getItem(SIDEBAR_WIDTH_KEY);
  const settle = () => new Promise((resolve) => requestAnimationFrame(resolve));

  check("map_follows_before", mapFollows(), true);
  // Nothing of the grip lies over the sidebar and its scrollbar.
  check(
    "grip_clear_of_sidebar",
    Math.round(grip.getBoundingClientRect().left) >=
      Math.round((document.getElementById("sidebar") as HTMLElement).getBoundingClientRect().right),
    true,
  );
  drag(grip, 120, 0);
  await settle();
  check("sidebar_dragged", sidebarWidth(), SIDEBAR_DEFAULT + 120);
  check("sidebar_saved", saved(), String(SIDEBAR_DEFAULT + 120));
  check("map_follows_after", mapFollows(), true);
  drag(grip, -2000, 0);
  check("sidebar_min", sidebarWidth(), SIDEBAR_MIN);
  drag(grip, 5000, 0);
  check("sidebar_max", sidebarWidth(), Math.max(SIDEBAR_MIN, Math.floor(innerWidth / 2)));

  // Let go over the map, which does not see the mouse while dragging: dragging still ends.
  drag(grip, -100, 0, { release: false });
  const during = sidebarWidth();
  const resizingDuring = document.body.classList.contains("resizing");
  const map = document.getElementById("map") as HTMLElement;
  const box = map.getBoundingClientRect();
  map.dispatchEvent(
    new MouseEvent("mouseup", { clientX: box.left + 50, clientY: box.top + 50, button: 0, buttons: 0, bubbles: true }),
  );
  mouseAt("mousemove", box.left + 200, box.top + 50, 1);
  check(
    "drag_released_over_map",
    resizingDuring && !document.body.classList.contains("resizing") && sidebarWidth() === during,
    true,
  );

  doubleClick(grip);
  check("sidebar_reset", sidebarWidth(), SIDEBAR_DEFAULT);
  check("sidebar_reset_saved", saved(), String(SIDEBAR_DEFAULT));

  grip.focus();
  grip.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
  check("key_right", sidebarWidth(), SIDEBAR_DEFAULT + 16);
  grip.dispatchEvent(new KeyboardEvent("keydown", { key: "Home", bubbles: true }));
  check("key_home", sidebarWidth(), SIDEBAR_DEFAULT);
  check("grip_role", grip.getAttribute("role"), "separator");
  return result;
}

/**
 * Goes through every section of the rail and checks what it shows. First it
 * looks at what Base starts with: fresh, and after loading the page again
 * with the section that earlier versions remembered (and a broken saved
 * sidebar width). Then it resizes the sidebar.
 */
async function shellSelfTest(view: MapView): Promise<void> {
  const el = (id: string) => document.getElementById(id) as HTMLElement;
  const kept = sessionStorage.getItem(SHELL_RELOAD_KEY);
  const report: Record<string, unknown> = kept === null ? {} : (JSON.parse(kept) as Record<string, unknown>);
  if (kept === null) {
    report.start_view = visibleSection();
    report.sidebar_default = sidebarWidth();
    localStorage.setItem("zerogrid.base.view", "maps");
    // The same reload checks that a broken saved width gives the default.
    localStorage.setItem(SIDEBAR_WIDTH_KEY, "abc");
    sessionStorage.setItem(SHELL_RELOAD_KEY, JSON.stringify(report));
    location.reload();
    return;
  }
  sessionStorage.removeItem(SHELL_RELOAD_KEY);
  try {
    report.start_view_after_old_key = visibleSection();
    report.sidebar_bad_value = sidebarWidth();
    const sidebar = await sidebarSelfTest();
    report.sidebar = sidebar;
    const label = (id: string) => el(id).querySelector<HTMLElement>(".rail-label");
    report.rail_labels = VIEWS.map((v) => label(`rail-${v}`)?.textContent ?? "");
    // Each name on one line, whole: "Einstellungen" and "Ausrüstung" are shortened where they would not fit.
    report.rail_labels_fit = VIEWS.every((v) => {
      const box = label(`rail-${v}`);
      return box !== null && box.scrollWidth <= box.clientWidth;
    });
    report.rail_width = el("rail").getBoundingClientRect().width;
    report.rail_account_hidden = el("rail-account").hidden && el("rail-account").offsetParent === null;
    report.account_menu_gone = document.getElementById("account-menu") === null;
    const views: Record<string, { shown: boolean; title: string; pressed: string | null; layout_problems: string[] }> = {};
    for (const view of VIEWS) {
      await openView(view);
      views[view] = {
        shown: !el(`view-${view}`).hidden && VIEWS.filter((v) => v !== view).every((v) => el(`view-${v}`).hidden),
        title: el("view-title").textContent ?? "",
        pressed: el(`rail-${view}`).getAttribute("aria-pressed"),
        layout_problems: layoutProblems(),
      };
    }
    report.views = views;

    // One main action in accent per section and subpage ("Konto" needs an account and is left out).
    const sections: Section[] = [
      "plan", "tours", "stats", "creative", "creative-new", "creative-calendar-new", "creative-review-new", "photos", "gear", "maps", "maps-regions", "maps-build", "maps-airspace",
      "settings", "connections", "body", "speech", "creative-models", "folders", "people", "advanced", "about",
    ];
    const primaries: Record<string, number> = {};
    for (const section of sections) {
      await openSection(section);
      primaries[section] = visiblePrimaries().length;
    }
    report.primary_per_view = Object.values(primaries).every((n) => n <= 1) || primaries;

    // Nothing sticks out at the narrowest, the usual and the widest sidebar, set by dragging its edge.
    const grip = el("sidebar-grip");
    const layouts: Record<string, Record<string, string[]>> = {};
    const widths: number[] = [];
    for (const width of [SIDEBAR_MIN, SIDEBAR_DEFAULT, Math.floor(innerWidth / 2)]) {
      drag(grip, width - sidebarWidth(), 0);
      await new Promise((resolve) => requestAnimationFrame(resolve));
      const seen = sidebarWidth();
      widths.push(seen);
      for (const section of sections) {
        await openSection(section);
        const problems = layoutProblems();
        if (problems.length > 0) (layouts[String(seen)] ??= {})[section] = problems;
      }
    }
    doubleClick(grip);
    report.layout_widths = widths;
    report.layout_at_widths =
      (Object.keys(layouts).length === 0 &&
        JSON.stringify(widths) === JSON.stringify([SIDEBAR_MIN, SIDEBAR_DEFAULT, Math.floor(innerWidth / 2)])) ||
      layouts;

    // The pressed entry: its colour on its ground, readable.
    const pressed = getComputedStyle(el("rail-settings"));
    report.pressed_colour_ok = contrast(pressed.color, pressed.backgroundColor) >= 4.5;

    // The shared map belongs to the active section.
    await openView("plan");
    clickElement(el("route-edit"));
    await openView("tours");
    report.picking_stopped = el("route-edit").textContent === t("route.edit.start");
    report.search_hidden_outside_plan = !view.isLayerVisible("search");
    report.track_visible_in_tours = view.isLayerVisible("track");
    await openView("maps");
    report.track_hidden_outside_tours = !view.isLayerVisible("track");

    // "Karten": three rows, each opening its page; "‹ Karten" leads back.
    report.maps_rows = [...document.querySelectorAll("#maps-overview .zg-row-title")].map((row) => row.textContent);
    const subpages: Record<string, unknown> = {};
    for (const section of ["maps-regions", "maps-build", "maps-airspace"] as const) {
      await openSection(section);
      const shown = [...document.querySelectorAll<HTMLElement>("#sidebar > .view")].filter((v) => !v.hidden).map((v) => v.id);
      const title = text("view-title");
      const back = el(`view-${section}`).querySelector<HTMLElement>("[data-back]")!;
      const backText = back.textContent;
      const problems = layoutProblems();
      clickElement(back);
      await until("back in maps", () => !el("view-maps").hidden);
      const fine =
        shown.length === 1 &&
        shown[0] === `view-${section}` &&
        title === t(`title.${section}`) &&
        backText === t("maps.back") &&
        problems.length === 0;
      subpages[section] = fine || { shown, title, backText, problems };
    }
    report.maps_subpages = subpages;
    const moved: Record<string, string[]> = {
      "view-maps-regions": [
        "region-list", "publish-server-only", "publish-server-only-list", "catalog", "catalog-source", "catalog-choose",
        "catalog-apply", "catalog-hint",
      ],
      "view-maps-build": [
        "build", "build-pick", "build-name", "build-template", "build-template-hint", "build-estimate", "build-start",
        "build-hint",
      ],
      "view-maps-airspace": ["airspace-section", "airspace-countries", "airspace-update", "airspace-loaded", "airspace-results"],
    };
    const misplaced = Object.entries(moved).flatMap(([page, ids]) =>
      ids.filter((id) => !(document.getElementById(id) && el(page).contains(el(id)))),
    );
    report.maps_moved = misplaced.length === 0 || misplaced;

    // Leaving "Neue Karte bauen" ends choosing an area, by "‹ Karten" as by the rail.
    const mapStyle = () => (el("map-style") as HTMLSelectElement).value;
    await openSection("maps-build");
    clickElement(el("build-pick"));
    const styleDuringBackPick = mapStyle();
    clickElement(el("view-maps-build").querySelector<HTMLElement>("[data-back]")!);
    await until("back in maps", () => !el("view-maps").hidden);
    report.area_selection_stopped_by_back =
      !view.isDrawingArea() &&
      styleDuringBackPick === "online" &&
      mapStyle() !== "online" &&
      text("build-pick") === t("maps.build.pick");
    await openSection("maps-build");
    clickElement(el("build-pick"));
    const styleDuringPick = mapStyle();
    await openView("plan");
    report.area_selection_stopped =
      !view.isDrawingArea() && styleDuringPick === "online" && mapStyle() !== "online" && text("build-pick") === t("maps.build.pick");
    report.search_visible_in_plan = view.isLayerVisible("search");

    // The map menu opens over the map, clear of MapLibre's controls.
    clickElement(el("map-menu").querySelector("summary") as HTMLElement);
    const menu = el("map-menu").getBoundingClientRect();
    const nav = (document.querySelector(".maplibregl-ctrl-top-right") as HTMLElement).getBoundingClientRect();
    report.map_menu_clear = menu.right < nav.left || menu.bottom < nav.top;
    report.map_menu_has_style = el("map-menu").contains(el("map-style"));
    report.contrast_ok =
      contrast(getComputedStyle(el("view-title")).color, getComputedStyle(el("sidebar")).backgroundColor) >= 7;
    const ownership = [
      "picking_stopped",
      "search_hidden_outside_plan",
      "track_visible_in_tours",
      "track_hidden_outside_tours",
      "area_selection_stopped",
      "area_selection_stopped_by_back",
      "search_visible_in_plan",
      "map_menu_clear",
      "map_menu_has_style",
      "contrast_ok",
    ];
    const labels = JSON.stringify(report.rail_labels);
    report.ok =
      report.start_view === "tours" &&
      report.start_view_after_old_key === "tours" &&
      (labels === JSON.stringify(["Planen", "Touren", "Statistik", "Kreativ", "Fotos", "Ausrüstung", "Nachrichten", "Karten", "Einstellungen"]) ||
        labels === JSON.stringify(["Planen", "Touren", "Statistik", "Kreativ", "Fotos", "Packen", "Nachr.", "Karten", "Einstell."])) &&
      report.rail_labels_fit === true &&
      report.rail_width === 64 &&
      report.rail_account_hidden === true &&
      report.account_menu_gone === true &&
      JSON.stringify(report.maps_rows) === JSON.stringify(["Meine Karten", "Neue Karte bauen", "Lufträume"]) &&
      Object.values(subpages).every((v) => v === true) &&
      report.maps_moved === true &&
      report.pressed_colour_ok === true &&
      report.sidebar_default === SIDEBAR_DEFAULT &&
      report.sidebar_bad_value === SIDEBAR_DEFAULT &&
      Object.values(sidebar).every((v) => v === true) &&
      ownership.every((key) => report[key] === true) &&
      report.primary_per_view === true &&
      report.layout_at_widths === true &&
      Object.values(views).every((v) => v.shown && v.pressed === "true" && v.title !== "" && v.layout_problems.length === 0);
  } catch (e) {
    report.ok = false;
    report.error = String(e);
  }
  await api.probeReport(report);
}

/** Waits until the map has drawn what it was last asked to show. */
export async function idle(view: MapView): Promise<void> {
  await until("map at rest", () => !view.map.isMoving());
  await new Promise<void>((resolve) => {
    view.map.once("idle", () => resolve());
    view.map.triggerRepaint();
  });
}

/** Moves the real mouse over the map to this place. */
export async function hoverMapAt(view: MapView, at: { lat: number; lon: number }): Promise<void> {
  const canvas = view.map.getCanvas();
  const box = canvas.getBoundingClientRect();
  const { x, y } = view.map.project([at.lon, at.lat]);
  canvas.dispatchEvent(new MouseEvent("mousemove", { clientX: box.left + x, clientY: box.top + y, bubbles: true }));
  await sleep(100);
}

/**
 * Goes through the photos of the selected tour: filmstrip, large view beside
 * the map, paging, the hover window of the rest pin, clustering when zoomed
 * out, deleting and the keys.
 */
async function photosSelfTest(
  view: MapView,
  panel: ToursPanel,
  zip: string,
  report: Record<string, unknown>,
): Promise<boolean> {
  const el = (id: string) => document.getElementById(id) as HTMLElement;
  const strip = () => [...document.querySelectorAll<HTMLElement>("#filmstrip button[data-id]")];
  const detail = panel.selected();
  if (!detail) throw new Error("no tour selected");
  await idle(view);
  report.strip_shown = !el("filmstrip").hidden;
  report.strip_photos = strip().length;
  const own = tourPhotos(detail, []);
  const pins = pinsOf(detail, own);
  report.pins_grouped_rest = pins.length;
  report.pins_drawn = view.photoPinCount();
  clickElement(strip()[1]!);
  report.viewer_open = !el("photo-viewer").hidden;
  report.viewer_label = text("photo-title");
  report.strip_selected = strip()[1]?.classList.contains("selected") === true;
  report.viewer_details = text("photo-details");
  report.map_visible_beside_viewer =
    el("photo-viewer").getBoundingClientRect().left > el("map").getBoundingClientRect().left + 100;
  report.viewer_above_strip = el("photo-viewer").getBoundingClientRect().bottom <= el("filmstrip").getBoundingClientRect().top;
  clickElement(el("photo-next"));
  report.next_label = text("photo-title");
  // Hovering the rest pin with the real mouse shows both of its photos.
  const restPin = pins.find((pin) => pin.ids.length === 2);
  if (!restPin) throw new Error("no rest pin with two photos");
  await idle(view);
  await hoverMapAt(view, restPin);
  await until("hover window", () => !el("photo-hover").hidden, 3000).catch(() => undefined);
  report.hover_thumbs = document.querySelectorAll("#photo-hover:not([hidden]) img").length;
  report.hover_labels = [...document.querySelectorAll("#photo-hover figcaption")].map((c) => c.textContent);
  // So does a pin with a single photo.
  const singlePin = pins.find((pin) => pin.ids.length === 1);
  if (!singlePin) throw new Error("no pin with a single photo");
  await hoverMapAt(view, singlePin);
  await until(
    "hover window of one photo",
    () => document.querySelectorAll("#photo-hover:not([hidden]) img").length === 1,
    3000,
  ).catch(() => undefined);
  report.single_hover_labels = [...document.querySelectorAll("#photo-hover:not([hidden]) figcaption")].map(
    (c) => c.textContent,
  );
  report.single_hover_expected = [labelsOf(own).get(singlePin.ids[0]!)];
  const zoom = view.map.getZoom();
  view.map.zoomTo(9, { duration: 0 });
  await idle(view);
  report.pins_cluster_when_out = view.photoPinCount();
  // The hover window of a group stays inside the map, capped in size and scrolling.
  const cluster = view.map.queryRenderedFeatures({ layers: ["photo-pins"] })[0]?.geometry;
  if (cluster?.type !== "Point") throw new Error("no photo group drawn");
  const [clusterLon, clusterLat] = cluster.coordinates as [number, number];
  await hoverMapAt(view, { lat: clusterLat, lon: clusterLon });
  await until("group hover", () => document.querySelectorAll("#photo-hover:not([hidden]) img").length === 4, 3000).catch(
    () => undefined,
  );
  const hoverBox = el("photo-hover").getBoundingClientRect();
  const wrapBox = el("map-wrap").getBoundingClientRect();
  const hoverStyle = getComputedStyle(el("photo-hover"));
  report.group_hover_thumbs = document.querySelectorAll("#photo-hover:not([hidden]) img").length;
  report.group_hover_inside_map =
    hoverBox.left >= wrapBox.left && hoverBox.right <= wrapBox.right && hoverBox.top >= wrapBox.top && hoverBox.bottom <= wrapBox.bottom;
  report.group_hover_height = Math.round(hoverBox.height);
  report.group_hover_capped = hoverStyle.maxHeight !== "none" && hoverStyle.overflowY === "auto";
  view.map.zoomTo(zoom, { duration: 0 });
  // Deleting asks, then shows the next photo; strip and pins follow.
  const asked: string[] = [];
  panel.autoConfirm = (question) => {
    asked.push(question);
    return true;
  };
  const tabBefore = photosTab();
  const gridBefore = el("tab-photos").children.length;
  clickElement(el("photo-delete"));
  await until("deleted", () => strip().length === 3);
  report.delete_asked = asked;
  // The tab and its grid count one less.
  report.photos_tab_label_after_delete = [tabBefore, photosTab()];
  report.grid_tiles_after_delete = [gridBefore, el("tab-photos").children.length];
  report.after_delete_label = text("photo-title");
  report.after_delete_open = !el("photo-viewer").hidden;
  await idle(view);
  report.pins_after_delete = view.photoPinCount();
  // The pins and their numbers come back after the base map changes.
  await view.setBaseStyle("topo", null);
  await until("style loaded", () => view.map.isStyleLoaded() === true);
  await idle(view);
  report.pins_after_style_reload = view.photoPinCount();
  report.pin_numbers_after_style_reload = view.map.getLayer("photo-pins-count") !== undefined;
  // Keys page only while the view is open; Escape closes it.
  document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true }));
  report.arrow_left_label = text("photo-title");
  el("track-name").dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
  report.arrow_in_text_field_kept = text("photo-title") === report.arrow_left_label;
  // The arrows on the sidebar's grip size the sidebar and page nothing.
  const grip = el("sidebar-grip");
  grip.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true, cancelable: true }));
  grip.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true, cancelable: true }));
  report.arrow_on_grip_kept = text("photo-title") === report.arrow_left_label;
  // One Escape closes one thing: the tour's open menu first, the photo with the next.
  clickElement(el("track-more"));
  await until("menu of the tour", () => document.querySelector(".zg-menu") !== null);
  document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
  report.escape_closes_menu_only = document.querySelector(".zg-menu") === null && !el("photo-viewer").hidden;
  document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  report.escape_closed = el("photo-viewer").hidden;
  // Ticked tours show their photo pins too; a click on one selects that tour and opens the photo.
  const zugspitze = panel.selected()!;
  const gpx = zip.replace(/tours[\\/][^\\/]+$/, "gpx/synthetic_two_segments.gpx");
  await panel.importPaths([gpx]);
  const other = panel.selected();
  report.other_tour_selected = other !== null && other.record.id !== zugspitze.record.id;
  report.strip_of_other_tour = strip().length;
  const tick = () =>
    document.querySelector<HTMLInputElement>(`#track-list li[data-id="${zugspitze.record.id}"] input[type="checkbox"]`)!;
  // Ticked in the list, beside the other tour, which is opened again.
  await backToList();
  clickElement(tick());
  await until("tour ticked", () => tick().checked && view.tourCount() === 1);
  await openTour(other!.record.id);
  await until("ticked tour shown", () => view.tourCount() === 2);
  view.fitLine(zugspitze.line);
  await idle(view);
  report.pins_of_ticked_tour = view.photoPinCount();
  await backToList();
  clickElement(tick());
  await until("tour unticked", () => !tick().checked && view.tourCount() === 0);
  await idle(view);
  report.pins_after_untick = view.photoPinCount();
  clickElement(tick());
  await until("tour ticked again", () => tick().checked && view.tourCount() === 1);
  await openTour(other!.record.id);
  await until("ticked tour shown again", () => view.tourCount() === 2);
  view.fitLine(zugspitze.line);
  await idle(view);
  report.pins_after_tick_again = view.photoPinCount();
  const firstPin = pinsOf(zugspitze, tourPhotos(zugspitze, []))[0]!;
  const canvas = view.map.getCanvas();
  const canvasBox = canvas.getBoundingClientRect();
  const pinPoint = view.map.project([firstPin.lon, firstPin.lat]);
  const mouse = { clientX: canvasBox.left + pinPoint.x, clientY: canvasBox.top + pinPoint.y, bubbles: true, button: 0 };
  canvas.dispatchEvent(new MouseEvent("mousedown", { ...mouse, buttons: 1 }));
  canvas.dispatchEvent(new MouseEvent("mouseup", mouse));
  canvas.dispatchEvent(new MouseEvent("click", mouse));
  await until(
    "pin of ticked tour opened",
    () => panel.selected()?.record.id === zugspitze.record.id && !el("photo-viewer").hidden,
  );
  report.pin_selected_its_tour = panel.selected()?.record.id === zugspitze.record.id;
  report.pin_opened_label = text("photo-title");
  report.strip_after_pin = strip().length;
  document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  if (other) await api.trackDelete(other.record.id);
  await panel.refresh();
  const label = /^Foto \d · \d\d:\d\d$/;
  return (
    report.strip_shown === true &&
    report.strip_photos === 4 &&
    report.pins_grouped_rest === 3 &&
    report.pins_drawn === 3 &&
    report.viewer_open === true &&
    /^Foto 2 · \d\d:\d\d$/.test(report.viewer_label as string) &&
    report.strip_selected === true &&
    (report.viewer_details as string).includes(t("tours.rest")) &&
    report.map_visible_beside_viewer === true &&
    report.viewer_above_strip === true &&
    /^Foto 3 · /.test(report.next_label as string) &&
    label.test(report.next_label as string) &&
    report.hover_thumbs === 2 &&
    JSON.stringify(report.single_hover_labels) === JSON.stringify(report.single_hover_expected) &&
    report.pins_cluster_when_out === 1 &&
    asked.length === 1 &&
    asked[0] === t("photos.delete_confirm") &&
    /^Foto 3 · /.test(report.after_delete_label as string) &&
    report.after_delete_open === true &&
    report.pins_after_delete === 3 &&
    JSON.stringify(report.photos_tab_label_after_delete) === JSON.stringify(["Fotos (4)", "Fotos (3)"]) &&
    JSON.stringify(report.grid_tiles_after_delete) === JSON.stringify([5, 4]) &&
    report.pins_after_style_reload === 3 &&
    report.pin_numbers_after_style_reload === true &&
    /^Foto 2 · /.test(report.arrow_left_label as string) &&
    report.arrow_in_text_field_kept === true &&
    report.arrow_on_grip_kept === true &&
    report.escape_closes_menu_only === true &&
    report.group_hover_thumbs === 4 &&
    report.group_hover_inside_map === true &&
    (report.group_hover_height as number) <= 320 &&
    report.group_hover_capped === true &&
    report.other_tour_selected === true &&
    report.strip_of_other_tour === 0 &&
    report.pins_of_ticked_tour === 3 &&
    report.pins_after_untick === 0 &&
    report.pins_after_tick_again === 3 &&
    report.pin_selected_its_tour === true &&
    /^Foto 1 · \d\d:\d\d$/.test(report.pin_opened_label as string) &&
    report.strip_after_pin === 3 &&
    report.escape_closed === true
  );
}

/** Something to wait for until it is opened, to hold back an answer. */
export function gate(): { opened: Promise<void>; open: () => void } {
  let open = () => undefined as void;
  const opened = new Promise<void>((resolve) => {
    open = resolve;
  });
  return { opened, open };
}

/** Waits until an answer of the core fulfils `condition`. */
export async function untilCore(what: string, condition: () => Promise<boolean>, timeoutMs = 10_000): Promise<void> {
  const start = performance.now();
  while (!(await condition())) {
    if (performance.now() - start > timeoutMs) throw new Error(`timed out waiting for ${what}`);
    await sleep(100);
  }
}

/** Clicks the map with real mouse events at this place. */
export function clickMapAt(view: MapView, at: { lat: number; lon: number }, above = 0): void {
  const canvas = view.map.getCanvas();
  const box = canvas.getBoundingClientRect();
  const { x, y } = view.map.project([at.lon, at.lat]);
  const mouse = { clientX: box.left + x, clientY: box.top + y - above, bubbles: true, button: 0 };
  canvas.dispatchEvent(new MouseEvent("mousedown", { ...mouse, buttons: 1 }));
  canvas.dispatchEvent(new MouseEvent("mouseup", mouse));
  canvas.dispatchEvent(new MouseEvent("click", mouse));
}

/**
 * Loads the speech model through the settings from `OUTDOOR_WHISPER_MODEL_URL`
 * (a slow local server in the test): cancels a first download, then lets a
 * second one finish.
 */
async function modelDownloadCase(): Promise<Record<string, unknown>> {
  const el = (id: string) => document.getElementById(id) as HTMLElement;
  const result: Record<string, unknown> = {};
  await openSettingsPage("speech");
  result.download_shown = !el("whisper-download").hidden;
  result.cancel_hidden_before = el("whisper-cancel").hidden;
  clickElement(el("whisper-download"));
  await until("download running", () => !el("whisper-cancel").hidden && /[1-9]\d* %/.test(text("whisper-progress")));
  result.progress_text = text("whisper-progress");
  result.row_while_loading = text("settings-speech-value");
  clickElement(el("whisper-cancel"));
  await until("download cancelled", () => el("whisper-cancel").hidden && !el("whisper-download").hidden);
  result.model_after_cancel = (await api.whisperStatus()).model;
  clickElement(el("whisper-download"));
  await until("model loaded", () => !!el("whisper-download").hidden && !!el("whisper-cancel").hidden, 30_000);
  const status = await api.whisperStatus();
  result.model_after_download = status.model;
  result.speech_status = text("speech-status");
  result.ok =
    result.download_shown === true &&
    result.cancel_hidden_before === true &&
    /^wird geladen … \d+ %$/.test(result.row_while_loading as string) &&
    result.model_after_cancel === false &&
    status.model === true &&
    status.model_size_bytes > 0 &&
    !(result.speech_status as string).includes(t("speech.model_missing"));
  await openView("tours");
  return result;
}

/**
 * Goes through the notes of the selected tour: list, note pins, playing and
 * transcribing a voice note, deleting its audio, a new text note, saving and
 * deleting, then the speech settings. With no `whisper-cli` or no model it
 * checks instead that transcribing is greyed out and the settings say why. It
 * downloads a model only from this computer, never from the real address.
 */
async function notesSelfTest(
  view: MapView,
  panel: ToursPanel,
  notes: NotesTab,
  report: Record<string, unknown>,
): Promise<boolean> {
  const el = (id: string) => document.getElementById(id) as HTMLElement;
  const items = () => [...document.querySelectorAll<HTMLElement>("#note-list li[data-id]")];
  const voiceNote = () => document.querySelector<HTMLElement>('#note-list li[data-kind="voice"]')!;
  const textNote = () => document.querySelector<HTMLElement>('#note-list li[data-kind="text"]')!;
  /** The icons a line of the list shows. */
  const iconsOf = (li: HTMLElement) =>
    [...li.querySelectorAll<HTMLElement>("[data-icon]")]
      .filter((icon) => getComputedStyle(icon).display !== "none")
      .map((icon) => icon.dataset.icon)
      .join("+");
  /** The icons of the note pins drawn on the map. */
  const pinIcons = () =>
    view.map
      .queryRenderedFeatures({ layers: ["note-pins"] })
      .map((feature) => String(feature.properties.icon))
      .sort()
      .join(",");
  const transcribe = () => el("note-transcribe") as HTMLButtonElement;
  const area = () => el("note-text") as HTMLTextAreaElement;
  const asked: string[] = [];
  panel.autoConfirm = (question) => {
    asked.push(question);
    return true;
  };
  const detail = panel.selected();
  if (!detail) throw new Error("no tour selected");
  const status = await api.whisperStatus();
  const missing = status.program === null;
  let download: Record<string, unknown> | null = null;
  if (!missing && !status.model) {
    if (await invoke<boolean>("selftest_model_download")) download = await modelDownloadCase();
    report.model_download_case = download ?? "skipped: OUTDOOR_WHISPER_MODEL_URL is not a loopback address";
  }
  const canTranscribe = !missing && (await api.whisperStatus()).model;

  clickElement(el("tab-button-notes"));
  report.notes_tab_shown = !el("tab-notes").hidden;
  report.notes_listed = items().length;
  report.note_icons_svg = items().every((li) => li.querySelector(".icon svg") !== null);
  report.untranscribed_shown = (voiceNote()?.textContent ?? "").includes(t("notes.untranscribed"));
  report.icons_before = [iconsOf(voiceNote()), iconsOf(textNote())];
  // Notes with a place are pins with an icon above it; a click on one opens it in the list.
  view.fitLine(detail.line);
  await idle(view);
  report.note_pins = view.notePinCount();
  report.note_pin_icons = pinIcons();
  clickElement(el("tab-button-sections"));
  const located = notePins(detail).find((pin) => pin.id === textNote().dataset.id);
  if (!located) throw new Error("text note has no pin");
  clickMapAt(view, located, 26);
  await until("note opened from its pin", () => !el("note-editor").hidden, 3000).catch(() => undefined);
  report.pin_opened_note =
    !el("tab-notes").hidden && document.querySelector("#note-list li.selected")?.getAttribute("data-id") === located.id;
  report.pin_note_text = area().value;
  // A photo at the very place of a note can still be clicked, and so can the note.
  const photo = pinsOf(detail, tourPhotos(detail, []))[0]!;
  view.setNotePins([{ ...located, lat: photo.lat, lon: photo.lon }]);
  await idle(view);
  clickElement(voiceNote());
  clickMapAt(view, photo, 26);
  await until(
    "note above the photo opened",
    () => document.querySelector("#note-list li.selected")?.getAttribute("data-id") === located.id,
    3000,
  ).catch(() => undefined);
  report.note_above_photo_opened =
    document.querySelector("#note-list li.selected")?.getAttribute("data-id") === located.id && el("photo-viewer").hidden;
  clickMapAt(view, photo);
  await until("photo below the note opened", () => !el("photo-viewer").hidden, 3000).catch(() => undefined);
  report.photo_below_note_opened = !el("photo-viewer").hidden;
  document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  view.setNotePins(notePins(detail));
  view.fitLine(detail.line);
  await idle(view);
  // Typing in the editor does not page the photos.
  clickElement(document.querySelector<HTMLElement>("#filmstrip button[data-id]")!);
  const photoBefore = text("photo-title");
  area().dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
  report.arrow_in_note_kept = text("photo-title") === photoBefore && !el("photo-viewer").hidden;
  document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  // An edit is kept when another note is chosen without leaving the field first.
  area().value = "Blick auf den Eibsee und die Zugspitze";
  clickElement(voiceNote());
  const textId = located.id;
  await untilCore(
    "edit saved on switch",
    async () => (await api.trackDetail(detail.record.id)).media.find((m) => m.record.id === textId)?.record.text ===
      "Blick auf den Eibsee und die Zugspitze",
  );
  report.switch_saved = true;
  // The voice note plays from the media scheme.
  const audio = () => el("note-editor").querySelector("audio");
  await until("audio metadata", () => (audio()?.readyState ?? 0) >= 1 && (audio()?.duration ?? 0) > 0, 5000).catch(
    () => undefined,
  );
  report.audio_ready_state = audio()?.readyState ?? null;
  report.audio_duration = audio() ? Math.round(audio()!.duration * 10) / 10 : null;
  report.transcribe_enabled = !transcribe().disabled;
  report.transcribe_tooltip = transcribe().title;
  if (missing) {
    await openSettingsPage("speech");
    report.whisper_missing_case = {
      transcribe_disabled: transcribe().disabled,
      row_value: text("settings-speech-value"),
      speech_status: text("speech-status"),
      help_shown: !el("speech-help").hidden && text("speech-help").includes("BASE.md"),
      download_shown: !el("whisper-download").hidden,
    };
    report.settings_layout_problems = layoutProblems();
    await openView("tours");
  } else if (!canTranscribe) {
    await openSettingsPage("speech");
    const now = await api.whisperStatus();
    report.model_missing_case = {
      transcribe_disabled: transcribe().disabled,
      row_value: text("settings-speech-value"),
      speech_status: text("speech-status"),
      download_shown: !el("whisper-download").hidden,
      nothing_downloaded: !now.model && now.downloading === null,
    };
    report.settings_layout_problems = layoutProblems();
    await openView("tours");
  } else {
    // Busy and read-only at once, while the text typed before is still being saved.
    const answer = panel.autoConfirm;
    const realApi = { ...api };
    const saving = gate();
    const transcript = gate();
    const questions: string[] = [];
    let runs = 0;
    const busy = () => area().readOnly && transcribe().disabled;
    api.mediaSetText = async (id, value) => {
      await saving.opened;
      return realApi.mediaSetText(id, value);
    };
    api.mediaTranscribe = async (id) => {
      runs += 1;
      await transcript.opened;
      return (await realApi.trackDetail(detail.record.id)).media.find((m) => m.record.id === id)!;
    };
    let allow = false;
    panel.autoConfirm = (question) => {
      questions.push(question);
      return allow;
    };
    area().value = "Vorher getippt";
    area().dispatchEvent(new Event("input"));
    clickElement(transcribe());
    report.transcribe_busy_at_once = busy();
    transcribe().click();
    saving.open();
    await until("question before replacing the text", () => questions.length > 0, 3000).catch(() => undefined);
    await sleep(200);
    // "No" leaves the note as it was, to be edited again.
    report.transcribe_released_after_no = !area().readOnly && !transcribe().disabled && runs === 0;
    allow = true;
    clickElement(transcribe());
    (transcribe() as HTMLElement).dispatchEvent(new MouseEvent("click", { bubbles: true }));
    await until("transcription started", () => runs > 0, 3000).catch(() => undefined);
    await sleep(200);
    report.transcribe_once = runs === 1 && questions.length === 2 && busy();
    transcript.open();
    await until("released", () => !area().readOnly, 3000).catch(() => undefined);
    report.transcribe_kept_text = area().value === "Vorher getippt";
    await idle(view);
    report.note_pin_icons_typed = pinIcons();
    Object.assign(api, realApi);
    panel.autoConfirm = answer;
    area().value = "";
    area().dispatchEvent(new Event("change"));
    const voiceId = voiceNote().dataset.id;
    await untilCore(
      "text taken away again",
      async () => (await api.trackDetail(detail.record.id)).media.find((m) => m.record.id === voiceId)?.record.text === null,
    );
    await until("pin without text", () => pinIcons() === "text,voice", 3000).catch(() => undefined);
    report.note_pin_icons_emptied = pinIcons();

    clickElement(transcribe());
    await until("transcribed", () => area().value === "Abzweig zur Hütte ist zu.");
    report.transcribed_listed = (voiceNote()?.textContent ?? "").includes("Abzweig zur Hütte ist zu.");
    report.icons_transcribed = iconsOf(voiceNote());
    await until("pin with text", () => pinIcons() === "both,text", 3000).catch(() => undefined);
    report.note_pin_icons_transcribed = pinIcons();
    report.delete_audio_shown = !el("note-delete-audio").hidden;
    clickElement(el("note-delete-audio"));
    await until("audio gone", () => audio() === null);
    report.icons_without_audio = iconsOf(voiceNote());
    await idle(view);
    report.note_pin_icons_without_audio = pinIcons();
    report.transcribe_disabled_without_audio = transcribe().disabled;
    report.transcribe_tooltip_without_audio = transcribe().title;
    report.delete_audio_hidden_after = el("note-delete-audio").hidden;
    // Its text is all there is left of the note: it cannot be emptied.
    let sent = 0;
    api.mediaSetText = (id, value) => {
      sent += 1;
      return realApi.mediaSetText(id, value);
    };
    area().value = " ";
    area().dispatchEvent(new Event("change"));
    await sleep(300);
    report.last_text_kept =
      sent === 0 &&
      text("message").includes("braucht einen Text") &&
      (await api.trackDetail(detail.record.id)).media.find((m) => m.record.id === voiceId)?.record.text ===
        "Abzweig zur Hütte ist zu.";
    area().value = "Abzweig zur Hütte ist zu.";
    area().dispatchEvent(new Event("change"));
    Object.assign(api, realApi);
  }
  // A new note belongs to the section chosen in "Abschnitte" and opens in the editor.
  clickElement(el("tab-button-sections"));
  clickElement(document.querySelector<HTMLElement>('#tab-sections li[data-index="2"]')!);
  clickElement(el("tab-button-notes"));
  clickElement(el("note-new"));
  await until("new note", () => items().length === 3);
  report.new_note_text = area().value;
  const created = (await api.trackDetail(detail.record.id)).media.find((m) => m.record.text === t("notes.new_text"));
  report.new_note_section = created?.section ?? null;
  report.layout_problems_notes = layoutProblems();
  area().value = "Wasser an der Hütte";
  area().dispatchEvent(new Event("change"));
  await untilCore(
    "new note saved",
    async () => (await api.trackDetail(detail.record.id)).media.some((m) => m.record.text === "Wasser an der Hütte"),
  );
  await panel.select(panel.selected()!.record.id); // reload from the core
  report.note_saved = text("note-list").includes("Wasser an der Hütte");
  await idle(view);
  report.note_pins_after_new = view.notePinCount();
  // An edit is kept when the tour changes, and an unchanged text is not saved again.
  const recordOf = async () => (await api.trackDetail(detail.record.id)).media.find((m) => m.record.id === textId)!.record;
  clickElement(textNote());
  area().value = "Eibsee";
  await panel.select(null);
  await untilCore("edit saved on tour change", async () => (await recordOf()).text === "Eibsee");
  const revBefore = (await recordOf()).rev;
  await panel.select(detail.record.id);
  // Opened again, the tour shows its first tab.
  clickElement(el("tab-button-notes"));
  clickElement(textNote());
  report.tour_switch_saved = area().value === "Eibsee";
  area().dispatchEvent(new Event("change"));
  area().dispatchEvent(new Event("blur"));
  await sleep(500);
  report.unchanged_not_saved = (await recordOf()).rev === revBefore;
  // Typing without leaving the field is saved after a pause, not at every letter.
  const type = (value: string) => {
    area().value = value;
    area().dispatchEvent(new Event("input"));
  };
  type("Eibsee von");
  await sleep(600);
  type("Eibsee von oben");
  await sleep(600);
  report.not_saved_while_typing = (await recordOf()).rev === revBefore;
  await untilCore("typing saved after a pause", async () => (await recordOf()).text === "Eibsee von oben", 3000);
  report.typing_saved = (await recordOf()).rev === revBefore + 1;
  // An empty text note is neither saved nor complained about while typing.
  const messageBefore = text("message");
  type("");
  await sleep(1600);
  report.empty_not_saved = (await recordOf()).rev === revBefore + 1 && text("message") === messageBefore;
  // Closing the window does not wait for the pause.
  type("Eibsee mit Booten");
  const flushStart = performance.now();
  report.flush_result = await notes.flush(3000);
  report.flush_saved = (await recordOf()).text === "Eibsee mit Booten" && performance.now() - flushStart < 900;
  // Deleting asks first.
  const newItem = items().find((li) => (li.textContent ?? "").includes("Wasser an der Hütte"));
  if (newItem) clickElement(newItem);
  clickElement(el("note-delete"));
  await until("note deleted", () => items().length === 2);
  report.notes_asked = asked;
  report.editor_closed_after_delete = el("note-editor").hidden;
  // The speech recognition settings.
  await openSettingsPage("speech");
  report.speech_status = text("speech-status");
  report.speech_row_value = text("settings-speech-value");
  report.speech_title = text("view-title");
  const language = el("whisper-language") as HTMLSelectElement;
  language.value = "auto";
  language.dispatchEvent(new Event("change"));
  await untilCore("language saved", async () => (await api.whisperStatus()).language === "auto");
  language.value = "de";
  language.dispatchEvent(new Event("change"));
  await untilCore("language back", async () => (await api.whisperStatus()).language === "de");
  report.language_saved = true;
  report.settings_layout_problems ??= layoutProblems();
  await openView("tours");

  const common =
    report.notes_tab_shown === true &&
    report.notes_listed === 2 &&
    report.note_icons_svg === true &&
    report.untranscribed_shown === true &&
    JSON.stringify(report.icons_before) === JSON.stringify(["voice", "text"]) &&
    report.note_pins === 2 &&
    report.note_pin_icons === "text,voice" &&
    report.note_above_photo_opened === true &&
    report.photo_below_note_opened === true &&
    report.pin_opened_note === true &&
    report.pin_note_text === "Blick auf den Eibsee" &&
    report.arrow_in_note_kept === true &&
    report.switch_saved === true &&
    (report.audio_ready_state as number) >= 1 &&
    (report.audio_duration as number) > 0 &&
    report.new_note_text === t("notes.new_text") &&
    report.new_note_section === 2 &&
    (report.layout_problems_notes as string[]).length === 0 &&
    report.note_saved === true &&
    report.note_pins_after_new === 2 &&
    report.tour_switch_saved === true &&
    report.unchanged_not_saved === true &&
    report.not_saved_while_typing === true &&
    report.typing_saved === true &&
    report.empty_not_saved === true &&
    report.flush_result === "saved" &&
    report.flush_saved === true &&
    asked.length === (canTranscribe ? 2 : 1) &&
    asked[asked.length - 1] === t("notes.delete_confirm") &&
    report.editor_closed_after_delete === true &&
    report.speech_title === t("title.speech") &&
    report.language_saved === true &&
    (report.settings_layout_problems as string[]).length === 0 &&
    (download === null || download.ok === true);
  if (missing) {
    const c = report.whisper_missing_case as Record<string, unknown>;
    return (
      common &&
      report.transcribe_enabled === false &&
      report.transcribe_tooltip !== "" &&
      c.transcribe_disabled === true &&
      (c.speech_status as string).includes("nicht gefunden") &&
      c.row_value === "whisper-cli fehlt" &&
      c.help_shown === true
    );
  }
  if (!canTranscribe) {
    const c = report.model_missing_case as Record<string, unknown>;
    return (
      common &&
      report.transcribe_enabled === false &&
      report.transcribe_tooltip === t("error.whisper_model_missing") &&
      c.transcribe_disabled === true &&
      (c.speech_status as string).includes(t("speech.model_missing")) &&
      c.row_value === "Modell fehlt" &&
      c.download_shown === true &&
      c.nothing_downloaded === true
    );
  }
  return (
    common &&
    report.speech_row_value === "bereit" &&
    report.transcribe_enabled === true &&
    report.transcribe_busy_at_once === true &&
    report.transcribe_released_after_no === true &&
    report.transcribe_once === true &&
    report.transcribe_kept_text === true &&
    report.last_text_kept === true &&
    report.transcribed_listed === true &&
    report.icons_transcribed === "voice+text" &&
    report.icons_without_audio === "text" &&
    report.note_pin_icons_typed === "both,text" &&
    report.note_pin_icons_emptied === "text,voice" &&
    report.note_pin_icons_transcribed === "both,text" &&
    report.note_pin_icons_without_audio === "text,text" &&
    report.delete_audio_shown === true &&
    asked[0] === t("notes.delete_audio.confirm") &&
    report.transcribe_disabled_without_audio === true &&
    report.transcribe_tooltip_without_audio !== "" &&
    report.delete_audio_hidden_after === true &&
    (report.speech_status as string).includes(status.program!)
  );
}

/**
 * Types into a note and closes the window before the typing pause is over.
 * There is no report at the end: the process must exit by itself, and the
 * caller reads the text from the database. `spec` is `<zip>;<mode>`:
 *  - saved: the window closes once the text is saved.
 *  - recording: the same while a recording runs.
 *  - hang: the save never returns; the window closes after a bounded wait.
 *  - fail: the save fails; the first try keeps the window open and says so, the
 *    second one, after more than the limit for an answer, closes it.
 *  - again: every save fails. A new edit after the first failure, and one
 *    after a successful save, hold the window open once more each; trying
 *    again without one closes it.
 *  - blocked: the page blocks for good before the first of several close
 *    requests; the window closes by itself. A build that never ends runs
 *    meanwhile, to see it cleaned up; it needs OUTDOOR_BUILD_SCRIPT set to
 *    fake-build.sh.
 *  - wait: goes on typing until the window is closed from outside.
 *  - flight: the same as saved, but with a takeoff site and a name that are
 *    typed for a new flight by hand.
 *  - flight_fail: the same as fail, with only the takeoff site.
 *  - flight_times: corrected times that were typed, but not applied, in a
 *    flight that is not open any more hold the window open once. A new edit
 *    does so once more, then the next try closes it; the stored times stay.
 */
async function closeSelfTest(panel: ToursPanel, spec: string): Promise<void> {
  const log = (what: string, value: unknown = "") => api.log("info", `close: ${what} ${JSON.stringify(value)}`);
  const [zip = "", mode = "saved"] = spec.split(";");
  const area = document.getElementById("note-text") as HTMLTextAreaElement;
  const type = (value: string) => {
    area.value = value;
    area.dispatchEvent(new Event("input"));
  };
  const close = (afterMs = [0]) => invoke<void>("selftest_close_window", { afterMs });
  try {
    if (mode === "recording") {
      await api.locationStartReplay(zip.replace(/tours[\\/][^\\/]+$/, "gpx/real/tour_sylvensteinsee.gpx"), 100);
      await api.recordingStart("bike");
      await untilCore("recorded points", async () => (await api.recordingState()).line.flat().length > 20);
    }
    await openView("tours");
    if (mode === "flight_times") {
      await panel.importPaths([zip.replace(/tours[\\/][^\\/]+$/, "flights/gaggle.igc")]);
      const id = panel.selected()!.record.id;
      const times = async () =>
        (await api.trackDetail(id)).flight!.recordings.map(({ start_ms, end_ms }) => [start_ms, end_ms].join());
      log("stored before", await times());
      const start = document.getElementById("recording-start") as HTMLInputElement;
      const heldOpen = async (value: string) => {
        await panel.select(id);
        start.value = value;
        start.dispatchEvent(new Event("input"));
        await panel.select(null);
        document.getElementById("message")!.textContent = "";
        await close();
        const message = t("close.times", { names: panel.titleOf(id)! });
        await until("the times are named", () => text("message") === message, 5000);
        await sleep(1000);
        log("still open", { value, message: text("message") });
      };
      await heldOpen("12:00:01");
      await heldOpen("12:00:02");
      log("closing without a new edit", await times());
      await close();
      return;
    }
    if (mode === "flight" || mode === "flight_fail") {
      clickElement(document.getElementById("flight-add")!);
      clickElement(document.getElementById("flight-new-save")!);
      await until("flight open", () => panel.selected()?.flight?.by_hand === true);
      if (mode === "flight_fail") api.flightChange = () => Promise.reject({ code: "storage", message: "self-test" });
      const site = document.getElementById("flight-takeoff-site") as HTMLInputElement;
      site.focus();
      site.value = "Beim Schließen getippt";
      site.dispatchEvent(new Event("input"));
      if (mode === "flight") {
        const name = document.getElementById("track-name") as HTMLInputElement;
        name.focus();
        name.value = "Beim Schließen benannt";
        name.dispatchEvent(new Event("input"));
      }
      log("first attempt");
      await close();
      if (mode === "flight") return;
      await until("the failure is shown", () => text("message") === t("close.failed"), 5000);
      await sleep(7000);
      log("still open 7 s after the failure was shown", { message: text("message"), text: site.value });
      await close();
      return;
    }
    await panel.importPaths([zip]);
    clickElement(document.getElementById("tab-button-notes")!);
    clickElement(document.querySelector<HTMLElement>('#note-list li[data-kind="text"]')!);
    if (mode === "hang") api.mediaSetText = () => new Promise(() => undefined);
    if (mode === "fail") api.mediaSetText = () => Promise.reject({ code: "storage", message: "self-test" });
    if (mode === "wait") {
      for (let n = 1; ; n++) {
        type(`Beim Schließen getippt ${n}`);
        log("typed", n);
        await sleep(300);
      }
    }
    if (mode === "blocked") {
      void api.regionBuildStart({
        name: "hang",
        bbox: [11.54, 47.57, 11.56, 47.58],
        id: null,
        refresh: false,
        template: null,
      });
      await untilCore("build running", async () => (await api.regionBuildCheck()).running !== null);
      await sleep(1000);
      await close([1000, 3000, 5000]);
      log("blocking the page");
      await sleep(300);
      for (;;);
    }
    if (mode === "again") {
      const save = api.mediaSetText;
      const heldOpen = async (value: string) => {
        api.mediaSetText = () => Promise.reject({ code: "storage", message: "self-test" });
        document.getElementById("message")!.textContent = "";
        type(value);
        await close();
        await until("the failure is shown", () => text("message") === t("close.failed"), 5000);
        await sleep(1000);
        log("still open", value);
      };
      await heldOpen("Erster Text");
      await heldOpen("Zweiter Text");
      api.mediaSetText = save;
      area.dispatchEvent(new Event("change"));
      const saved = async () =>
        (await api.trackDetail(panel.selected()!.record.id)).media.some((m) => m.record.text === "Zweiter Text");
      await untilCore("second text saved", saved);
      await heldOpen("Dritter Text");
      log("closing without a new edit");
      await close();
      return;
    }
    type("Beim Schließen getippt");
    log("first attempt");
    await close();
    if (mode !== "fail") return;
    await until("the failure is shown", () => text("message") === t("close.failed"), 5000);
    await sleep(7000);
    log("still open 7 s after the failure was shown", { message: text("message"), text: area.value });
    await close();
  } catch (e) {
    await api.probeReport({ ok: false, error: String(e), message: text("message") });
  }
}

/**
 * Importing with failures, deleting tours and what happens when answers come
 * late or in another order. Answers are held back on purpose, and calls that
 * must not happen are caught. Leaves the tour of the package selected and
 * returns the id of a second one, which has photos. Every check is in
 * `report.checks`: `true`, or what went wrong.
 */
async function tourChecks(
  view: MapView,
  panel: ToursPanel,
  notes: NotesTab,
  zip: string,
  report: Record<string, unknown>,
): Promise<string> {
  const el = (id: string) => document.getElementById(id) as HTMLElement;
  const area = () => el("note-text") as HTMLTextAreaElement;
  const row = (id: string) => document.querySelector<HTMLElement>(`#track-list li[data-id="${id}"]`);
  const tick = (id: string) => row(id)!.querySelector<HTMLInputElement>('input[type="checkbox"]')!;
  const strip = () => [...document.querySelectorAll<HTMLElement>("#filmstrip button[data-id]")];
  const fixture = (path: string) => zip.replace(/tours[\\/][^\\/]+$/, path);
  const media = async (id: string) => (await real.trackDetail(id)).media;
  const type = (value: string) => {
    area().value = value;
    area().dispatchEvent(new Event("input"));
  };
  const real = { ...api };
  const checks: Record<string, unknown> = {};
  report.checks = checks;
  let asked: string[] = [];
  const answer = (yes: boolean) => {
    asked = [];
    panel.autoConfirm = (question) => {
      asked.push(question);
      return yes;
    };
  };
  const check = async (name: string, run: () => Promise<unknown>) => {
    answer(true);
    try {
      checks[name] = await run();
    } catch (e) {
      checks[name] = String(e);
    }
    Object.assign(api, real);
  };
  /** Catches deleting and renaming; returns the calls. */
  const catchChanges = () => {
    const calls: string[] = [];
    api.trackDelete = async (id) => void calls.push(`delete ${id}`);
    api.trackRename = async (id) => void calls.push(`rename ${id}`);
    return calls;
  };
  const newTour = async (file: string) => (await real.trackImportGpx(file, "hike", "default", null)).imported[0]!.id;
  const home = panel.selected()!.record.id;

  await check("bad_file_keeps_the_good_one", async () => {
    await panel.importPaths([await gpxFile(3), fixture("tours/broken.zip")]).catch(() => undefined);
    const shown = panel.selected()?.record.id;
    return (
      (shown !== undefined && shown !== home && row(shown) !== null && text("message").includes("broken.zip")) ||
      text("message")
    );
  });
  const second = (await real.tracksList()).find((track) => track.id !== home)!.id;
  await panel.refresh();
  await panel.select(second);

  await check("failed_and_skipped_photos_named", async () => {
    await panel.importPaths([
      fixture("tours/src/missing.jpg"),
      fixture("tours/src/a.jpg"),
      fixture("README.md"),
    ]);
    const message = text("message");
    const named = ["missing.jpg", "README.md"].every((name) => message.includes(name));
    return (named && !message.includes("a.jpg") && (await media(second)).length === 1) || message;
  });

  await check("many_names_are_shortened", async () => {
    await panel.importPaths(Array.from({ length: 30 }, (_, i) => fixture(`tours/src/missing-${i}.jpg`))).catch(() => undefined);
    const message = text("message");
    return (message.includes("30") && message.includes("missing-0.jpg") && !message.includes("missing-29.jpg")) || message;
  });

  await check("heic_shown_whole", async () => {
    // The full picture takes the place of the small one.
    const image = () => el("photo-image") as HTMLImageElement;
    await panel.importPaths([fixture("heic/tiled-rotated.heic"), fixture("heic/broken-too-large.heic")]);
    await until("HEIC in the strip", () => strip().length === 3);
    const thumb = strip()[1]!.querySelector("img")!;
    await until("thumbnail", () => thumb.naturalHeight > 0);
    clickElement(strip()[1]!);
    await until("HEIC picture", () => image().naturalHeight === 144);
    const whole = [image().naturalWidth, image().naturalHeight, thumb.naturalHeight];
    clickElement(strip()[2]!);
    await until("word of the broken one", () => !el("photo-gone").hidden);
    const broken = !el("photo-image").hidden;
    clickElement(el("photo-close"));
    return (whole.join() === "100,144,240" && !broken) || { whole, broken };
  });

  await check("imports_do_not_mix", async () => {
    const gpx = await gpxFile(4);
    const held = gate();
    const order: string[] = [];
    api.trackImportGpx = async (...file) => {
      order.push("tour");
      await held.opened;
      const result = await real.trackImportGpx(...file);
      order.push("tour done");
      return result;
    };
    api.tourAddPhotos = (track, ...rest) => {
      order.push(`photo for ${track === second ? "the tour shown then" : "another tour"}`);
      return real.tourAddPhotos(track, ...rest);
    };
    const first = panel.importPaths([gpx]);
    const next = panel.importPaths([fixture("tours/src/b.jpg")]);
    await sleep(300);
    held.open();
    await Promise.all([first, next]);
    const other = panel.selected()!.record.id;
    const message = text("message");
    const added = other !== second && (await media(other)).length === 0 && (await media(second)).length === 4;
    if (other !== second) await real.trackDelete(other);
    await panel.refresh();
    await panel.select(second);
    const right = order.join() === "tour,tour done,photo for the tour shown then";
    return (right && added && message.includes(t("tracks.imported.one")) && message.includes("1 neue")) || { order, added, message };
  });

  const [third, fourth] = [await newTour(await gpxFile(5)), await newTour(await gpxFile(6))];
  for (const id of [third, fourth]) await real.noteAdd(id, null, "Alter Text");
  await real.tourAddPhotos(fourth, [fixture("tours/src/c.jpg")], 0, null);
  await panel.refresh();
  /** Holds back the next details of this tour after they were read. */
  const holdDetail = (tour: string) => {
    const held = gate();
    const state = { waiting: false, release: held.open };
    api.trackDetail = async (id) => {
      const detail = await real.trackDetail(id);
      if (id === tour && !state.waiting) {
        state.waiting = true;
        await held.opened;
      }
      return detail;
    };
    return state;
  };

  await check("late_line_of_unticked_tour_ignored", async () => {
    // Ticks are in the list.
    await backToList();
    const shown = view.tourCount();
    const held = holdDetail(third);
    clickElement(tick(third));
    await until("details asked for", () => held.waiting);
    clickElement(tick(third));
    await sleep(100);
    const before = view.tourCount();
    held.release();
    await sleep(200);
    return (before === shown && view.tourCount() === shown) || [shown, before, view.tourCount()];
  });

  await check("late_details_keep_new_text", async () => {
    const held = holdDetail(fourth);
    clickElement(tick(fourth));
    await until("details asked for", () => held.waiting);
    await openTour(fourth);
    await until("tour shown", () => panel.selected()?.record.id === fourth);
    await sleep(200);
    held.release();
    await sleep(200);
    clickElement(el("tab-button-notes"));
    clickElement(document.querySelector<HTMLElement>("#note-list li[data-id]")!);
    area().value = "Neuer Text";
    area().dispatchEvent(new Event("change"));
    await untilCore("saved", async () => (await media(fourth)).some((m) => m.record.text === "Neuer Text"));
    await sleep(200);
    const shown = panel.selected()!.media.find((m) => m.record.kind === "text")?.record.text;
    const result = [text("note-list").includes("Neuer Text"), area().value === "Neuer Text", shown === "Neuer Text"];
    return result.every((ok) => ok) || result;
  });

  await panel.select(second);
  /** "Löschen" of the open tour, clicked by a script while no tour is shown: nothing may happen. */
  const deleteHidden = () => {
    el("track-more").click();
    document.querySelector<HTMLElement>('.zg-menu [data-action="delete"]')?.click();
    return document.querySelector(".zg-menu") === null;
  };
  await check("old_tour_unusable_while_another_loads", async () => {
    const calls = catchChanges();
    const held = holdDetail(third);
    await backToList();
    clickElement(row(third)!.querySelector<HTMLElement>(".zg-list-title")!);
    await until("details asked for", () => held.waiting);
    const hidden = [el("track-detail").hidden, panel.selected() === null, el("filmstrip").hidden, deleteHidden()];
    (el("track-name") as HTMLInputElement).value = "Falscher Name";
    // As typing does: the page counts a name as typed by its `input` event.
    el("track-name").dispatchEvent(new Event("input", { bubbles: true }));
    el("track-name").dispatchEvent(new Event("change"));
    await sleep(200);
    const during = [...calls, ...asked];
    held.release();
    await sleep(300);
    return (hidden.every((ok) => ok) && during.length === 0) || { hidden, during };
  });
  Object.assign(api, real);
  await panel.refresh();
  await panel.select(second);

  await check("old_tour_unusable_if_loading_fails", async () => {
    const calls = catchChanges();
    api.trackDetail = (id) =>
      id === third ? Promise.reject({ code: "storage", message: "self-test" }) : real.trackDetail(id);
    await backToList();
    clickElement(row(third)!.querySelector<HTMLElement>(".zg-list-title")!);
    await until("failure shown", () => text("message").includes("self-test"));
    const hidden = [el("track-detail").hidden, panel.selected() === null, el("filmstrip").hidden, deleteHidden()];
    await sleep(200);
    return (hidden.every((ok) => ok) && calls.length + asked.length === 0) || { hidden, calls, asked };
  });
  Object.assign(api, real);
  await panel.refresh();
  await panel.select(second);

  await check("delete_means_the_tour_asked_about", async () => {
    const calls = catchChanges();
    panel.autoConfirm = (question) => {
      asked.push(question);
      void panel.select(third);
      return true;
    };
    deleteInMenu();
    await until("deleted", () => calls.length > 0);
    await until("other tour shown", () => panel.selected()?.record.id === third, 3000).catch(() => undefined);
    const right = asked.length === 1 && calls.join() === `delete ${second}` && !el("track-detail").hidden;
    return right || { asked, calls };
  });

  await check("delete_question", async () => {
    const calls = catchChanges();
    const questions: string[] = [];
    for (const id of [home, second, third, fourth]) {
      await panel.select(id);
      answer(false);
      deleteInMenu();
      await sleep(100);
      questions.push(...asked.map((question) => question.replace(/^„.*“/, (name) => (id === home ? name : "T"))));
    }
    const kept = (await media(home)).length === 5 && [home, second, third, fourth].every((id) => row(id) !== null);
    const right =
      questions.join("|") ===
      [
        "„Zugspitze mini“ mit allem Inhalt löschen? Die Tour enthält 3 Fotos und 2 Notizen.",
        "T mit allem Inhalt löschen? Die Tour enthält 4 Fotos und keine Notizen.",
        "T mit allem Inhalt löschen? Die Tour enthält keine Fotos und 1 Notiz.",
        "T mit allem Inhalt löschen? Die Tour enthält 1 Foto und 1 Notiz.",
      ].join("|");
    return (right && kept && calls.length === 0) || { questions, kept, calls };
  });

  await check("delete_question_after_rename", async () => {
    await panel.select(third);
    (el("track-name") as HTMLInputElement).value = "Neuer Name";
    // As typing does: the page counts a name as typed by its `input` event.
    el("track-name").dispatchEvent(new Event("input", { bubbles: true }));
    el("track-name").dispatchEvent(new Event("change"));
    await until("renamed", () => row(third)!.textContent!.includes("Neuer Name"));
    answer(false);
    deleteInMenu();
    await sleep(100);
    return (asked.length === 1 && asked[0]!.startsWith("„Neuer Name“")) || asked;
  });

  await panel.refresh();
  await check("delete_waits_for_note_saves", async () => {
    const order: string[] = [];
    await panel.select(fourth);
    clickElement(el("tab-button-notes"));
    clickElement(document.querySelector<HTMLElement>("#note-list li[data-id]")!);
    api.mediaSetText = async (id, value) => {
      order.push("saving");
      await sleep(400);
      const saved = await real.mediaSetText(id, value);
      order.push("saved");
      return saved;
    };
    api.trackDelete = (id) => {
      order.push("delete");
      // Typed while it is being deleted: must not be saved or kept any more.
      type("Zu spät getippt");
      return real.trackDelete(id);
    };
    type("Letzter Text");
    deleteInMenu();
    await until("tour deleted", () => row(fourth) === null, 5000);
    await sleep(1500);
    const flushed = await notes.flush(1000);
    const right = order.join() === "saving,saved,delete" && flushed === "saved" && !text("message").includes("Speicher");
    return (right && panel.selected() === null) || { order, flushed, message: text("message") };
  });

  await check("failed_edit_goes_with_its_tour", async () => {
    await panel.select(third);
    clickElement(el("tab-button-notes"));
    clickElement(document.querySelector<HTMLElement>("#note-list li[data-id]")!);
    api.mediaSetText = () => Promise.reject({ code: "storage", message: "self-test" });
    type("Nicht zu speichern");
    const before = await notes.flush(1000);
    deleteInMenu();
    await until("tour deleted", () => row(third) === null, 5000);
    const after = await notes.flush(1000);
    return (before === "failed" && after === "saved") || { before, after };
  });

  await panel.select(home);
  await check("viewer_icons", async () => {
    clickElement(strip()[0]!);
    const buttons = ["photo-close", "photo-prev", "photo-delete", "photo-next"].map(el);
    const wrong = buttons.filter(
      (button) => !button.querySelector("svg") || button.textContent?.trim() !== "" || !button.getAttribute("aria-label"),
    );
    clickElement(el("photo-close"));
    return wrong.length === 0 || wrong.map((button) => button.id);
  });

  await check("late_photo_stays_out_of_other_views", async () => {
    const held = gate();
    let waiting = false;
    // Nothing is deleted; the next photo is to open once this is over.
    api.mediaDelete = async () => {
      waiting = true;
      await held.opened;
    };
    clickElement(strip()[0]!);
    await sleep(700);
    clickElement(el("photo-delete"));
    await until("photo being deleted", () => waiting);
    await openView("plan");
    const before = view.map.getCenter();
    held.open();
    await sleep(900);
    const after = view.map.getCenter();
    const closed = el("photo-viewer").hidden;
    await openView("tours");
    const still = before.lng === after.lng && before.lat === after.lat;
    if (!el("photo-viewer").hidden) clickElement(el("photo-close"));
    return (closed && still) || { closed, before, after };
  });

  await check("many_gpx_files", () => manyGpxFiles(panel));
  await panel.select(home);

  // Last, as a queue that does not recover loses every later edit.
  await check("save_queue_recovers", async () => {
    clickElement(el("tab-button-notes"));
    clickElement(document.querySelector<HTMLElement>('#note-list li[data-kind="text"]')!);
    const hidden = notes as unknown as { render: () => void };
    hidden.render = () => {
      throw new Error("self-test: the page cannot be updated");
    };
    type("Mit kaputter Anzeige");
    let flushed = "";
    try {
      flushed = await notes.flush(1000).catch(String);
    } finally {
      Reflect.deleteProperty(hidden, "render");
    }
    const saved = async (value: string) => (await media(home)).some((m) => m.record.text === value);
    const first = await saved("Mit kaputter Anzeige");
    type("Danach getippt");
    await untilCore("later edit saved", () => saved("Danach getippt"), 3000);
    return (flushed === "saved" && first) || { flushed, first };
  });
  return second;
}

/** The colour of the map `dx` pixels right of a place. */
async function mapPixel(view: MapView, at: { lat: number; lon: number }, dx: number): Promise<number[]> {
  const canvas = view.map.getCanvas();
  const copy = document.createElement("canvas");
  copy.width = canvas.width;
  copy.height = canvas.height;
  const context = copy.getContext("2d")!;
  // The drawing buffer is only readable while a frame is being presented.
  await new Promise<void>((resolve) => {
    view.map.once("render", () => {
      context.drawImage(canvas, 0, 0);
      resolve();
    });
    view.map.triggerRepaint();
  });
  const scale = canvas.width / canvas.clientWidth;
  const { x, y } = view.map.project([at.lon, at.lat]);
  return [...context.getImageData(Math.floor((x + dx) * scale), Math.floor(y * scale), 1, 1).data].slice(0, 3);
}

/** Runs named checks, each `true` or what was found instead, and collects them in `results`. */
export function checksInto(results: Record<string, unknown>) {
  return async (name: string, run: () => Promise<unknown>) => {
    try {
      results[name] = await run();
    } catch (e) {
      results[name] = String(e);
    }
  };
}

/**
 * The colours of the tours: how they are given out, in the list, on the map
 * with the white casing, and in the legend.
 */
async function tourColorsSelfTest(
  view: MapView,
  panel: ToursPanel,
  report: Record<string, unknown>,
): Promise<boolean> {
  const results: Record<string, unknown> = {};
  report.colors = results;
  const check = checksInto(results);
  const C = TICKED_TOUR_COLORS;
  const rgb = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
  const home = panel.selected()!;

  await check("colors_rules", async () => {
    const colors = new TickedColors();
    const ids = C.map((_, i) => `t${i}`);
    ids.forEach((id) => colors.add(id));
    const found: unknown[] = [ids.every((id, i) => colors.get(id) === C[i])];
    colors.add("t0");
    colors.add("extra");
    found.push(colors.get("t0") === C[0] && colors.get("extra") === C[0]);
    colors.add("more");
    found.push(colors.get("more") === C[1]);
    colors.remove("t2");
    found.push(colors.get("t2") === undefined);
    colors.add("again");
    found.push(colors.get("again") === C[2]);
    found.push(C.length >= 5 && new Set(C).size === C.length && !C.includes(SELECTED_TOUR_COLOR));
    return found.every((ok) => ok === true) || found;
  });

  await check("colors_in_list", async () => {
    const item = (id: string) => document.querySelector<HTMLElement>(`#track-list li[data-id="${id}"]`)!;
    const tick = (id: string) => item(id).querySelector<HTMLInputElement>('input[type="checkbox"]')!;
    const has = (id: string, hex: string) =>
      getComputedStyle(tick(id)).accentColor.replace(/\s/g, "") === `rgb(${rgb(hex).join(",")})`;
    const choose = async (id: string) => {
      await openTour(id);
      await until("tour selected", () => panel.selected()?.record.id === id);
    };
    /** Ticks are set in the list, with no tour open. */
    const set = async (id: string, on: boolean) => {
      await backToList();
      if (tick(id).checked === on) return;
      const count = view.tourCount();
      clickElement(tick(id));
      await until("tour drawn or taken away", () => tick(id).checked === on && view.tourCount() === count + (on ? 1 : -1));
    };
    const a = home.record.id;
    const found: unknown[] = [];
    await panel.importPaths([await gpxFile(1)]);
    let b = panel.selected()!.record.id;
    try {
      await set(a, false);
      await set(b, false);
      // Only selecting takes no colour.
      for (const id of [b, a, b]) {
        await choose(id);
        found.push(has(id, SELECTED_TOUR_COLOR));
      }
      await set(a, true);
      found.push(has(a, C[0]!));
      await choose(a);
      found.push(has(a, SELECTED_TOUR_COLOR));
      await choose(b);
      found.push(has(a, C[0]!));
      await set(a, false);
      await set(b, true);
      found.push(has(b, C[0]!));
      // A deleted tour gives its colour back.
      await api.trackDelete(b);
      await panel.refresh();
      await panel.importPaths([await gpxFile(2)]);
      b = panel.selected()!.record.id;
      await set(b, true);
      found.push(has(b, C[0]!));
    } finally {
      await api.trackDelete(b);
      await panel.refresh();
      await panel.select(a);
    }
    return found.every((ok) => ok === true) || found;
  });

  await check("colors_on_map", async () => {
    view.highlightSection(null);
    view.setPhotoPins([]);
    view.setNotePins([]);
    const near = (pixel: number[], hex: string) => pixel.every((value, i) => Math.abs(value - rgb(hex)[i]!) <= 6);
    const segment = home.line.find((points) => points.length > 1 && points[0]![1] !== points.at(-1)![1])!;
    const [first, second] = [segment[0]!, segment[1]!];
    const at = { lon: (first[0] + second[0]) / 2, lat: (first[1] + second[1]) / 2 };
    const selected = { id: "a", color: SELECTED_TOUR_COLOR, selected: true, line: home.line };
    const other = { id: "b", color: C[0]!, selected: false, line: home.line };
    view.fitLine(home.line);
    await idle(view);
    view.setTours([selected, other]);
    await idle(view);
    const centre = await mapPixel(view, at, 0);
    const edge = await mapPixel(view, at, (TOUR_WIDTHS.selected.line + TOUR_WIDTHS.selected.casing) / 4);
    view.setTours([other]);
    await idle(view);
    const alone = await mapPixel(view, at, 0);
    await panel.reload();
    const rim = (widths: { line: number; casing: number }) => widths.casing - widths.line;
    const ok =
      near(centre, SELECTED_TOUR_COLOR) &&
      edge.every((value) => value >= 245) &&
      near(alone, C[0]!) &&
      rim(TOUR_WIDTHS.other) > 0 &&
      rim(TOUR_WIDTHS.selected) > rim(TOUR_WIDTHS.other);
    return ok || { centre, edge, alone };
  });

  await check("casing_layers", async () => {
    const found: unknown[] = [];
    const look = () => {
      const ids = view.map.getStyle().layers.map((layer) => layer.id);
      const inOrder = (...names: string[]) =>
        names.every((name, i) => ids.includes(name) && (i === 0 || ids.indexOf(names[i - 1]!) < ids.indexOf(name)));
      found.push(
        inOrder("tours-casing", "tours", "tour-highlight-line", "note-stems", "photo-pins", "note-pins") &&
          inOrder("tours", "planned-route-casing") &&
          inOrder("tours", "live-track"),
      );
    };
    const shown = () =>
      view.map.getLayer("tours-casing") !== undefined &&
      view.map.getLayoutProperty("tours-casing", "visibility") !== "none";
    const hidesWithTours = async () => {
      await openView("plan");
      found.push(view.map.getLayer("tours-casing") !== undefined && !shown());
      await openView("tours");
      found.push(shown());
    };
    look();
    await hidesWithTours();
    for (const style of ["winter", "topo"] as const) {
      await view.setBaseStyle(style, null);
      await until("style loaded", () => view.map.isStyleLoaded() === true);
      await idle(view);
      look();
      found.push(shown());
      await hidesWithTours();
    }
    return found.every((ok) => ok === true) || found;
  });

  await check("legend_color", async () => {
    const row = [...document.querySelectorAll<HTMLElement>("#legend-list li")].find(
      (li) => li.textContent === t("legend.track"),
    );
    const color = row?.querySelector("i")?.style.getPropertyValue("--c");
    return color === SELECTED_TOUR_COLOR || String(color);
  });

  return Object.values(results).every((result) => result === true);
}

/** The size of the photo view as shown. */
function photoViewSize(): Size {
  const { width, height } = document.getElementById("photo-viewer")!.getBoundingClientRect();
  return { width: Math.round(width), height: Math.round(height) };
}

const sameSize = (a: Size, b: Size) => Math.abs(a.width - b.width) <= 1 && Math.abs(a.height - b.height) <= 1;

/** A handle of the photo view. */
function photoGrip(edge: "left" | "bottom" | "corner"): HTMLElement {
  const grip = document.querySelector<HTMLElement>(`#photo-viewer .photo-resize[data-edge="${edge}"]`);
  if (!grip) throw new Error(`no handle "${edge}"`);
  return grip;
}

/** Sends a mouse event to what is at this point of the page, as a real mouse does. */
function mouseAt(type: string, x: number, y: number, buttons: number): void {
  const target = document.elementFromPoint(x, y) ?? document.body;
  target.dispatchEvent(
    new MouseEvent(type, { clientX: x, clientY: y, button: 0, buttons, bubbles: true, cancelable: true }),
  );
}

/** Drags `el` with real mouse events; returns where the mouse ends. */
function drag(el: HTMLElement, dx: number, dy: number, { release = true } = {}): { x: number; y: number } {
  const box = el.getBoundingClientRect();
  const [x, y] = [box.left + box.width / 2, box.top + box.height / 2];
  el.dispatchEvent(
    new MouseEvent("mousedown", { clientX: x, clientY: y, button: 0, buttons: 1, bubbles: true, cancelable: true }),
  );
  mouseAt("mousemove", x + dx / 2, y + dy / 2, 1);
  mouseAt("mousemove", x + dx, y + dy, 1);
  if (release) mouseAt("mouseup", x + dx, y + dy, 0);
  return { x: x + dx, y: y + dy };
}

function doubleClick(el: HTMLElement): void {
  clickElement(el);
  clickElement(el);
  const box = el.getBoundingClientRect();
  mouseAt("dblclick", box.left + box.width / 2, box.top + box.height / 2, 0);
}

/** The size of the large photo view: rules, default, handles, limits and what is remembered. */
async function photoSizeSelfTest(
  view: MapView,
  panel: ToursPanel,
  report: Record<string, unknown>,
): Promise<boolean> {
  const results: Record<string, unknown> = {};
  report.photo_size = results;
  const check = checksInto(results);
  const el = (id: string) => document.getElementById(id) as HTMLElement;
  const wrap = el("map-wrap");
  const wrapSize = (): Size => ({ width: wrap.clientWidth, height: wrap.clientHeight });
  const none = { width: null, height: null };
  const saved = () => localStorage.getItem(PHOTO_SIZE_KEY);
  const savedIs = (width: number | null, height: number | null) => {
    const value = parseWanted(saved());
    const near = (a: number | null, b: number | null) => (a === null || b === null ? a === b : Math.abs(a - b) <= 1);
    return saved() !== null && near(value.width, width) && near(value.height, height);
  };
  const openPhoto = async () => {
    if (!el("photo-viewer").hidden) return;
    clickElement(document.querySelector<HTMLElement>("#filmstrip button[data-id]")!);
    await until("photo open", () => !el("photo-viewer").hidden);
    await sleep(600); // The map glides to the photo's place.
  };
  /** Brings the view to this size by dragging, from the default size. */
  const resizeTo = (width: number, height: number) => {
    doubleClick(photoGrip("corner"));
    const now = photoViewSize();
    drag(photoGrip("corner"), now.width - width, height - now.height);
  };
  const corner = () => {
    const box = el("photo-viewer").getBoundingClientRect();
    return `${Math.round(box.right - wrap.getBoundingClientRect().right)} ${Math.round(box.top)}`;
  };
  const photoInside = () => {
    const inner = el("photo-image").getBoundingClientRect();
    const outer = el("photo-viewer").getBoundingClientRect();
    return (
      getComputedStyle(el("photo-image")).objectFit === "contain" &&
      inner.height > 0 &&
      inner.left >= outer.left &&
      inner.right <= outer.right &&
      inner.top >= outer.top &&
      inner.bottom <= outer.bottom
    );
  };
  /** Each handle and button can be hit in its middle. */
  const reachable = () =>
    [
      photoGrip("left"),
      photoGrip("bottom"),
      photoGrip("corner"),
      ...["close", "prev", "delete", "next"].map((name) => el(`photo-${name}`)),
    ].filter((target) => {
      const box = target.getBoundingClientRect();
      const hit = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
      return !hit || !target.contains(hit);
    }).length === 0;
  const allTrue = (found: unknown[]) => found.every((ok) => ok === true) || found;

  await check("size_rules", async () => {
    const big = { width: 2000, height: 1200 };
    const fits: [ReturnType<typeof parseWanted>, Size, Size][] = [
      [none, big, { width: 920, height: 1064 }],
      [{ width: 100, height: 100 }, big, { width: 280, height: 240 }],
      [{ width: 5000, height: 5000 }, big, { width: 1748, height: 1064 }],
      [{ width: 500, height: null }, big, { width: 500, height: 1064 }],
      [{ width: 500, height: 500 }, { width: 400, height: 300 }, { width: 148, height: 164 }],
      [{ width: 500, height: 500 }, { width: 300, height: 300 }, { width: 120, height: 164 }],
    ];
    const found: unknown[] = fits.map(([wanted, map, size]) => {
      const got = fitPhotoSize(wanted, map);
      return (got.width === size.width && got.height === size.height) || got;
    });
    const good = parseWanted('{"width":500,"height":null}');
    found.push(good.width === 500 && good.height === null);
    for (const bad of [
      null,
      "",
      "x",
      "null",
      "[]",
      "5",
      '{"width":500}',
      '{"width":-1,"height":300}',
      '{"width":"500","height":300}',
      '{"width":1e999,"height":300}',
    ]) {
      const got = parseWanted(bad);
      found.push((got.width === null && got.height === null) || bad);
    }
    return allTrue(found);
  });

  // `hidden` must win over the `display` of the floating windows.
  await check("hidden_windows_not_shown", async () => {
    const display = (id: string) => getComputedStyle(el(id)).display;
    await openPhoto();
    const open = display("photo-viewer");
    document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    el("photo-hover").hidden = true;
    const found: Record<string, string> = { open, viewer: display("photo-viewer"), hover: display("photo-hover") };
    await openView("plan");
    found.strip = display("filmstrip");
    await openView("tours");
    found.strip_in_tours = display("filmstrip");
    const ok =
      found.viewer === "none" && found.hover === "none" && found.strip === "none" &&
      found.open === "flex" && found.strip_in_tours === "flex";
    return ok || found;
  });

  await openPhoto();
  const anchor = corner();

  await check("size_default", async () => {
    doubleClick(photoGrip("corner"));
    const found = { size: photoViewSize(), wanted: fitPhotoSize(none, wrapSize()), saved: saved() };
    return (sameSize(found.size, found.wanted) && found.saved === null && corner() === anchor) || found;
  });

  await check("size_click_saves_nothing", async () => {
    doubleClick(photoGrip("corner"));
    const before = photoViewSize();
    for (const edge of ["left", "bottom", "corner"] as const) clickElement(photoGrip(edge));
    return (sameSize(photoViewSize(), before) && saved() === null) || { before, now: photoViewSize(), saved: saved() };
  });

  await check("size_drag", async () => {
    const found: unknown[] = [];
    doubleClick(photoGrip("corner"));
    const start = photoViewSize();
    const at = view.map.getCenter();
    const zoom = view.map.getZoom();
    const pointer = () => getComputedStyle(el("map")).pointerEvents;
    const normal = pointer();
    const step = (width: number, height: number, savedHeight: number | null) =>
      found.push(
        (sameSize(photoViewSize(), { width, height }) &&
          savedIs(width, savedHeight) &&
          corner() === anchor &&
          photoInside()) || { shown: photoViewSize(), saved: saved(), expected: [width, height] },
      );
    drag(photoGrip("left"), 80, 0);
    step(start.width - 80, start.height, null);
    drag(photoGrip("bottom"), 0, -120);
    step(start.width - 80, start.height - 120, start.height - 120);
    drag(photoGrip("corner"), -40, 30);
    step(start.width - 40, start.height - 90, start.height - 90);
    // While dragging nothing is saved yet, and the map does not see the mouse.
    const before = saved();
    el("photo-hover").hidden = false;
    const end = drag(photoGrip("left"), 30, 0, { release: false });
    found.push(sameSize(photoViewSize(), { width: start.width - 70, height: start.height - 90 }));
    found.push(pointer() === "none" && normal !== "none" && saved() === before && el("photo-hover").hidden);
    mouseAt("mouseup", end.x, end.y, 0);
    found.push(pointer() === normal);
    step(start.width - 70, start.height - 90, start.height - 90);
    const now = view.map.getCenter();
    found.push(now.lng === at.lng && now.lat === at.lat && view.map.getZoom() === zoom && !view.map.isMoving());
    return allTrue(found);
  });

  await check("size_limits", async () => {
    const found: unknown[] = [];
    doubleClick(photoGrip("corner"));
    drag(photoGrip("corner"), 5000, -5000);
    found.push(sameSize(photoViewSize(), { width: 280, height: 240 }) || photoViewSize());
    found.push(savedIs(280, 240) || saved());
    found.push(reachable() && photoInside());
    drag(photoGrip("corner"), -5000, 5000);
    const most = fitPhotoSize({ width: 9999, height: 9999 }, wrapSize());
    const box = el("photo-viewer").getBoundingClientRect();
    found.push(sameSize(photoViewSize(), most) || [photoViewSize(), most]);
    found.push(savedIs(most.width, most.height) || saved());
    found.push(Math.abs(box.left - wrap.getBoundingClientRect().left - 200) <= 1);
    found.push(box.bottom <= el("filmstrip").getBoundingClientRect().top);
    found.push(reachable() && photoInside() && corner() === anchor);
    return allTrue(found);
  });

  await check("size_small_window", async () => {
    const found: unknown[] = [];
    try {
      resizeTo(600, 500);
      found.push(savedIs(600, 500) || saved());
      el("main-column").style.flex = "0 0 600px";
      await until("smaller", () => Math.abs(photoViewSize().width - 348) <= 1, 3000).catch(() => undefined);
      found.push(sameSize(photoViewSize(), { width: 348, height: 500 }) || photoViewSize());
      found.push(savedIs(600, 500) || saved());
      drag(photoGrip("bottom"), 0, -50);
      found.push(savedIs(600, 450) || saved());
    } finally {
      el("main-column").style.flex = "";
    }
    await until("larger again", () => Math.abs(photoViewSize().width - 600) <= 1, 3000).catch(() => undefined);
    found.push(sameSize(photoViewSize(), { width: 600, height: 450 }) || photoViewSize());
    return allTrue(found);
  });

  await check("size_small_moves_ignored", async () => {
    const found: unknown[] = [];
    doubleClick(photoGrip("corner"));
    const start = photoViewSize();
    for (const [edge, dx, dy] of [["left", 0, 0], ["left", 2, 0], ["bottom", 0, -2], ["corner", 2, -2]] as const) {
      drag(photoGrip(edge), dx, dy);
      found.push((saved() === null && sameSize(photoViewSize(), start)) || [edge, dx, dy, saved()]);
      doubleClick(photoGrip("corner"));
    }
    // Each side for itself: down with a little sideways movement changes only the height.
    drag(photoGrip("corner"), 2, -60);
    found.push(savedIs(null, start.height - 60) || saved());
    return allTrue(found);
  });

  await check("size_unchanged_side_keeps_saved", async () => {
    const found: unknown[] = [];
    try {
      resizeTo(600, 500);
      el("main-column").style.flex = "0 0 600px";
      await until("smaller", () => Math.abs(photoViewSize().width - 348) <= 1, 3000);
      // Outwards there is no room: nothing changes on the screen.
      drag(photoGrip("left"), -80, 0);
      found.push(savedIs(600, 500) || saved());
      drag(photoGrip("corner"), -80, -40);
      found.push(savedIs(600, 460) || saved());
    } finally {
      el("main-column").style.flex = "";
    }
    await until("larger again", () => Math.abs(photoViewSize().width - 600) <= 1, 3000).catch(() => undefined);
    found.push(sameSize(photoViewSize(), { width: 600, height: 460 }) || photoViewSize());
    // Dragged there and back.
    doubleClick(photoGrip("corner"));
    const end = drag(photoGrip("left"), 60, 0, { release: false });
    mouseAt("mousemove", end.x - 60, end.y, 1);
    mouseAt("mouseup", end.x - 60, end.y, 0);
    found.push(saved() === null || saved());
    return allTrue(found);
  });

  await check("size_lost_mouseup", async () => {
    const found: unknown[] = [];
    resizeTo(500, 500);
    const end = drag(photoGrip("corner"), 60, -60, { release: false });
    const shown = photoViewSize();
    found.push(sameSize(shown, { width: 440, height: 440 }) || shown);
    mouseAt("mousemove", end.x - 100, end.y + 50, 0);
    found.push(sameSize(photoViewSize(), shown) && savedIs(440, 440));
    mouseAt("mousemove", end.x - 120, end.y + 60, 1);
    found.push(sameSize(photoViewSize(), shown) && savedIs(440, 440) && !wrap.classList.contains("resizing"));
    return allTrue(found);
  });

  await check("size_escape_while_dragging", async () => {
    const found: unknown[] = [];
    resizeTo(500, 500);
    const end = drag(photoGrip("left"), 40, 0, { release: false });
    document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    found.push(el("photo-viewer").hidden && getComputedStyle(el("map")).pointerEvents !== "none");
    const after = saved();
    found.push(savedIs(460, 500) || after);
    mouseAt("mousemove", end.x - 90, end.y, 1);
    mouseAt("mouseup", end.x - 90, end.y, 0);
    found.push(saved() === after);
    return allTrue(found);
  });

  await check("free_middle_rules", async () => {
    const boxes = (viewer: Box): [Box, Box, Box] => [
      { left: 0, top: 0, right: 2000, bottom: 1200 },
      viewer,
      { left: 12, top: 1088, right: 1988, bottom: 1166 },
    ];
    const moved = (box: Box) => ({
      left: box.left + 300,
      top: box.top + 50,
      right: box.right + 300,
      bottom: box.bottom + 50,
    });
    const found: unknown[] = [];
    for (const [viewer, x, y] of [
      [{ left: 1028, top: 12, right: 1948, bottom: 1076 }, -486, -56],
      [{ left: 200, top: 12, right: 1948, bottom: 312 }, 0, 100],
    ] as const) {
      const [map, view, strip] = boxes(viewer);
      for (const got of [
        freeMiddleOffset(map, view, strip),
        freeMiddleOffset(moved(map), moved(view), moved(strip)),
      ]) {
        found.push((got[0] === x && got[1] === y) || got);
      }
    }
    return allTrue(found);
  });

  await check("photo_place", async () => {
    const found: unknown[] = [];
    const detail = panel.selected()!;
    /** Waits until the map stands still at the place of the photo `id`, and looks where that is. */
    const look = async (id: string, below: boolean) => {
      await sleep(600);
      await until("map stands still", () => !view.map.isMoving());
      await idle(view);
      const { lat, lon } = detail.media.find((media) => media.record.id === id)!.record;
      const map = el("map").getBoundingClientRect();
      const viewer = el("photo-viewer").getBoundingClientRect();
      const strip = el("filmstrip").getBoundingClientRect();
      const at = view.map.project([lon!, lat!]);
      const [x, y] = [map.left + at.x, map.top + at.y];
      const [dx, dy] = freeMiddleOffset(map, viewer, strip);
      const close =
        Math.abs(x - (map.left + map.right) / 2 - dx) <= 2 && Math.abs(y - (map.top + map.bottom) / 2 - dy) <= 2;
      const free = below
        ? y > viewer.bottom && y < strip.top && x > map.left && x < map.right
        : x < viewer.left && x > map.left && y > map.top && y < strip.top;
      found.push((close && free) || { below, x, y, dx, dy, viewer: viewer.toJSON() as unknown });
    };
    for (const below of [false, true]) {
      await openPhoto();
      doubleClick(photoGrip("corner"));
      if (below) drag(photoGrip("corner"), -5000, -5000);
      document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
      view.fitLine(detail.line);
      await sleep(700);
      const photos = [...document.querySelectorAll<HTMLElement>("#filmstrip button[data-id]")];
      clickElement(photos[0]!);
      await look(photos[0]!.dataset.id!, below);
      clickElement(el("photo-next"));
      await look(document.querySelector<HTMLElement>("#filmstrip button.selected")!.dataset.id!, below);
    }
    return allTrue(found);
  });

  await check("size_reset", async () => {
    await openPhoto();
    resizeTo(400, 400);
    const changed = savedIs(400, 400);
    doubleClick(photoGrip("corner"));
    const fits = sameSize(photoViewSize(), fitPhotoSize(none, wrapSize()));
    return (changed && fits && saved() === null) || { changed, fits, saved: saved() };
  });

  // A wider sidebar: more photos side by side in the tab, and the photo view still inside the map.
  await check("wide_sidebar", async () => {
    clickElement(el("tab-button-photos"));
    await openPhoto();
    const grip = el("sidebar-grip");
    try {
      drag(grip, 200, 0);
      await new Promise((resolve) => requestAnimationFrame(resolve));
      await sleep(300);
      const viewer = el("photo-viewer").getBoundingClientRect();
      const map = wrap.getBoundingClientRect();
      const inside =
        viewer.left >= map.left - 1 && viewer.right <= map.right + 1 && viewer.top >= map.top - 1 && viewer.bottom <= map.bottom + 1;
      const columns = gridColumns();
      return (columns >= 4 && inside) || { columns, inside, sidebar: sidebarWidth() };
    } finally {
      doubleClick(grip);
    }
  });

  document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  return Object.values(results).every((result) => result === true);
}

/** Where the self-test keeps its report while the page is loaded again. */
const RELOAD_KEY = "zerogrid.selftest.photo-size";

interface Reloaded {
  stage: 1 | 2;
  report: Record<string, unknown>;
  shown: Size;
}

/** Keeps the report and loads the page again; `toursSelfTest` then goes on with `afterReload`. */
function reloadWith(state: Reloaded): void {
  sessionStorage.setItem(RELOAD_KEY, JSON.stringify(state));
  location.reload();
}

/** Selects the only tour and opens its first photo. */
async function openFirstPhoto(): Promise<void> {
  await openView("tours");
  const row = () => document.querySelector<HTMLElement>("#track-list li[data-id]");
  await until("tours listed", () => row() !== null);
  await openTour(row()!.dataset.id!);
  const photo = () => document.querySelector<HTMLElement>("#filmstrip button[data-id]");
  await until("filmstrip", () => photo() !== null);
  clickElement(photo()!);
  await until("photo open", () => !(document.getElementById("photo-viewer") as HTMLElement).hidden);
}

/** Checks after loading the page again: first the remembered size, then the default one for an invalid value. */
async function afterReload({ stage, report, shown }: Reloaded): Promise<void> {
  try {
    await openFirstPhoto();
    const wrap = document.getElementById("map-wrap")!;
    const size = photoViewSize();
    const expected =
      stage === 1
        ? shown
        : fitPhotoSize({ width: null, height: null }, { width: wrap.clientWidth, height: wrap.clientHeight });
    const ok = sameSize(size, expected);
    const results = report.photo_size as Record<string, unknown>;
    results[stage === 1 ? "size_after_reload" : "size_invalid_after_reload"] = ok || { size, expected };
    report.ok = report.ok === true && ok;
    if (stage === 1) {
      localStorage.setItem(PHOTO_SIZE_KEY, "x");
      reloadWith({ stage: 2, report, shown });
      return;
    }
  } catch (e) {
    report.ok = false;
    report.error = String(e);
    report.message = text("message");
  }
  await api.probeReport(report);
}

/** The photos tab: its label, and the tiles of its grid without "+ Foto hinzufügen". */
const photosTab = () => document.getElementById("tab-button-photos")!.textContent ?? "";
const gridPhotos = () => [...document.querySelectorAll<HTMLElement>("#tab-photos button[data-id]")];
const gridColumns = () =>
  getComputedStyle(document.getElementById("tab-photos")!).gridTemplateColumns.split(" ").filter((part) => part).length;

/**
 * The view of the package's tour, open after its import: the list hidden, the
 * line below the name, the tiles, "Alle Werte", the tabs and the grid of
 * photos, which looks like the filmstrip and opens the same photo view.
 */
async function tourViewChecks(view: MapView, panel: ToursPanel, report: Record<string, unknown>): Promise<void> {
  const results: Record<string, unknown> = {};
  report.tour_view = results;
  const el = (id: string) => document.getElementById(id) as HTMLElement;
  const strip = () => [...document.querySelectorAll<HTMLElement>("#filmstrip button[data-id]")];
  const seen = (name: string, value: unknown, ok: boolean) => {
    results[name] = ok || value;
  };
  seen("list_hidden_while_open", [el("tours").hidden, el("track-detail").hidden], el("tours").hidden && !el("track-detail").hidden);
  // An open tour has no main action in accent.
  const accents = visiblePrimaries().map((button) => button.id);
  seen("no_main_action", accents, accents.length === 0);
  // The package's tour began at 1 800 000 000 000 ms, on 15 January 2027.
  // The sport stands in the choice in front of the line.
  const sport = el("track-activity") as HTMLSelectElement;
  const what = [sport.hidden, sport.selectedOptions[0]?.textContent ?? "", text("track-subtitle")];
  seen("subtitle", what, !sport.hidden && what[1] === "Wandern" && what[2] === "15.01.2027");
  const tiles = [...el("track-tiles").querySelectorAll<HTMLElement>(".zg-tile")].map((tile) => ({
    label: tile.querySelector(".zg-tile-label")?.textContent ?? "",
    value: `${tile.querySelector(".zg-tile-value")?.textContent ?? ""} ${tile.querySelector(".zg-tile-unit")?.textContent ?? ""}`.trim(),
  }));
  seen(
    "tiles",
    tiles,
    tiles.map((tile) => tile.label).join() === "Strecke,Aufstieg,Dauer,Tempo" &&
      tiles.every((tile) => tile.value !== "" && tile.value !== "–" && !tile.value.includes("NaN")) &&
      tiles[0]!.value.endsWith(" km") &&
      tiles[1]!.value.endsWith(" m ↑") &&
      tiles[2]!.value.endsWith(" h") &&
      tiles[3]!.value.endsWith(" km/h"),
  );
  const rows = el("track-stats").children.length;
  seen("all_values_rows", rows, (rows === 8 || rows === 11) && !el("track-all").hidden);
  const chosen = [...document.querySelectorAll<HTMLElement>("#track-detail [role=tab]")]
    .filter((tab) => tab.getAttribute("aria-selected") === "true")
    .map((tab) => tab.dataset.tab);
  seen("first_tab", chosen, chosen.join() === "photos" && !el("tab-photos").hidden);
  seen("photos_tab_label", photosTab(), photosTab() === `Fotos (${strip().length})` && strip().length > 0);
  const grid = [...el("tab-photos").children] as HTMLElement[];
  seen("grid_tiles", grid.length, grid.length === strip().length + 1);
  seen("grid_columns", gridColumns(), gridColumns() === 3);
  const last = grid.at(-1);
  seen("add_tile", last?.outerHTML, last?.id === "photo-add-tile" && (last.textContent ?? "").includes("Foto hinzufügen"));
  const look = (tile: HTMLElement | undefined) =>
    tile && [tile.title, tile.querySelector("img")?.getAttribute("src") ?? "", tile.querySelector(".photo-pending")?.textContent ?? ""].join("|");
  const different = strip().filter((tile) => look(tile) !== look(gridPhotos().find((one) => one.dataset.id === tile.dataset.id)));
  seen("same_look", different.map((tile) => tile.dataset.id), different.length === 0 && gridPhotos().length === strip().length);
  const first = gridPhotos().find((tile) => tile.querySelector("img") !== null);
  if (first) clickElement(first);
  const marked = (selector: string) =>
    [...document.querySelectorAll<HTMLElement>(`${selector} button.selected`)].map((tile) => tile.dataset.id).join();
  seen(
    "grid_opens_viewer",
    [el("photo-viewer").hidden, marked("#tab-photos"), marked("#filmstrip")],
    first !== undefined &&
      !el("photo-viewer").hidden &&
      marked("#tab-photos") === first.dataset.id &&
      marked("#filmstrip") === first.dataset.id,
  );
  document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  // The photo took the map to its place: the whole tour again, as after the import.
  await sleep(700);
  view.fitLine(panel.selected()!.line);
  await sleep(700);
  await until("map stands still", () => !view.map.isMoving());
  await idle(view);
}

/**
 * The list stays where it was while a tour is open, and "‹" brings it back.
 * Four more tours give it something to scroll; its height is made small for
 * that, whatever the window.
 */
async function listChecks(panel: ToursPanel, report: Record<string, unknown>): Promise<void> {
  const results: Record<string, unknown> = {};
  report.list = results;
  const el = (id: string) => document.getElementById(id) as HTMLElement;
  const home = panel.selected()!.record.id;
  const more: string[] = [];
  for (let i = 7; i < 11; i++) more.push((await api.trackImportGpx(await gpxFile(i), "hike", "default", null)).imported[0]!.id);
  await panel.refresh();
  const list = el("track-list");
  try {
    await backToList();
    results.back_shows_list = (!el("tours").hidden && el("track-detail").hidden && panel.selected() === null) || panel.selected();
    Object.assign(list.style, { flex: "none", minHeight: "0", height: "150px" });
    list.scrollTop = list.scrollHeight;
    const before = list.scrollTop;
    const rows = [...list.querySelectorAll<HTMLElement>("li[data-id]")];
    const last = rows.at(-1)!.dataset.id!;
    // The focus follows the user: on "‹" in the open tour, back on the tour's row in the list.
    const focusOn = (what: string, target: () => Element | null) =>
      until(what, () => target() !== null && document.activeElement === target(), 5_000).then(
        () => true,
        () => document.activeElement?.id || document.activeElement?.tagName || null,
      );
    await openTour(last);
    results.focus_on_open = await focusOn("focus on back", () => el("track-back"));
    await backToList();
    results.focus_on_close = await focusOn("focus on the row", () => listItem("track-list", last));
    results.list_scroll_kept = (before > 0 && list.scrollTop === before) || [before, list.scrollTop];
  } finally {
    list.removeAttribute("style");
  }
  for (const id of more) await api.trackDelete(id);
  await panel.refresh();
  await openTour(home);
}

/** Imports a tour package twice through the "Touren" section and checks what it shows. */
async function toursSelfTest(view: MapView, panel: ToursPanel, notes: NotesTab, zip: string): Promise<void> {
  const kept = sessionStorage.getItem(RELOAD_KEY);
  if (kept !== null) {
    sessionStorage.removeItem(RELOAD_KEY);
    return afterReload(JSON.parse(kept) as Reloaded);
  }
  const report: Record<string, unknown> = {};
  // A second import of the same package must not ask anything; count the questions instead of blocking on them.
  const asked: string[] = [];
  panel.autoConfirm = (question) => {
    asked.push(question);
    return false;
  };
  try {
    await openView("tours");
    await panel.importPaths([zip]);
    report.listed = document.querySelectorAll("#track-list li[data-id]").length === 1;
    report.message_first = text("message");
    await panel.importPaths([zip]);
    report.no_duplicate = document.querySelectorAll("#track-list li[data-id]").length === 1;
    report.message_second = text("message");
    report.questions = asked.slice();
    report.selected = panel.selected()?.record.name ?? null;
    await tourViewChecks(view, panel, report);
    report.sections = document.querySelectorAll("#tab-sections li").length;
    report.rest_shown = text("tab-sections").includes(t("tours.rest"));
    // A click on a section highlights it on the map.
    clickElement(document.getElementById("tab-button-sections") as HTMLElement);
    report.sections_tab_shown = !(document.getElementById("tab-sections") as HTMLElement).hidden;
    const rest = [...document.querySelectorAll<HTMLElement>("#tab-sections li")].find((li) =>
      (li.textContent ?? "").includes(t("tours.rest")),
    );
    if (rest) clickElement(rest);
    report.section_highlighted = rest?.classList.contains("selected") === true && view.isSectionHighlighted();
    report.tour_line_on_map = view.tourCount() === 1;
    await openView("plan");
    report.tours_hidden_in_plan = !view.isLayerVisible("track");
    await openView("tours");
    report.layout_problems = layoutProblems();
    const photosOk = await photosSelfTest(view, panel, zip, report);
    const notesOk = await notesSelfTest(view, panel, notes, report);
    const colorsOk = await tourColorsSelfTest(view, panel, report);
    const photoSizeOk = await photoSizeSelfTest(view, panel, report);
    const second = await tourChecks(view, panel, notes, zip, report);
    await listChecks(panel, report);
    // Deleting asks; a tour deleted in Base comes back only after the question.
    let questions: string[] = [];
    let yes = true;
    panel.autoConfirm = (question) => {
      questions.push(question);
      return yes;
    };
    const listed = () => document.querySelectorAll("#track-list li[data-id]").length;
    const more = document.getElementById("track-more") as HTMLElement;
    clickElement(more);
    const entries = [...document.querySelectorAll<HTMLElement>('.zg-menu [role="menuitem"]')];
    report.delete_in_menu =
      entries.some((entry) => entry.textContent === t("tracks.delete") && entry.dataset.action === "delete") &&
      document.getElementById("track-delete") === null;
    deleteInMenu();
    await until("tour deleted", () => listed() === 1);
    report.back_on_list_after_delete =
      !(document.getElementById("tours") as HTMLElement).hidden &&
      (document.getElementById("track-detail") as HTMLElement).hidden;
    report.menu_closed = document.querySelector(".zg-menu") === null && more.getAttribute("aria-expanded") === "false";
    report.tour_delete_asked = questions;
    // Declined, nothing of the drop goes into the tour shown before.
    await panel.select(second);
    const before = (await api.trackDetail(second)).media.length;
    questions = [];
    yes = false;
    await panel.importPaths([zip.replace(/[^\\/]+$/, "src/d.jpg"), zip]);
    report.declined_asked = questions;
    report.declined_message = text("message");
    report.declined_adds_nothing = listed() === 1 && (await api.trackDetail(second)).media.length === before;
    await api.trackDelete(second);
    await panel.refresh();
    questions = [];
    yes = true;
    await panel.importPaths([zip]);
    report.recreate_asked = questions;
    report.recreated = listed() === 1;
    const recreate = t("tours.import.deleted", { name: report.selected as string });
    report.ok =
      report.recreated === true &&
      questions.join("|") === recreate &&
      (report.tour_delete_asked as string[]).length === 1 &&
      (report.declined_asked as string[]).join("|") === recreate &&
      report.declined_adds_nothing === true &&
      (report.declined_message as string).includes("nicht hinzugefügt") &&
      Object.values(report.checks as object).every((result) => result === true) &&
      report.listed === true &&
      report.no_duplicate === true &&
      Object.values(report.tour_view as object).every((result) => result === true) &&
      Object.values(report.list as object).every((result) => result === true) &&
      report.delete_in_menu === true &&
      report.back_on_list_after_delete === true &&
      report.menu_closed === true &&
      (report.questions as string[]).length === 0 &&
      photosOk &&
      notesOk &&
      colorsOk &&
      photoSizeOk &&
      report.sections === 3 &&
      report.sections_tab_shown === true &&
      report.rest_shown === true &&
      report.section_highlighted === true &&
      report.tour_line_on_map === true &&
      report.tours_hidden_in_plan === true &&
      (report.layout_problems as string[]).length === 0;
    // Last, as the page is loaded again: the size is still there.
    await openFirstPhoto();
    const start = photoViewSize();
    drag(photoGrip("corner"), 100, -100);
    const shown = photoViewSize();
    if (!sameSize(shown, { width: start.width - 100, height: start.height - 100 })) {
      throw new Error(`photo view not resized: ${JSON.stringify([start, shown])}`);
    }
    reloadWith({ stage: 1, report, shown });
    return;
  } catch (e) {
    report.ok = false;
    report.error = String(e);
    report.message = text("message");
  }
  await api.probeReport(report);
}

export async function runDiagnostics(
  view: MapView,
  routePanel: RoutePanel,
  toursPanel: ToursPanel,
  notes: NotesTab,
  pairing: PairingPanel,
  flightLog: FlightLog,
  regions: RegionsPanel,
  airspace: AirspacePanel,
  publish: PublishPanel,
  gear: GearView,
  packPage: PackListPage,
  messages: MessagesView,
  replay: ReplayBar,
  body: BodyForm,
  booksView: BooksView,
  folders: FoldersPage,
  library: LibraryView,
  people: PeopleSettings,
  calendarView: CalendarView,
  reviewView: ReviewView,
): Promise<void> {
  if (await invoke<boolean>("startup_probe")) await startupProbe(view);
  if (await invoke<boolean>("selftest_shell")) return shellSelfTest(view);
  const talk = await invoke<MessagesSelftestSetup | null>("selftest_messages");
  if (talk) return messagesSelfTest(view, messages, talk, (await api.snapshotRequest()) !== null);
  const sync = await invoke<SyncSelftestSetup | null>("selftest_sync");
  if (sync) return syncSelfTest(view, routePanel, toursPanel, sync, (await api.snapshotRequest()) !== null);
  const accounts = await invoke<AccountSelftestSetup | null>("selftest_accounts");
  if (accounts) return accountSelfTest(toursPanel, accounts, (await api.snapshotRequest()) !== null);
  const tours = await invoke<string | null>("selftest_tours");
  if (tours) return toursSelfTest(view, toursPanel, notes, tours);
  const flights = await invoke<string | null>("selftest_flights");
  if (flights) return flightSelfTest(view, toursPanel, flightLog, flights);
  const stats = await invoke<string | null>("selftest_stats");
  if (stats) return statsSelfTest(toursPanel, stats);
  if (await invoke<boolean>("selftest_gear")) return gearSelfTest(gear);
  const bodyTour = await invoke<string | null>("selftest_body");
  if (bodyTour) return bodySelfTest(toursPanel, body, bodyTour);
  const packSetup = await invoke<PackSelftestSetup | null>("selftest_pack");
  if (packSetup) return packSelfTest(view, packPage, packSetup);
  const bookTours = await invoke<BooksSelftestSetup | null>("selftest_books");
  if (bookTours) return booksSelfTest(view, toursPanel, booksView, bookTours);
  const madePhotos = await invoke<PhotosSelftestSetup | null>("selftest_photos");
  if (madePhotos) return photoSelfTest(toursPanel, madePhotos);
  const madeFolders = await invoke<LibrarySelftestSetup | null>("selftest_library");
  if (madeFolders) return librarySelfTest(folders, madeFolders);
  const madePeople = await invoke<PeopleSelftestSetup | null>("selftest_people");
  if (madePeople) return peopleSelfTest({ folders, library, settings: people, tours: toursPanel }, madePeople);
  const madeCalendar = await calendarSetup();
  if (madeCalendar) return calendarSelfTest(calendarView, madeCalendar);
  const madeYear = await reviewSetup();
  if (madeYear) return reviewSelfTest(reviewView, toursPanel, madeYear);
  const tourFiles = await invoke<TourPhotosSetup | null>("selftest_tour_photos");
  if (tourFiles) return tourPhotosSelfTest({ view, tours: toursPanel, folders }, tourFiles);
  if (await invoke<boolean>("selftest_tour_check")) return tourCheckSelfTest(toursPanel);
  const flightMap = await invoke<string | null>("selftest_flightmap");
  if (flightMap) return flightMapSelfTest({ view, tours: toursPanel, regions, airspace, replay, dir: flightMap });
  const transfer = await invoke<string | null>("selftest_transfer");
  if (transfer) return transferSelfTest({ pairing, tours: toursPanel, notes, view, zip: transfer });
  const close = await invoke<string | null>("selftest_close");
  if (close) return closeSelfTest(toursPanel, close);
  const search = await invoke<string | null>("selftest_search");
  if (search) return searchSelfTest(view, routePanel, search);
  const shot = await api.snapshotRequest();
  if (await invoke<boolean>("selftest_connections")) return connectionsSelfTest();
  if (await invoke<boolean>("selftest_share")) return shareSelfTest(shot !== null);
  const publishTarget = await invoke<{ address: string; key: string } | null>("selftest_publish");
  if (publishTarget) return publishSelfTest(regions, publish, publishTarget, shot !== null);
  const route = await invoke<string | null>("selftest_route");
  if (route) await routeSelfTest(view, routePanel, route, shot === null);
  if (shot) await snapshot(view, toursPanel, shot.view, shot.style);
  const build = await invoke<string | null>("selftest_build");
  if (build) await buildSelfTest(view, build);
  const catalog = await invoke<string | null>("selftest_regions");
  if (catalog) await regionsSelfTest(view, regions, publish, catalog);
  if (await api.probeEnabled()) await fpsProbe(view);
  const gpx = await invoke<string | null>("selftest_gpx");
  if (gpx) await selfTest(view, gpx);
}
