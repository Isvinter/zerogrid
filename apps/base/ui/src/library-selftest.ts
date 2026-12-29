/**
 * The self-test of the photo folders and the area "Fotos"
 * (`OUTDOOR_SELFTEST_LIBRARY=1`): two invented folders with drawn photos, a
 * tour, and the played Ollama of the photos self-test. What somebody does in a
 * folder is done by `library_selftest.rs`, which looks each time whether Base
 * changed anything there. Every click lands on whatever lies on top at that
 * place; the dialogs of the system are answered here. "Im Ordner zeigen" is not
 * pressed: it would open a window of another program.
 *
 * With `OUTDOOR_SELFTEST_LIBRARY_PART=restart` it looks at the same folders
 * after another start of the program.
 */
import { invoke } from "@tauri-apps/api/core";
import { api, books, library, photoFolders, photoSearch, type LibraryHit, type LibraryQuery, type PhotoFolder } from "./api";
import { click, seen } from "./books-selftest";
import { errorCode, layoutProblems, openSection, openView, pressKey, sleep, text, until, untilCore } from "./diagnostics";
import { folderPath, removeQuestion, tidyQuestion } from "./folders-logic";
import type { FoldersPage } from "./folders-view";
import { t } from "./i18n";
import { dateLine, durationLine, foundLine, monthName } from "./library-logic";
import { $, all, typeInto } from "./messages-selftest-tools";
import { act as model, allTrue, farIn, large, lineIn, problemIn, same, told, type Run } from "./photo-selftest-tools";

interface MadeTour {
  id: string;
  name: string;
  photos: [number, string][];
}

export interface LibrarySelftestSetup {
  /** The two folders, and one inside the first. */
  folders: [string, string];
  inside: string;
  /** The data folder of Base. */
  data: string;
  /** Numbers and paths of the photos; some numbers have several. */
  photos: [number, string][];
  /** The folder with both in it, and where the first one is after `relocate`. */
  parent: string;
  relocated: string;
  /** Relative to the first folder. */
  broken: string;
  /** Where number 5 is after `rename`. */
  moved: string;
  /** `null` after a restart, as is `kept` before it. */
  tour: MadeTour | null;
  ollama: string;
  kept: { tour: MadeTour } | null;
}

type Request =
  | { op: "unchanged" | "back" | "rename" | "take_out" | "put_back" }
  | { op: "away"; empty: boolean }
  | { op: "lock" | "endless"; on: boolean }
  | { op: "relocate"; away: boolean }
  | { op: "keep"; what: { tour: MadeTour } };

const inFolder = (request: Request) => invoke<void>("selftest_library_do", { request });

const AREA = "#library";
const EVERYTHING: LibraryQuery = { text: "", shows: null, source: "all", years: null, month: null, person: null };
const LONG_MS = 60_000;
const PACE_MS = 600;
/** After "Nein". */
const NO_MS = 700;
const UNCHANGED = "folders_unchanged";
/** The photo of the tour, the one without a date, the late one, and one only in the second folder. */
const [OF_TOUR, UNDATED, LATE, TENT] = [6, 90, 84, 11];
/** The photos of April and March 2022, the newest first: one a day. */
const WOOD = Array.from({ length: 60 }, (_, i) => 80 - i);
/** The photos of the first folder, by month. */
const FAMILY: [string | null, number[]][] = [
  ["2026-08", [OF_TOUR]],
  ["2025-07", [4]],
  ["2024-05", [2, 1]],
  ["2024-02", [3]],
  ["2023-07", [5]],
  ["2022-04", WOOD.slice(0, 29)],
  ["2022-03", WOOD.slice(29)],
  [null, [UNDATED]],
];
const IN_FAMILY = FAMILY.reduce((sum, [, photos]) => sum + photos.length, 0);
/** With the one only in the second folder. */
const EVERY = IN_FAMILY + 1;

const words = () => document.querySelector<HTMLInputElement>(`${AREA} .photo-search input[type="text"]`)!;
const kind = (shows: string | null) =>
  document.querySelector<HTMLElement>(`${AREA} .photo-kinds button${shows === null ? ":not([data-shows])" : `[data-shows="${shows}"]`}`)!;
const tiles = () => all("#library-scroll .library-tile");
const headings = () => all("#library-scroll .library-month").map((el) => el.textContent);
const idOf = (tile: HTMLElement) => tile.querySelector("img")?.getAttribute("src")?.match(/[0-9a-f]{8}-[0-9a-f-]{27}/)?.[0] ?? "";
const view = () => document.querySelector<HTMLElement>(".library-photo")!;
const viewOpen = () => view().getClientRects().length > 0;
const inView = <T extends HTMLElement = HTMLElement>(selector: string) => view().querySelector<T>(selector)!;
const note = () => (inView(".zg-status").hidden ? "" : inView(".zg-status").textContent);
const cards = () => all("#folders-list > li");
const part = (id: string, name: string) => $(`folder-${id}-${name}`);
const cardOf = (id: string) => part(id, "read").closest<HTMLElement>("li")!;
const isAway = (id: string) => (cardOf(id).querySelector('p[data-state="partial"]')?.getClientRects().length ?? 0) > 0;

/** Chooses as the list of a `<select>` does: that one is drawn by the system. */
function choose(id: string, value: string): void {
  const choice = $<HTMLSelectElement>(id);
  if (choice.value === value) return;
  choice.focus();
  choice.value = value;
  if (choice.value !== value) throw new Error(`${id} has no such choice`);
  choice.dispatchEvent(new Event("change", { bubbles: true }));
}

export async function librarySelfTest(page: FoldersPage, setup: LibrarySelftestSetup): Promise<void> {
  const report: Record<string, unknown> = {};
  const layout = new Set<string>();
  let failed = false;
  const run: Run = async (name, check) => {
    // Each step begins where the one before ended; whether Base changed a folder is asked in any case.
    if (failed && name !== UNCHANGED) {
      report[name] = "skipped";
      return;
    }
    try {
      report[name] = await check();
    } catch (e) {
      // Of others only the code, as they can name folders.
      report[name] = e instanceof Error ? e.message : errorCode(e);
    }
    failed ||= report[name] !== true;
    layoutProblems().forEach((problem) => layout.add(`${name}: ${problem}`));
  };
  try {
    // Before anything is asked: only the played one is known.
    const { address, problem } = await books.models();
    if (address !== setup.ollama || problem !== null) throw new Error("the played Ollama does not answer");
    if (setup.kept === null) await firstSteps(run, page, setup, setup.tour!);
    else await restartSteps(run, page, setup, setup.kept.tour);
    report.layout = layout.size === 0 || [...layout];
    report.ok = Object.values(report).every((value) => value === true);
  } catch (e) {
    report.ok = false;
    report.error = e instanceof Error ? e.message : errorCode(e);
  }
  await api.probeReport(report);
}

function toolsFor({ photos }: LibrarySelftestSetup, tour: MadeTour) {
  const byPath = new Map(photos.map(([number, path]) => [path, number]));
  const numbers = new Map(tour.photos.map(([number, id]) => [id, number]));
  const hits = new Map<number, LibraryHit>();
  /** The numbers of what the core finds, by month. */
  const core = async (query: Partial<LibraryQuery> = {}): Promise<[string | null, number[]][]> => {
    const { months } = await library.find({ ...EVERYTHING, ...query });
    const found: [string | null, number[]][] = [];
    for (const { month, photos: of } of months) {
      const list: number[] = [];
      for (const hit of of) {
        // The number of an id stays; the path may be another one by now.
        if (!numbers.has(hit.id)) numbers.set(hit.id, byPath.get((await library.photo(hit)).path ?? "") ?? -1);
        const number = numbers.get(hit.id)!;
        hits.set(number, hit);
        list.push(number);
      }
      found.push([month, list]);
    }
    return found;
  };
  const shown = () => tiles().map((tile) => numbers.get(idOf(tile)) ?? -1);
  const tile = (number: number) => tiles().find((one) => numbers.get(idOf(one)) === number);
  const hit = (number: number) => hits.get(number)!;
  const waitFor = (what: string, wanted: number[]) => until(what, () => same(shown(), wanted));
  /** Looks for photos and waits until those `wanted` are seen, and their number. */
  const look = async (text: string, shows: string | null, wanted: number[], total: number): Promise<boolean> => {
    if (words().value !== text) typeInto(words(), text);
    if (kind(shows).getAttribute("aria-pressed") !== "true") click(kind(shows));
    const line = foundLine({ looks: true, found: wanted.length, total, unlabelled: 0, away: 0 });
    await until(`photos ${wanted.join()} to be found`, () => same(shown(), wanted) && lineIn(AREA) === line);
    return true;
  };
  /** Back to all photos, with a click and a key. */
  const lookForNothing = async () => {
    if (kind(null).getAttribute("aria-pressed") !== "true") click(kind(null));
    words().focus();
    pressKey("Escape");
    await until("an empty field", () => words().value === "");
  };
  return { core, shown, tile, hit, waitFor, look, lookForNothing };
}

/** Lets the dialogs of the page answer, and keeps what they were asked. */
function answers(page: FoldersPage) {
  const asked: string[] = [];
  let yes = true;
  page.autoConfirm = (question) => (asked.push(question), yes);
  return {
    asked,
    say: (answer: boolean) => (yes = answer),
    /** Clicks "Ordner hinzufügen" and chooses `path`; `null`: the dialog is closed. */
    add: (path: string | null) => {
      page.autoFolder = () => path;
      click($("folders-add"));
    },
  };
}

const folderAt = async (path: string): Promise<PhotoFolder> => {
  const found = (await photoFolders.list()).find((folder) => folder.path === path);
  if (!found) throw new Error("the folder is not known");
  return found;
};
const factsOf = (id: string) => cardOf(id).querySelector("p.zg-card-text")!.textContent!;
/** "Neu einlesen", and waits for the end of that reading. */
async function readAgain(id: string): Promise<void> {
  const before = (await photoFolders.list()).find((folder) => folder.id === id)!;
  click(part(id, "read"));
  await untilCore("the end of the reading", async () => {
    const now = (await photoFolders.list()).find((folder) => folder.id === id)!;
    return now.reading === null && (now.away || now.read_at_ms !== before.read_at_ms);
  }, LONG_MS);
  await until("the card at rest", () => part(id, "read").getClientRects().length > 0);
}

async function firstSteps(run: Run, page: FoldersPage, setup: LibrarySelftestSetup, tour: MadeTour): Promise<void> {
  const { core, shown, tile, hit, waitFor, look, lookForNothing } = toolsFor(setup, tour);
  const { asked, say, add } = answers(page);
  const [familyPath, otherPath] = setup.folders;
  let [family, other] = ["", ""];
  const missing = () => (part(family, "tidy").getClientRects().length > 0 ? cardOf(family).querySelector(".folder-missing span")!.textContent! : "");

  await run("photos_of_tours_alone", async () => {
    await openView("photos");
    const found = await core();
    await waitFor("the photo of the tour", [OF_TOUR]);
    return allTrue({ core: same(found, [["2026-08", [OF_TOUR]]]), heading: same(headings(), [monthName("2026-08")]), no_model: (await told()).asked === 0 });
  });

  await run("folder_added_and_read", async () => {
    await openSection("folders");
    await until("no folder", () => seen("folders-none"));
    // The dialog is closed without a choice.
    add(null);
    await sleep(300);
    const progress = new Set<string>();
    const watch = new MutationObserver(() => all("#folders-list .book-progress span").forEach((far) => progress.add(far.textContent ?? "")));
    watch.observe($("folders-list"), { childList: true, subtree: true, characterData: true });
    const none = cards().length === 0;
    add(familyPath);
    await until("the card", () => cards().length === 1);
    ({ id: family } = await folderAt(familyPath));
    await untilCore("the photos", async () => (await folderAt(familyPath)).read_at_ms !== null, LONG_MS);
    await until("what was read", () => factsOf(family).startsWith(`${t("folders.photos.many", { n: IN_FAMILY })} · zuletzt eingelesen heute`));
    watch.disconnect();
    const left = cardOf(family).textContent!.includes("Ausgelassen: 1 Video, 1 RAW-Datei, 1 Verknüpfung, 1 nicht lesbar");
    // 67 photos and a copy, and the broken file.
    const seen_reading = [...progress].some((far) => /^Liest ein: \d+ von 69$/.test(far));
    return allTrue({ none, left, seen_reading }, { progress: [...progress].slice(0, 5) });
  });

  await run("folders_that_do_not_go", async () => {
    const refused = async (path: string, code: "folder_nested" | "in_data_folder") => {
      add(path);
      await until(`the message ${code}`, () => text("message").includes(t(`error.${code}`)));
      return cards().length === 1;
    };
    return allTrue({ inside: await refused(setup.inside, "folder_nested"), again: await refused(familyPath, "folder_nested"), data: await refused(setup.data, "in_data_folder") });
  });

  await run("unreadable_files_listed", async () => {
    click(part(family, "unreadable"));
    const files = () => all(`#folder-${family}-files li`).map((line) => line.textContent);
    await until("the file", () => same(files(), [setup.broken]));
    const open = part(family, "files").getClientRects().length > 0;
    click(part(family, "unreadable"));
    await until("the list closed", () => part(family, "files").getClientRects().length === 0);
    return open;
  });

  await run("second_folder_added", async () => {
    add(otherPath);
    await until("the second card", () => cards().length === 2);
    ({ id: other } = await folderAt(otherPath));
    await until("what was read", () => factsOf(other).startsWith(`${t("folders.photos.many", { n: 2 })} · zuletzt eingelesen`), LONG_MS);
    await openView("settings");
    await until("the row", () => text("settings-folders-value") === t("folders.row", { n: 2 }));
    return true;
  });

  await run("all_photos_by_month", async () => {
    await openView("photos");
    const wanted = FAMILY.flatMap(([month, photos]): [string | null, number[]][] => (month === null ? [["2021-12", [TENT]], [month, photos]] : [[month, photos]]));
    const found = await core();
    await until("the newest photos", () => same(shown().slice(0, 7), [OF_TOUR, 4, 2, 1, 3, 5, WOOD[0]]));
    const names = wanted.map(([month]) => monthName(month));
    const first = same(headings().slice(0, 6), names.slice(0, 6));
    const line = lineIn(AREA) === foundLine({ looks: false, found: EVERY, total: EVERY, unlabelled: EVERY, away: 0 });
    // Not all are in the document at once; a key leads to the end.
    click(tile(OF_TOUR)!);
    await until("the photo in large", viewOpen);
    pressKey("Escape");
    await until("the grid", () => !viewOpen() && document.activeElement === tile(OF_TOUR));
    pressKey("End");
    await until("the last photo", () => document.activeElement === tile(UNDATED));
    const last = same(headings().slice(-2), names.slice(-2)) && same(shown().slice(-2), [TENT, UNDATED]);
    const picture = tile(UNDATED)!.querySelector("img")!;
    await until("its picture", () => picture.naturalWidth > 0);
    pressKey("Home");
    await until("the first photo", () => document.activeElement === tile(OF_TOUR));
    return allTrue({ core: same(found, wanted), first, line, last }, { found: found.map(([month, photos]) => [month, photos.length]) });
  });

  await run("source_and_period", async () => {
    const options = [...$<HTMLSelectElement>("library-source").options].map(({ value }) => value);
    choose("library-source", "tours");
    await waitFor("the tours", [OF_TOUR]);
    choose("library-source", other);
    await waitFor("the second folder", [3, TENT]);
    choose("library-source", "all");
    choose("library-from", "2024");
    choose("library-to", "2024");
    await waitFor("a year", [2, 1, 3]);
    choose("library-month", "5");
    await waitFor("a month of it", [2, 1]);
    choose("library-from", "");
    choose("library-to", "");
    choose("library-month", "7");
    await waitFor("every July", [4, 5]);
    const button = text("library-labels-start") === t("labels.start.all");
    choose("library-month", "");
    // The end comes along with the beginning.
    choose("library-to", "2021");
    choose("library-from", "2023");
    const along = $<HTMLSelectElement>("library-to").value === "2023";
    await waitFor("that year", [5]);
    choose("library-from", "");
    choose("library-to", "");
    await until("all photos", () => shown()[0] === OF_TOUR && shown().length > 7);
    return allTrue({ options: same(options, ["all", "tours", family, other]), button, along });
  });

  await run("labelled_and_stopped", async () => {
    const { seconds_each, all: count } = await photoSearch.library();
    await until("how long it takes", () => text("library-labels-before") === durationLine(EVERY, seconds_each));
    // Slow enough that the page is told of each photo.
    await model({ op: "labels", left: 3, pace_ms: PACE_MS });
    click($("library-labels-start"));
    await untilCore("the fourth photo", async () => (await told()).asked === 4);
    await until("how far it is", () => /: 3 von \d+$/.test(farIn(AREA)));
    const during = seen("library-labels-stop") && !seen("library-labels-start");
    // Tours first, then the newest.
    typeInto(words(), "brücke");
    await until("what is labelled by now", () => same(shown(), [4]));
    await lookForNothing();
    click($("library-labels-stop"));
    await until("the button for the rest", () => seen("library-labels-start") && !seen("library-labels-stop"));
    await until("what is open", () => lineIn(AREA) === foundLine({ looks: false, found: EVERY, total: EVERY, unlabelled: EVERY - 3, away: 0 }));
    const { labelled, running } = await photoSearch.library();
    return allTrue({ all: count === EVERY, during, core: labelled === 3 && running === null });
  });

  await run("folder_gone_while_labelling", async () => {
    // The answer nobody wants any more, then none until the folder is gone.
    await model({ op: "labels", left: 1, pace_ms: 0 });
    await untilCore("the answer nobody wants", async () => (await told()).answered === 4);
    click($("library-labels-start"));
    await untilCore("a photo at the model", async () => (await told()).asked === 5);
    await inFolder({ op: "away", empty: false });
    await model({ op: "labels", left: null, pace_ms: 0 });
    await untilCore("the end of the run", async () => (await photoSearch.library()).running === null, LONG_MS);
    await until("why it is over", () => problemIn(AREA) === t("labels.problem.folder_away"));
    const { labelled, problem } = await photoSearch.library();
    // The one at the model, and the two that the other folder has.
    const core = labelled === 3 + 1 + 2 && problem === "folder_away" && (await told()).asked === 5 + 2;
    await inFolder({ op: "back" });
    await openSection("folders");
    await readAgain(family);
    await openView("photos");
    await until("the button for the rest", () => seen("library-labels-start"));
    return allTrue({ core }, { labelled, asked: (await told()).asked });
  });

  await run("went_on_and_asked_once_for_each", async () => {
    const { labelled: done } = await photoSearch.library();
    const { asked: before } = await told();
    click($("library-labels-start"));
    await untilCore("all labels", async () => {
      const { labelled, running } = await photoSearch.library();
      return labelled === EVERY && running === null;
    }, LONG_MS);
    await until("the end of the run", () => lineIn(AREA) === t("folders.photos.many", { n: EVERY }) && !seen("library-labels-start") && farIn(AREA) === "");
    const { asked } = await told();
    // What lies twice only once.
    return asked === before + EVERY - done || { asked, before, done };
  });

  await run("found_by_word_and_kind", async () => {
    const { asked: before } = await told();
    const found = {
      word: await look("wanderer", null, [4, 2], EVERY),
      umlaut: await look("HUETTEN", null, [3], EVERY),
      kind: await look("", "lodging", [3, TENT], EVERY),
      people: await look("", "people", [4, 2], EVERY),
      both: await look("brücke", "building", [4], EVERY),
      // It lies in a tour and in a folder.
      twice: await look("ufer", null, [OF_TOUR], EVERY),
    };
    choose("library-source", other);
    const in_source = await look("zelt", null, [TENT], 2);
    choose("library-source", "tours");
    const none = await look("zelt", null, [], 1);
    choose("library-source", "all");
    await lookForNothing();
    await until("all photos", () => shown()[0] === OF_TOUR && shown().length > 7);
    return allTrue({ ...found, in_source, none, no_model: (await told()).asked === before });
  });

  /** Whether the large view says all there is to say of this photo, and has its picture in full. */
  const isLarge = async (number: number) => {
    const info = await library.photo(hit(number));
    await until(`photo ${number} in large`, () => viewOpen() && inView("header strong").textContent === dateLine(info));
    await until("its picture in full", () => {
      const src = inView(".library-photo-picture img")?.getAttribute("src") ?? "";
      return src.includes(hit(number).id) && !src.includes("thumb") && inView<HTMLImageElement>(".library-photo-picture img").naturalWidth > 0;
    });
    const said = view().textContent!;
    const path = hit(number).tour ? info.path === null : info.path !== null && said.includes(info.path);
    return path && said.includes(info.label!.sentence) && said.includes(info.label!.words.join(" · ")) && note() === "";
  };

  await run("large_view_and_leafing", async () => {
    choose("library-month", "7");
    await waitFor("every July", [4, 5]);
    click(tile(4)!);
    const first = await isLarge(4);
    const words_seen = view().textContent!.includes("4. Juli 2025") && view().textContent!.includes("Ein Wanderer auf einer Brücke.");
    const before = seen("library-show-file") && !seen("library-to-tour") && $<HTMLButtonElement>("library-photo-prev").disabled;
    pressKey("ArrowRight");
    const next = await isLarge(5);
    const end = $<HTMLButtonElement>("library-photo-next").disabled;
    click($("library-photo-prev"));
    const back = await isLarge(4);
    pressKey("ArrowRight");
    await isLarge(5);
    pressKey("Escape");
    // The one seen last has the focus; a key opens it again.
    await until("the grid", () => !viewOpen() && document.activeElement === tile(5));
    pressKey("Enter");
    const by_key = await isLarge(5);
    click($("library-photo-close"));
    await until("the grid", () => !viewOpen());
    choose("library-month", "");
    return allTrue({ first, words_seen, before, next, end, back, by_key });
  });

  await run("from_the_large_view_to_the_tour", async () => {
    await until("all photos", () => shown()[0] === OF_TOUR && shown().length > 7);
    click(tile(OF_TOUR)!);
    const shows = (await isLarge(OF_TOUR)) && view().textContent!.includes(tour.name) && !seen("library-show-file");
    click($("library-to-tour"));
    await until("the photo in its tour", () => seen("view-tours") && large(hit(OF_TOUR).id));
    const there = $<HTMLInputElement>("track-name").value === tour.name;
    pressKey("Escape");
    // Back there, the grid is shown and not the photo.
    await openView("photos");
    await until("all photos", () => shown()[0] === OF_TOUR && shown().length > 7);
    return allTrue({ shows, there, closed: !viewOpen() && !$("library-scroll").inert });
  });

  /** A photo of the first folder while that is away: the search finds it, the large view says what is wrong. */
  const looksAway = async () => {
    await openView("photos");
    const found = await look("brücke", null, [4], EVERY);
    click(tile(4)!);
    await until("why it is not whole", () => note() === t("library.large.away"));
    const picture = inView<HTMLImageElement>(".library-photo-picture img");
    await until("the small picture", () => picture.isConnected && picture.naturalWidth > 0);
    const says = view().textContent!.includes("Ein Wanderer auf einer Brücke.") && !seen("library-show-file");
    pressKey("Escape");
    await until("the grid", () => !viewOpen());
    await lookForNothing();
    return found && says;
  };

  await run("folder_away_and_back", async () => {
    const { asked: before } = await told();
    await openSection("folders");
    const found: Record<string, boolean> = {};
    // Once the folder is gone, once an empty one is in its place, as where a disk is mounted.
    for (const empty of [false, true]) {
      const name = empty ? "empty" : "gone";
      await inFolder({ op: "away", empty });
      await readAgain(family);
      await until("not connected", () => isAway(family));
      const { photos, missing: gone } = await folderAt(familyPath);
      found[`${name}_card`] = factsOf(family).startsWith(t("folders.photos.many", { n: IN_FAMILY }));
      found[`${name}_core`] = photos === IN_FAMILY && gone === 0 && (await core()).flatMap(([, of]) => of).length === EVERY;
      found[`${name}_photo`] = await looksAway();
      await openView("settings");
      await until("the row", () => text("settings-folders-value").includes(t("folders.row.away", { n: 1 })));
      await openSection("folders");
      await inFolder({ op: "back" });
      await readAgain(family);
      await until("connected", () => !isAway(family));
    }
    await openView("photos");
    choose("library-month", "7");
    await waitFor("every July", [4, 5]);
    click(tile(4)!);
    found.back = await isLarge(4);
    pressKey("Escape");
    choose("library-month", "");
    const { labelled } = await photoSearch.library();
    return allTrue({ ...found, labels: labelled === EVERY, no_model: (await told()).asked === before });
  });

  await run("reading_stopped", async () => {
    await openSection("folders");
    // The reading comes to no end by itself.
    await inFolder({ op: "endless", on: true });
    const read_at = (await folderAt(familyPath)).read_at_ms;
    const stop = part(family, "stop");
    let reading = false;
    let again = false;
    let locked = false;
    try {
      click(part(family, "read"));
      // The broken file and the endless one. Base tells the page of the number only after half a second.
      await untilCore("the photos to read", async () => (await folderAt(familyPath)).reading?.total === 2);
      await until("the button to stop", () => stop.getClientRects().length > 0);
      reading = cardOf(family).querySelector(".book-progress span")!.textContent !== "";
      // Photos that were moved may just turn up there.
      await until("no way to remove the other folder", () => part(other, "remove").getAttribute("aria-disabled") === "true");
      asked.length = 0;
      click(part(other, "remove"));
      await sleep(NO_MS);
      const code = await photoFolders.remove(other).then(() => "removed", errorCode);
      locked = asked.length === 0 && code === "library_reading" && cardOf(other).textContent!.includes(t("folders.remove.later")) && (await photoFolders.list()).length === 2;
      click(stop);
      await until("the button to read", () => part(family, "read").getClientRects().length > 0 && stop.getClientRects().length === 0);
      const after = await folderAt(familyPath);
      again = after.reading === null && after.read_at_ms === read_at && after.photos === IN_FAMILY && after.missing === 0;
    } finally {
      await inFolder({ op: "endless", on: false });
    }
    await readAgain(family);
    const free = part(other, "remove").getAttribute("aria-disabled") === "false";
    return allTrue({ reading, again, locked, free, photos: (await folderAt(familyPath)).photos === IN_FAMILY });
  });

  await run("folder_at_another_place", async () => {
    const { asked: before } = await told();
    // Both folders are in it.
    page.autoFolder = () => setup.parent;
    click(part(family, "move"));
    await until("why it does not go", () => text("message").includes(t("error.folder_nested")));
    const refused = (await folderAt(familyPath)).id === family;
    const found: Record<string, boolean> = {};
    for (const [name, away, path] of [["there", true, setup.relocated], ["home", false, familyPath]] as const) {
      await inFolder({ op: "relocate", away });
      page.autoFolder = () => path;
      click(part(family, "move"));
      await untilCore("the folder read at its new place", async () => {
        const now = (await photoFolders.list()).find((folder) => folder.path === path);
        return now !== undefined && now.reading === null && now.read_at_ms !== null;
      }, LONG_MS);
      const { id, photos, missing: gone } = await folderAt(path);
      const { labelled, all: count } = await photoSearch.library();
      const { path: file } = await library.photo(hit(4));
      found[name] = id === family && photos === IN_FAMILY && gone === 0 && labelled === EVERY && count === EVERY && file?.startsWith(`${path}/`) === true;
    }
    await until("the card at rest", () => part(family, "read").getClientRects().length > 0);
    return allTrue({ refused, ...found, no_model: (await told()).asked === before });
  });

  await run("renamed_and_missing", async () => {
    const { asked: before } = await told();
    await inFolder({ op: "rename" });
    await inFolder({ op: "take_out" });
    // While Base may not open a file, the missing one could be behind it.
    await inFolder({ op: "lock", on: true });
    await openSection("folders");
    await readAgain(family);
    const closed = missing() === "" && (await photoFolders.tidyCount()) === 0;
    await inFolder({ op: "lock", on: false });
    await readAgain(family);
    await until("one is missing", () => missing() === t("folders.missing.one", { n: 1 }));
    await openView("photos");
    const gone = await look("muschel", null, [], EVERY - 1);
    const renamed = await look("blume", null, [5], EVERY - 1);
    click(tile(5)!);
    const path = (await isLarge(5)) && view().textContent!.includes(setup.moved);
    pressKey("Escape");
    await lookForNothing();
    return allTrue({ closed, gone, renamed, path, no_model: (await told()).asked === before });
  });

  await run("tidied_after_question", async () => {
    await openSection("folders");
    const question = tidyQuestion(await photoFolders.list(), 1);
    asked.length = 0;
    say(false);
    click(part(family, "tidy"));
    await until("the question", () => asked.length === 1);
    // Time enough for what must not happen.
    await sleep(NO_MS);
    const kept = (await photoFolders.tidyCount()) === 1 && (await folderAt(familyPath)).missing === 1 && asked.length === 1;
    say(true);
    click(part(family, "tidy"));
    await until("the message", () => text("message").includes(t("folders.tidied.one", { n: 1 })));
    await until("nothing missing", () => missing() === "");
    const twice = same(asked, [question, question]);
    // Put back, it is a new photo.
    await inFolder({ op: "put_back" });
    await readAgain(family);
    await openView("photos");
    await until("one without a label", () => lineIn(AREA) === foundLine({ looks: false, found: EVERY, total: EVERY, unlabelled: 1, away: 0 }));
    const { asked: before } = await told();
    click($("library-labels-start"));
    await until("all labels", () => lineIn(AREA) === t("folders.photos.many", { n: EVERY }) && farIn(AREA) === "");
    return allTrue({ kept, twice, one: (await told()).asked === before + 1 });
  });

  await run("folder_removed", async () => {
    await openSection("folders");
    const question = removeQuestion(await folderAt(otherPath));
    asked.length = 0;
    say(false);
    click(part(other, "remove"));
    await until("the question", () => asked.length === 1);
    await sleep(NO_MS);
    const still = await core({ source: { folder: other } });
    const kept = (await photoFolders.list()).length === 2 && same(still, [["2024-02", [3]], ["2021-12", [TENT]]]) && asked.length === 1;
    say(true);
    click(part(other, "remove"));
    await until("one card", () => cards().length === 1);
    const { asked: before } = await told();
    await openView("photos");
    const gone = await look("zelt", null, [], IN_FAMILY);
    // It is in the other folder too.
    const stays = await look("hütte", null, [3], IN_FAMILY);
    await lookForNothing();
    const sources = [...$<HTMLSelectElement>("library-source").options].map(({ value }) => value);
    return allTrue({ kept, asked: same(asked, [question, question]), gone, stays, sources: same(sources, ["all", "tours", family]), no_model: (await told()).asked === before });
  });

  await run(UNCHANGED, async () => {
    await inFolder({ op: "unchanged" });
    await inFolder({ op: "keep", what: { tour } });
    return true;
  });
}

async function restartSteps(run: Run, page: FoldersPage, setup: LibrarySelftestSetup, tour: MadeTour): Promise<void> {
  const { core, waitFor, look, lookForNothing } = toolsFor(setup, tour);
  const { asked } = answers(page);
  const [familyPath] = setup.folders;

  await run("all_there_after_a_restart", async () => {
    await openSection("folders");
    // One came while Base was closed: it looks by itself.
    await until("the folder with the new photo", () => cards().length === 1 && cards()[0]!.textContent!.includes(t("folders.photos.many", { n: IN_FAMILY + 1 })), LONG_MS);
    await openView("photos");
    const line = foundLine({ looks: false, found: IN_FAMILY + 1, total: IN_FAMILY + 1, unlabelled: 1, away: 0 });
    await until("one without a label", () => lineIn(AREA) === line);
    const found = await core();
    const late = same(found[1], ["2026-01", [LATE]]);
    const { labelled } = await photoSearch.library();
    typeInto(words(), "wanderer");
    await waitFor("the photos found", [4, 2]);
    await lookForNothing();
    return allTrue({ late, labels: labelled === IN_FAMILY, no_model: (await told()).asked === 0 });
  });

  await run("moved_to_the_folder_above", async () => {
    await openSection("folders");
    const { id } = await folderAt(familyPath);
    page.autoFolder = () => setup.parent;
    click(part(id, "move"));
    await untilCore("the folder read there", async () => {
      const now = (await photoFolders.list()).find((folder) => folder.id === id);
      return now?.path === setup.parent && now.reading === null && now.read_at_ms !== null;
    }, LONG_MS);
    // The other folder is in it too, with one photo more.
    const { photos, missing: gone } = await folderAt(setup.parent);
    const { labelled } = await photoSearch.library();
    return allTrue({ photos: photos === IN_FAMILY + 2, nothing_missing: gone === 0, labels: labelled === IN_FAMILY });
  });

  await run("last_folder_removed", async () => {
    await openSection("folders");
    const folder = await folderAt(setup.parent);
    const question = removeQuestion(folder);
    click(part(folder.id, "remove"));
    await until("no folder", () => cards().length === 0 && seen("folders-none"));
    await openView("photos");
    await waitFor("the photo of the tour", [OF_TOUR]);
    // It keeps what is known of it.
    const label = await look("ufer", null, [OF_TOUR], 1);
    await lookForNothing();
    return allTrue({ asked: same(asked, [question]) && question.includes(folderPath(folder)), label });
  });

  await run(UNCHANGED, async () => {
    await inFolder({ op: "unchanged" });
    return true;
  });
}
