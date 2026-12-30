/**
 * The self-test of the photos of a tour (`OUTDOOR_SELFTEST_TOUR_PHOTOS=1`): twelve GPX
 * files of invented tours are imported at once, again, and after some were deleted;
 * then the tours and a flight show the photos of a photo folder that were taken on
 * them. The files are made by `tour_photos_selftest.rs`, which also looks whether Base
 * changed any of them. Every click lands on whatever lies on top at that place; the
 * dialogs of the system are answered here. The imports are in
 * `tour-photos-selftest-import.ts`.
 */
import { invoke } from "@tauri-apps/api/core";
import { api, books, library, photoFolders, photoSearch, type LibraryQuery, type TrackDetail } from "./api";
import { click, seen } from "./books-selftest";
import {
  backToList, clickMapAt, errorCode, hoverMapAt, idle, layoutProblems, listItem, openSection, openTour, openView, pressKey, text, until, untilCore,
} from "./diagnostics";
import type { FoldersPage } from "./folders-view";
import { t } from "./i18n";
import type { MapView } from "./map";
import { $, all, typeInto } from "./messages-selftest-tools";
import { allTrue, field, large, lineIn, same, TOUR, type Run } from "./photo-selftest-tools";
import { importSteps, RENAMED, tourNamed } from "./tour-photos-selftest-import";
import { clock, type ToursPanel } from "./tours";

export interface TourPhotosSetup {
  /** The last one has the recording of the first. */
  gpx: string[];
  late: string;
  flight: string;
  folder: string;
  /** Numbers and paths of the photos in the folder. */
  photos: [number, string][];
  own: string;
  ollama: string;
}

interface Tools {
  view: MapView;
  tours: ToursPanel;
  folders: FoldersPage;
}

type Request = { op: "unchanged" | "away" | "back" } | { op: "lose_picture"; number: number };
const act = (request: Request) => invoke<void>("selftest_tour_photos_do", { request });

const UNCHANGED = "folders_unchanged";
const LONG_MS = 30_000;
const MINUTE_MS = 60_000;
const EVERYTHING: LibraryQuery = { text: "", shows: null, source: "all", years: null, month: null, person: null };
/** The photos of the folder on each tour, by time, and how long after its begin those of the first were taken: see `SHOTS` there. */
const [OF_SEA, OF_HUT, OF_WOOD, OF_FLIGHT] = [[4, 1, 2, 3, 5, 8], [21, 22], [31], [41, 42]];
const MINUTES = new Map([[4, -80], [1, 5], [13, 10], [2, 20], [3, 30], [5, 65], [8, 140]]);
const SEA_BEGIN = Date.UTC(2026, 7, 15, 8);
/** The photo of the first tour that is not in the folder, and the same tour with it. */
const OWN = 13;
const WITH_OWN = [4, 1, OWN, 2, 3, 5, 8];

const grid = () => all("#tab-photos button[data-id]");
const strip = () => all("#filmstrip button[data-id]");
const tab = () => text("tab-button-photos");
const isOpen = () => seen("photo-viewer");
const picture = () => $<HTMLImageElement>("photo-image");
const isHidden = (id: string) => $(id).hidden === true;
/** The photos of the pin in the hover window. */
const hovered = () => all("#photo-hover:not([hidden]) figure");
const missing = t("photos.folder.missing");

/** Lets the core answer once more: what a click began has asked it before that. */
async function settled(): Promise<void> {
  await new Promise((resolve) => setTimeout(resolve));
  await api.toursOverview();
  await new Promise((resolve) => setTimeout(resolve));
}

/** Whether Base has this small picture of a folder now: asked for under another host, so that the cache of the page cannot answer. */
function servedNow({ src }: HTMLImageElement): Promise<boolean> {
  const fresh = src.replace("//localhost/", "//asked-anew/");
  if (fresh === src || !src.endsWith("?thumb")) throw new Error("the small picture has another address");
  return new Promise((resolve) => {
    const picture = new Image();
    picture.addEventListener("load", () => resolve(picture.naturalWidth > 0));
    picture.addEventListener("error", () => resolve(false));
    picture.src = fresh;
  });
}

export async function tourPhotosSelfTest(tools: Tools, setup: TourPhotosSetup): Promise<void> {
  const report: Record<string, unknown> = {};
  const layout = new Set<string>();
  let failed = false;
  const run: Run = async (name, check) => {
    // Each step begins where the one before ended; whether Base changed a file is asked in any case.
    if (failed && name !== UNCHANGED) {
      report[name] = "skipped";
      return;
    }
    try {
      report[name] = await check();
    } catch (e) {
      // Of others only the code, as they can name files.
      report[name] = e instanceof Error ? e.message : errorCode(e);
    }
    failed ||= report[name] !== true;
    layoutProblems().forEach((problem) => layout.add(`${name}: ${problem}`));
  };
  try {
    // Before anything is asked: only the played one is known.
    const { address, problem } = await books.models();
    if (address !== setup.ollama || problem !== null) throw new Error("the played Ollama does not answer");
    await openView("tours");
    await importSteps(run, tools.tours, setup);
    await photoSteps(run, tools, setup);
    report.layout = layout.size === 0 || [...layout];
    report.ok = Object.values(report).every((value) => value === true);
  } catch (e) {
    report.ok = false;
    report.error = e instanceof Error ? e.message : errorCode(e);
  }
  await api.probeReport(report);
}

async function photoSteps(run: Run, { view, tours, folders }: Tools, setup: TourPhotosSetup): Promise<void> {
  /** The numbers of the photos by their ids; those tours have themselves come in as they are added. */
  const numbers = new Map<string, number>();
  const numberOf = (el: HTMLElement) => numbers.get(el.dataset.id ?? "") ?? -1;
  const find = (number: number) => grid().find((tile) => numberOf(tile) === number)!;
  /** Those with the mark of a photo folder. */
  const marked = () => grid().filter((tile) => tile.querySelector(".photo-mark") !== null).map(numberOf);
  /** Waits until the tab and the filmstrip show these photos, those of `folder` with the mark. */
  const shows = async (wanted: number[], folder: number[]) => {
    await until(`photos ${wanted.join(" ")}`, () => same(grid().map(numberOf), wanted) && same(strip().map(numberOf), wanted) && same(marked(), folder));
    return tab() === (wanted.length === 0 ? t("tours.tab.photos") : t("tours.tab.photos_count", { count: wanted.length }));
  };
  const label = (wanted: number[], number: number) =>
    t("photos.label", { n: wanted.indexOf(number) + 1, time: clock(SEA_BEGIN + MINUTES.get(number)! * MINUTE_MS) });
  /** The large view is of this photo as a whole: never the picture of one under the title of another. */
  const agrees = (number: number) => {
    const id = [...numbers].filter(([, one]) => one === number).map(([one]) => one).find(large);
    return id !== undefined && isOpen() && text("photo-title") === label(WITH_OWN, number);
  };
  /** Its picture is there in full. */
  const whole = () => until("the picture in full", () => !picture().src.includes("thumb") && picture().naturalWidth > 0 && !isHidden("photo-image") && isHidden("photo-gone"));
  const close = async () => {
    pressKey("Escape");
    await until("the large view closed", () => !isOpen());
  };
  /** Adds a photo to the open tour, as dropping it on the window does. */
  const add = async (path: string, number: number) => {
    const media = () => tours.selected()!.media.map(({ record }) => record.id);
    const before = media();
    await tours.importPaths([path]);
    numbers.set(media().find((id) => !before.includes(id))!, number);
  };
  /** The place of a photo of a folder on the map. */
  const placeOf = async (tour: string, number: number) => {
    const { lat, lon } = (await library.onTour(tour)).find(({ id }) => numbers.get(id) === number)!;
    return { lat: lat!, lon: lon! };
  };
  const goTo = async ({ line }: TrackDetail) => {
    view.fitLine(line);
    await idle(view);
  };

  // What is asked before something is deleted, and what is deleted.
  const { mediaDelete } = api;
  const deleted: string[] = [];
  const asked: string[] = [];
  let answer = () => true;
  api.mediaDelete = (id) => (deleted.push(id), mediaDelete(id));
  tours.autoConfirm = (question) => (asked.push(question), answer());
  /** Nothing was asked, deleted, sent or told. */
  const nothing = async () => {
    await settled();
    return asked.length === 0 && deleted.length === 0 && !$<HTMLDialogElement>("send-to").open && text("message") === "";
  };
  const forget = () => {
    asked.length = 0;
    deleted.length = 0;
    $("message").textContent = "";
  };
  let [sea, hut, wood] = ["", "", ""];

  await run("folder_photos_by_time", async () => {
    [sea, hut, wood] = await Promise.all([RENAMED, "Hüttenweg", "Waldweg"].map(tourNamed)) as [string, string, string];
    await openTour(sea);
    const none = await shows([], []);
    await openSection("folders");
    folders.autoFolder = () => setup.folder;
    click($("folders-add"));
    await untilCore("the photos", async () => (await photoFolders.list()).some(({ reading, read_at_ms }) => reading === null && read_at_ms !== null), LONG_MS);
    const paths = new Map(setup.photos.map(([number, path]) => [path, number]));
    for (const hit of (await library.find(EVERYTHING)).months.flatMap(({ photos }) => photos)) {
      numbers.set(hit.id, paths.get((await library.photo(hit)).path ?? "") ?? -1);
    }
    await openView("tours");
    // Others among them are a matter of the next step.
    const of = (tiles: HTMLElement[]) => tiles.filter((tile) => OF_SEA.includes(numberOf(tile)));
    await until("the photos of the folder", () => [grid(), strip()].every((tiles) => same(of(tiles).map(numberOf), OF_SEA)));
    const now = grid().map(numberOf);
    const titles = OF_SEA.map((number) => `${label(now, number)} · ${t("photos.folder")}`);
    await until("the small pictures", () => strip().every((tile) => tile.querySelector("img")!.naturalWidth > 0));
    // A photo that does not say where is where the tour was after 20 of its 55 minutes.
    const { lat, lon } = await placeOf(sea, 2);
    return allTrue(
      { none, all_known: numbers.size === setup.photos.length && ![...numbers.values()].includes(-1), titles: [grid(), strip()].every((tiles) => same(of(tiles).map((tile) => tile.title), titles)), placed: Math.abs(lat - 47.424) < 1e-5 && Math.abs(lon - 10.75) < 1e-5 },
      { titles: grid().map((tile) => tile.title) },
    );
  });

  await run("none_from_home", async () => {
    // Nor one too early, too late, too far away or with only a day, in this tour and in any other.
    const found: Record<string, (number | undefined)[]> = {};
    for (const { id } of await api.tracksList()) {
      const photos = await library.onTour(id);
      if (photos.length > 0) found[id] = photos.map((photo) => numbers.get(photo.id));
    }
    const wanted = { [sea]: OF_SEA, [hut]: OF_HUT, [wood]: OF_WOOD };
    const strangers = [...grid(), ...strip()].map(numberOf).filter((number) => !OF_SEA.includes(number));
    return allTrue({ none: strangers.length === 0, count: await shows(OF_SEA, OF_SEA), tours: Object.keys(found).length === 3, photos: Object.entries(wanted).every(([id, photos]) => same(found[id], photos)) }, { strangers, found: Object.values(found) });
  });

  await run("own_photo_among_them", async () => {
    await add(setup.own, OWN);
    return shows(WITH_OWN, OF_SEA);
  });

  await run("added_from_folder_stands_once", async () => {
    await add(setup.photos.find(([number]) => number === 1)![1], 1);
    return shows(WITH_OWN, [4, 2, 3, 5, 8]);
  });

  const buttons = () => [seen("photo-send"), seen("photo-delete")];

  await run("large_without_delete_and_send", async () => {
    click(find(3));
    const folder = agrees(3) && same(buttons(), [false, false]) && text("photo-details").startsWith(t("photos.folder"));
    await whole();
    await close();
    click(find(OWN));
    const own = agrees(OWN) && same(buttons(), [true, true]) && !text("photo-details").includes(t("photos.folder"));
    await whole();
    return allTrue({ folder, own });
  });

  await run("paged_from_own_to_folder", async () => {
    forget();
    // The button with the focus goes: what is pressed next does nothing.
    $("photo-delete").focus();
    pressKey("ArrowRight");
    const next = agrees(2) && same(buttons(), [false, false]) && document.activeElement === $("photo-viewer");
    pressKey("Enter");
    const still = await nothing();
    await whole();
    click($("photo-next"));
    const on = agrees(3);
    click($("photo-prev"));
    click($("photo-prev"));
    const back = agrees(OWN) && same(buttons(), [true, true]);
    await whole();
    return allTrue({ next, still, on, back });
  });

  await run("folder_photo_not_deleted_or_sent", async () => {
    forget();
    click($("photo-send"));
    await until("the dialog of an own photo", () => $<HTMLDialogElement>("send-to").open);
    click($("send-to-cancel"));
    forget();
    click(find(2));
    // This can hardly fail: no key deletes or sends today, it is for one that may come. The proof is
    // in the buttons below, and for `Enter` on a button that goes in `paged_from_own_to_folder`.
    for (const key of ["Delete", "Backspace", "Enter", " "]) pressKey(key);
    const keys = await nothing();
    // Nobody can click them; if somebody could, nothing would happen.
    for (const id of ["photo-delete", "photo-send"]) $(id).click();
    const hidden = await nothing();
    return allTrue({ keys, hidden, still_there: agrees(2) && (await shows(WITH_OWN, [4, 2, 3, 5, 8])) }, { asked, deleted: deleted.length, message: text("message") });
  });

  await run("paged_while_asked_deletes_nothing", async () => {
    forget();
    click(find(OWN));
    answer = () => (pressKey("ArrowRight"), true);
    click($("photo-delete"));
    await until("the photo of the folder", () => agrees(2));
    await settled();
    answer = () => true;
    const media = (await api.trackDetail(sea)).media.length;
    return allTrue({ asked: same(asked, [t("photos.delete_confirm")]), deleted: deleted.length === 0, media: media === 2, shown: agrees(2) && (await shows(WITH_OWN, [4, 2, 3, 5, 8])) }, { media });
  });

  await run("own_deleted_folder_one_stays", async () => {
    forget();
    click(find(1));
    click($("photo-delete"));
    // The same photo, now the one of the folder.
    const shown = await shows(WITH_OWN, OF_SEA);
    const once = asked.length === 1 && deleted.length === 1;
    await until("the next photo", () => agrees(OWN));
    await close();
    return allTrue({ shown, once });
  });

  await run("pin_opens_it", async () => {
    await goTo(tours.selected()!);
    const at = await placeOf(sea, 3);
    await hoverMapAt(view, at);
    await until("the hover window", () => same(hovered().map((one) => one.textContent), [label(WITH_OWN, 3)]));
    const small = hovered()[0]!.querySelector("img")!;
    await until("its picture", () => small.naturalWidth > 0);
    clickMapAt(view, at);
    await until("the photo in large", () => agrees(3));
    await whole();
    const closed = isHidden("photo-hover");
    await close();
    return closed;
  });

  await run("other_tour_shows_its_own", async () => {
    const first = tours.selected()!;
    const pins = view.photoPinCount();
    await openTour(hut);
    const own = await shows(OF_HUT, OF_HUT);
    // Ticked, the first tour has only its own photo on the map.
    await backToList();
    const box = () => listItem("track-list", sea)!.querySelector<HTMLInputElement>('input[type="checkbox"]')!;
    click(box());
    await until("the tour ticked", () => box().checked && view.tourCount() === 1);
    await openTour(hut);
    await until("both tours", () => view.tourCount() === 2);
    await goTo(first);
    const ticked = view.photoPinCount();
    await backToList();
    click(box());
    await until("the tour unticked", () => !box().checked);
    await openTour(sea);
    const back = await shows(WITH_OWN, OF_SEA);
    return allTrue({ own, ticked: ticked === 1 && pins > 1, back }, { pins, on_map: ticked });
  });

  await run("flight_with_folder_photos_only", async () => {
    await tours.importPaths([setup.flight]);
    await until("the photos of the flight", () => seen("flight-tab-photos"));
    const data = $("flight-tab-data").getAttribute("aria-selected") === "true" && !seen("flight-photos-add");
    click($("flight-tab-photos"));
    await until("the filmstrip in the pane", () => $("flight-photos").contains($("filmstrip")) && seen("filmstrip"));
    const count = await shows(OF_FLIGHT, OF_FLIGHT);
    click(strip()[0]!);
    const opened = isOpen() && large(strip()[0]!.dataset.id!) && same(buttons(), [false, false]);
    await whole();
    await close();
    return allTrue({ data, count, opened, own: tours.selected()!.media.length === 0 });
  });

  await run("found_in_the_tab", async () => {
    await photoSearch.start("library");
    await untilCore("all labels", async () => {
      const { labelled, all: every, running } = await photoSearch.library();
      return running === null && every > 0 && labelled === every;
    }, LONG_MS);
    await openTour(sea);
    await until("the search", () => field()?.getClientRects().length > 0);
    typeInto(field(), "wanderer");
    const visible = () => grid().filter((tile) => tile.getClientRects().length > 0).map(numberOf);
    await until("the photos found", () => same(visible(), [4, 2]) && lineIn(TOUR).startsWith(t("labels.found", { found: 2, all: WITH_OWN.length })));
    typeInto(field(), "");
    await until("all photos", () => same(visible(), WITH_OWN));
    // As a click elsewhere does: the keys are for the photos again.
    field().blur();
    return true;
  });

  await run("folder_away_says_missing", async () => {
    await act({ op: "lose_picture", number: 31 });
    await act({ op: "away" });
    click(find(3));
    const at_once = agrees(3) && isHidden("photo-gone");
    const says = () => seen("photo-gone") && text("photo-gone") === missing && isHidden("photo-image");
    await until("that the file is missing", says);
    // Going on works, to the next one that is away and to the own one.
    pressKey("ArrowRight");
    const next = agrees(5);
    await until("that the next file is missing", says);
    click(find(OWN));
    await whole();
    const own = agrees(OWN);
    await close();
    // The tiles until now were loaded while the folder was there: another tour, and they are made anew.
    const old = new Set([...grid(), ...strip()]);
    await openTour(hut);
    await shows(OF_HUT, OF_HUT);
    await openTour(sea);
    const count = await shows(WITH_OWN, OF_SEA);
    const tiles = [...grid(), ...strip()];
    const anew = tiles.every((tile) => !old.has(tile));
    await until("the small pictures", () => tiles.every((tile) => tile.querySelector(".photo-pending") === null && (tile.querySelector("img")?.naturalWidth ?? 0) > 0));
    const served = await Promise.all(tiles.filter((tile) => tile.querySelector(".photo-mark") !== null).map((tile) => servedNow(tile.querySelector("img")!)));
    return allTrue({ at_once, next, own, count, anew, served: served.length === 2 * OF_SEA.length && !served.includes(false) }, { served });
  });

  await run("missing_in_tile_and_hover", async () => {
    await openTour(wood);
    const count = await shows(OF_WOOD, OF_WOOD);
    const tiles = () => [grid()[0]!, strip()[0]!];
    await until("that the small picture is missing", () => tiles().every((tile) => tile.querySelector(".photo-pending")?.textContent === missing && tile.title.endsWith(missing)));
    await goTo(tours.selected()!);
    await hoverMapAt(view, await placeOf(wood, 31));
    await until("that it is missing in the hover window", () => same(hovered().map((one) => one.querySelector(".photo-pending")?.textContent), [missing]));
    return count;
  });

  await run("folder_back", async () => {
    await openTour(sea);
    await shows(WITH_OWN, OF_SEA);
    click(find(3));
    await until("that the file is missing", () => seen("photo-gone"));
    await act({ op: "back" });
    // As "Neu einlesen" does; the photo stays open.
    await photoFolders.read(null);
    await whole();
    const there = agrees(3);
    await close();
    return there;
  });

  await run(UNCHANGED, async () => {
    await act({ op: "unchanged" });
    return true;
  });
  api.mediaDelete = mediaDelete;
  tours.autoConfirm = null;
}
