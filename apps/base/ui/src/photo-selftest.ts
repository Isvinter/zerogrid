/**
 * The self-test of labelling and finding photos (`OUTDOOR_SELFTEST_PHOTOS=1`):
 * three invented tours with drawn photos, and an Ollama played in the process
 * of Base that knows each photo by its number (see `photo_selftest.rs`). Every
 * click lands on whatever lies on top at that place. What is seen is compared
 * with what the core says.
 *
 * With `OUTDOOR_SELFTEST_PHOTOS_PART=restart` it looks at the same data folder
 * after another start of the program, see `photo-selftest-restart.ts`.
 */
import { api, books, photoSearch } from "./api";
import { click, seen } from "./books-selftest";
import { errorCode, layoutProblems, openSection, openView, pressKey, sleep, text, until, untilCore } from "./diagnostics";
import { t } from "./i18n";
import { $, all, pressEnter, typeInto } from "./messages-selftest-tools";
import { restartSteps } from "./photo-selftest-restart";
import {
  act, allTrue, everywhere, farIn, field, hits, isSeen, kind, large, lineIn, live, problemIn, same, SETTINGS, tiles, told, toolsFor, TOUR,
  type Kept, type PhotosSelftestSetup, type Run,
} from "./photo-selftest-tools";
import { day, type ToursPanel } from "./tours";

const LONG_MS = 60_000;
const TOLD_MS = 600;
/** How many hits of all tours are shown at first. */
const FIRST_HITS = 60;

export async function photoSelfTest(panel: ToursPanel, setup: PhotosSelftestSetup): Promise<void> {
  const report: Record<string, unknown> = {};
  const layout = new Set<string>();
  const run: Run = async (name, check) => {
    try {
      report[name] = await check();
    } catch (e) {
      // Of others only the code, as they can name folders.
      report[name] = e instanceof Error ? e.message : errorCode(e);
    }
    layoutProblems().forEach((problem) => layout.add(`${name}: ${problem}`));
  };
  try {
    // Before anything is asked: only the played one is known.
    const { address, problem } = await books.models();
    if (address !== setup.ollama || problem !== null) throw new Error("the played Ollama does not answer");
    await openView("tours");
    if (setup.kept === null) await firstSteps(run, panel, setup);
    else await restartSteps(run, setup.kept);
    report.layout = layout.size === 0 || [...layout];
    report.ok = Object.values(report).every((value) => value === true);
  } catch (e) {
    report.ok = false;
    report.error = e instanceof Error ? e.message : errorCode(e);
  }
  await api.probeReport(report);
}

async function firstSteps(run: Run, panel: ToursPanel, { tours, extra }: PhotosSelftestSetup): Promise<void> {
  const tools = toolsFor(tours);
  const { sea, hut, wood, every, idOf, numberOf, state, isOver, shownNow, look, opened } = tools;
  const all_of_sea = sea.photos.map(([number]) => number);

  await run("only_one_button_at_first", async () => {
    await opened(sea);
    await until("the button", () => seen("tour-labels-start"));
    const { labelled, all: count, running } = await state(sea);
    return allTrue({
      button: text("tour-labels-start") === t("labels.start"),
      no_search: !isSeen("#photo-finder .photo-search") && lineIn(TOUR) === "" && farIn(TOUR) === "",
      photos: same(shownNow(), all_of_sea),
      core: labelled === 0 && count === sea.photos.length && running === null && (await told()).asked === 0,
    });
  });

  await run("labelled_and_stopped", async () => {
    // Slow enough that the page is told of each photo: that is at most twice a second.
    await act({ op: "labels", left: 2, pace_ms: TOLD_MS });
    click($("tour-labels-start"));
    // The third photo is with the model, which does not answer.
    await untilCore("the third photo", async () => (await told()).asked === 3);
    await until("how far it is", () => farIn(TOUR) === t("labels.running", { done: 2, total: 6 }));
    await until("the search", () => isSeen("#photo-finder .photo-search"));
    const { running } = await state(sea);
    const during = seen("tour-labels-stop") && !seen("tour-labels-start") && running?.done === 2 && running.total === 6 && !running.waiting;
    const usable = await look("gipfelkreuz", null, [1]);
    click($("tour-labels-stop"));
    await until("the button for the rest", () => seen("tour-labels-start") && !seen("tour-labels-stop"));
    await until("what is open", () => lineIn(TOUR) === [t("labels.found", { found: 1, all: 6 }), t("labels.open", { n: 4 })].join(" · "));
    const { labelled, running: after } = await state(sea);
    return allTrue({ during, usable, button: text("tour-labels-start") === t("labels.start.rest"), core: labelled === 2 && after === null });
  });

  await run("went_on", async () => {
    await act({ op: "labels", left: null, pace_ms: 0 });
    await untilCore("the answer nobody wants", async () => (await told()).answered === 3);
    click($("tour-labels-start"));
    await untilCore("all labels", async () => (await state(sea)).labelled === 6 && (await isOver()));
    await until("the end of the run", () => !seen("tour-labels-start") && !seen("tour-labels-stop") && farIn(TOUR) === "");
    await until("word of the end", () => live() === t("labels.done"));
    // The one that was stopped is asked for again: its first answer was not stored.
    const { asked } = await told();
    return asked === 3 + 4 || { asked };
  });

  await run("found_by_word_and_kind", async () => {
    const { asked } = await told();
    const pictures = all("#tab-photos button[data-id]");
    const found = {
      word: await look("gipfelkreuz", null, [1]),
      plural: await look("HUETTEN", null, [3]),
      inside_a_word: await look("berg", null, [1]),
      kind: await look("", "landscape", [1, 6]),
      people: await look("", "people", [2, 4]),
      both: await look("wanderer", "building", [4]),
      none: await look("wanderer", "detail", []),
    };
    // Back to all: the kind with a click, the word with the key.
    click(kind(null));
    field().focus();
    pressKey("Escape");
    await until("all photos", () => same(shownNow(), all_of_sea) && lineIn(TOUR) === "");
    return allTrue({
      ...found,
      emptied: field().value === "",
      same_tiles: tiles().every((tile, i) => tile === pictures[i]),
      no_model: (await told()).asked === asked,
    });
  });

  await run("large_view_says_what_it_shows", async () => {
    const filtered = await look("hütte", null, [3]);
    const strip = all("#filmstrip button[data-id]").filter((tile) => tile.getClientRects().length > 0).length === 6;
    const says = async (number: number) => {
      const { sentence, words } = (await photoSearch.label(idOf(number)))!;
      const shown = () => [...$("photo-label").children].map((p) => p.textContent);
      await until("the label", () => large(idOf(number)) && seen("photo-label") && same(shown(), [sentence, words.join(" · ")]));
      return sentence;
    };
    // As the click of a mouse does, and one of a script does not.
    tiles()[0]!.focus();
    click(tiles()[0]!);
    const first = (await says(3)) === "Eine Hütte mit einer Bank.";
    // The arrows go through all photos, not only those found.
    click($("photo-next"));
    const next = (await says(4)) === "Ein Wanderer auf einer Brücke.";
    pressKey("Escape");
    return allTrue({ filtered, strip, first, next, closed: !seen("photo-viewer"), still: same(shownNow(), [3]) });
  });

  await run("found_in_all_tours_and_opened", async () => {
    await opened(hut);
    // This one has no label, but others have.
    await until("the search", () => isSeen("#photo-finder .photo-search") && seen("tour-labels-start"));
    const empty = field().value === "" && (await state(hut)).labelled === 0;
    click(everywhere());
    await until("what to do", () => lineIn(TOUR) === t("labels.everywhere.empty") && tiles().length === 0);
    typeInto(field(), "gipfelkreuz");
    await until("the hit", () => hits().length === 1);
    const [hit] = hits();
    const { found } = await photoSearch.find({ text: "gipfelkreuz", shows: null }, "all");
    const core = found.length === 1 && found[0]!.media === hit!.dataset.photo && found[0]!.tour === sea.id;
    const named = numberOf(hit!.dataset.photo) === 1 && hit!.textContent === sea.name + day(found[0]!.time_ms!);
    hit!.focus();
    click(hit!);
    await until("the photo", () => large(idOf(1)));
    const there = $<HTMLInputElement>("track-name").value === sea.name;
    await until("the search in that tour", () => same(shownNow(), [1]));
    const off = !everywhere().checked && field().value === "gipfelkreuz" && hits().length === 0;
    pressKey("Escape");
    return allTrue({ empty, core, named, there, off });
  });

  await run("renamed_tour_among_the_hits", async () => {
    click(everywhere());
    await until("the hit", () => hits().length === 1);
    const [hit] = hits();
    const name = () => hit!.querySelector(".photo-hit-tour")!.textContent;
    const before = name() === sea.name;
    sea.name = "Uferweg";
    const title = $<HTMLInputElement>("track-name");
    typeInto(title, sea.name);
    pressEnter(title);
    title.blur();
    await untilCore("the new name", async () => (await api.trackDetail(sea.id)).record.name === sea.name);
    // Looked for again, the same tile has it.
    click(everywhere());
    await until("the photos of the tour", () => same(shownNow(), [1]));
    click(everywhere());
    await until("the new name", () => name() === sea.name && hits()[0] === hit);
    const { found } = await photoSearch.find({ text: "gipfelkreuz", shows: null }, "all");
    return allTrue({ before, core: found[0]?.tour_name === sea.name });
  });

  await run("switched_quickly", async () => {
    const own = () => !everywhere().checked && same(shownNow(), [1]) && hits().length === 0 && lineIn(TOUR) === t("labels.found", { found: 1, all: 6 });
    // It is on: off, on, off, before any answer.
    for (let i = 0; i < 3; i++) click(everywhere());
    await until("the photos of the tour", own);
    // Time enough for an answer that comes late.
    await sleep(700);
    const stays = own();
    for (let i = 0; i < 2; i++) click(everywhere());
    await sleep(700);
    return allTrue({ stays, again: own() });
  });

  await run("all_labelled_from_the_settings", async () => {
    await openSection("creative-models");
    await until("the count", () => lineIn(SETTINGS) === t("labels.all", { labelled: 6, all: every }));
    const button = text("all-labels-start") === t("labels.start.all");
    await act({ op: "labels", left: 3, pace_ms: TOLD_MS });
    click($("all-labels-start"));
    await until("how far it is", () => farIn(SETTINGS) === t("labels.running", { done: 3, total: every - 6 }));
    click($("all-labels-stop"));
    await until("the count", () => lineIn(SETTINGS) === t("labels.all", { labelled: 9, all: every }) && seen("all-labels-start"));
    const { labelled, running } = await state(null);
    return allTrue({ button, core: labelled === 9 && running === null });
  });

  await run("waits_for_a_book", async () => {
    // Slow enough that a book can be begun meanwhile.
    await act({ op: "labels", left: null, pace_ms: 250 });
    await act({ op: "hold_books", on: true });
    click($("all-labels-start"));
    await untilCore("the run", async () => (await state(null)).running !== null);
    await openView("creative");
    click($("books-new"));
    const box = () => all("#book-new-tours li").find((row) => row.querySelector(".book-tour-title")?.textContent === hut.name);
    await until("tours to choose", () => box() !== undefined);
    click(box()!.querySelector("input")!);
    await until("the look at the tour", () => !$<HTMLButtonElement>("book-new-create").disabled);
    click($("book-new-create"));
    await untilCore("the book at the model", async () => (await told()).book_waits, LONG_MS);
    await untilCore("the run that waits", async () => (await state(null)).running?.waiting === true);
    const { running, labelled } = await state(null);
    const { asked } = await told();
    const line = t("labels.waiting", { done: running!.done, total: running!.total });
    await openView("tours");
    await opened(wood);
    await until("the line in the tour", () => farIn(TOUR) === line && seen("tour-labels-stop"));
    await openSection("creative-models");
    await until("the line in the settings", () => farIn(SETTINGS) === line);
    // Time enough for a photo that is asked for all the same.
    await sleep(700);
    const stands = (await told()).asked === asked && (await state(null)).labelled === labelled && labelled < every;
    await act({ op: "labels", left: null, pace_ms: 0 });
    await act({ op: "hold_books", on: false });
    await untilCore("all labels", async () => (await state(null)).labelled === every && (await isOver()), LONG_MS);
    await until("the end of the run", () => lineIn(SETTINGS) === t("labels.all", { labelled: every, all: every }) && !seen("all-labels-start") && farIn(SETTINGS) === "");
    await untilCore("the book", async () => (await books.overview()).running === null, LONG_MS);
    const { books: made } = await books.overview();
    return allTrue({ stands, book: made.length === 1 && made[0]!.pages > 0 });
  });

  await run("more_hits_shown", async () => {
    await openView("tours");
    await opened(wood);
    await until("the search", () => isSeen("#photo-finder .photo-search"));
    click(everywhere());
    typeInto(field(), "wald");
    const count = wood.photos.length;
    await until("the first hits", () => hits().length === FIRST_HITS && lineIn(TOUR) === t("labels.found", { found: count, all: every }));
    const picture = hits()[0]!.querySelector("img")!;
    await until("the first picture", () => picture.naturalWidth > 0);
    click($("photo-hits-more"));
    await until("the other hits", () => hits().length === count);
    const focus = document.activeElement === hits()[FIRST_HITS];
    const no_more = !seen("photo-hits-more");
    const order = same(hits().map((hit) => hit.dataset.photo), wood.photos.map(([, id]) => id));
    // The newest tour first.
    typeInto(field(), "");
    click(kind("lodging"));
    await until("hits of two tours", () => same(hits().map((hit) => numberOf(hit.dataset.photo)), [11, 3]));
    return allTrue({ focus, no_more, order });
  });

  await run("added_photo_is_seen", async () => {
    await opened(sea);
    const filtered = await look("gipfelkreuz", null, [1]);
    await panel.importPaths([extra]);
    await until("all photos and the new one", () => tiles().length === 7);
    await until("what is open", () => lineIn(TOUR) === t("labels.open", { n: 1 }) && seen("tour-labels-start"));
    const { labelled, all: count } = await state(sea);
    return allTrue({ filtered, emptied: field().value === "", core: labelled === 6 && count === 7 });
  });

  await run("gone_ollama_leads_to_the_settings", async () => {
    await act({ op: "stop" });
    click($("tour-labels-start"));
    await until("why it does not begin", () => problemIn(TOUR) === t("labels.problem.ollama_silent"));
    const again = seen("tour-labels-start") && !seen("tour-labels-stop");
    // What is there is found without a model.
    typeInto(field(), "hütte");
    await until("the hut", () => same(shownNow(), [3]));
    const core = (await state(sea)).labelled === 6 && (await isOver());
    click($("tour-labels-settings"));
    await until("the settings", () => seen("view-creative-models"));
    await until("the count", () => lineIn(SETTINGS) === t("labels.all", { labelled: every, all: every + 1 }));
    const told_there = problemIn(SETTINGS) === t("labels.problem.ollama_silent") && !seen("all-labels-settings");
    return allTrue({ again, core, told_there });
  });

  const labels: Kept["labels"] = {};
  for (const [, id] of tours.flatMap(({ photos }) => photos)) labels[id] = await photoSearch.label(id);
  await act({ op: "keep", what: { tours, labels } });
}
