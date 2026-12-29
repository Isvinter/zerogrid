/** The part `restart` of the photos self-test, see `photo-selftest.ts`: the labels are still there, and the rest can be labelled. */
import { photoSearch, type PhotoLabel } from "./api";
import { click, seen } from "./books-selftest";
import { openView, until, untilCore } from "./diagnostics";
import { t } from "./i18n";
import { $, typeInto } from "./messages-selftest-tools";
import { act, allTrue, farIn, field, isSeen, lineIn, live, same, told, toolsFor, TOUR, type Kept, type Run } from "./photo-selftest-tools";

export async function restartSteps(run: Run, { tours, labels }: Kept): Promise<void> {
  const { sea, every, state, isOver, shownNow, opened } = toolsFor(tours);

  await run("labels_survive_restart", async () => {
    // In one order: that of the names is another one after the file.
    const plain = (label: PhotoLabel | null) => label && [label.shows, label.people, label.words, label.sentence];
    let kept = 0;
    for (const [id, label] of Object.entries(labels)) if (label !== null && same(plain((await photoSearch.label(id)).label), plain(label))) kept++;
    await opened(sea);
    await until("the search", () => isSeen("#photo-finder .photo-search"));
    typeInto(field(), "wanderer");
    const line = [t("labels.found", { found: 2, all: 7 }), t("labels.open", { n: 1 })].join(" · ");
    await until("the photos found", () => same(shownNow(), [2, 4]) && lineIn(TOUR) === line);
    return allTrue({ kept: every > 0 && kept === every, no_model: (await told()).asked === 0 }, { kept, every });
  });

  await run("run_ended_out_of_sight", async () => {
    await act({ op: "labels", left: 0, pace_ms: 0 });
    click($("tour-labels-start"));
    await untilCore("the photo at the model", async () => (await told()).asked === 1);
    await until("how far it is", () => farIn(TOUR) === t("labels.running", { done: 0, total: 1 }));
    const said = live();
    // To the book, where other photos are looked at, and away while they are.
    await openView("creative");
    const book = () => document.querySelector<HTMLElement>("#books-list > li .zg-list-head");
    const page = () => document.querySelector<HTMLImageElement>("#book-stage img")?.dataset.part;
    const photo = () => document.querySelector<HTMLElement>('.book-spot[data-place^="photo:"]');
    await until("the book", () => book() !== null);
    click(book()!);
    await until("its cover", () => seen("book-finished") && page() === "0");
    click($("book-next"));
    await until("a photo in it", () => page() === "1" && photo() !== null);
    click(photo()!);
    click($("book-photo-other"));
    await until("photos to choose, and the search", () => isSeen(".book-tiles button") && isSeen("#book-edit .photo-search"));
    await openView("plan");
    const closed = $("book-photo-other").getAttribute("aria-expanded") === "false" && document.querySelector(".book-tiles button") === null;
    await act({ op: "labels", left: null, pace_ms: 0 });
    await untilCore("the end of the run", async () => (await state(null)).labelled === every + 1 && (await isOver()));
    await openView("tours");
    await until("the line without a run", () => farIn(TOUR) === "" && lineIn(TOUR) === t("labels.found", { found: 2, all: 7 }));
    const { found } = await photoSearch.find({ text: "muschel", shows: "detail" }, "all");
    return allTrue({
      closed,
      done: !seen("tour-labels-start") && !seen("tour-labels-stop"),
      // What went on out of sight is not said now.
      quiet: live() === said,
      core: found.length === 1 && (await told()).asked === 1,
    });
  });
}
