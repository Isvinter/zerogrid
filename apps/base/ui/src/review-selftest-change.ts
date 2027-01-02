/**
 * The steps of the review self-test in which a finished review is changed, see
 * `review-selftest.ts`. They change a copy, which is deleted at the end; the one it was
 * made from must stay as it is. Typing while Base still works on a change is in
 * `review-selftest-typing.ts`, a text written anew in `review-selftest-writing.ts`.
 */
import { reviews, type MadeReview } from "./api";
import { click, menuItem, seen } from "./books-selftest";
import { arrow, button, clickTwice, ctrlZ, drag, enterOn, hasFocus, input, instead, markOn, NO_MS, shown } from "./calendar-selftest-tools";
import { pressKey, sleep, text, until, untilCore } from "./diagnostics";
import { t } from "./i18n";
import { $, all, pressEnter, typeInto } from "./messages-selftest-tools";
import { SHOWN_MS } from "./pages-selftest";
import { allTrue, same } from "./photo-selftest-tools";
import { deletedAfterQuestion, finished, inPageMenu, openBook, save } from "./review-selftest-book";
import { at, chosen, enter, field, isSeen, isTold, photosOf, photosOn, ReviewInSight, roomy, said, spots, tiles, undone } from "./review-selftest-pages";
import { openerOf } from "./review-edit-logic";
import type { TakenOut } from "./review-selftest-list";
import { act, rows, type ReviewTools } from "./review-selftest-tools";
import { typingSteps } from "./review-selftest-typing";
import { wholeSteps } from "./review-selftest-whole";
import { leftOpen, writingSteps } from "./review-selftest-writing";

const COPY = "Jahr zum Ändern";
const focused = () => document.activeElement?.id ?? "";

/** `id`: the finished review of the year. `out`: the photos that were taken out in its list, see `takenOut`. */
export async function changeSteps(tools: ReviewTools, id: () => string, out: () => TakenOut): Promise<void> {
  const { run, view } = tools;
  let original = "";
  let book: ReviewInSight;

  await run("copied_to_be_changed", async () => {
    const made = await openBook(view, id());
    original = JSON.stringify(await reviews.open(id()));
    const folders = await act<number>({ op: "folders" });
    await inPageMenu("copy");
    await until("the dialog", () => $<HTMLDialogElement>("review-copy").open && focused() === "review-copy-name");
    const proposes = input("review-copy-name").value !== "" && input("review-copy-name").value !== String(tools.setup.year);
    typeInto(input("review-copy-name"), COPY);
    pressEnter(input("review-copy-name"));
    await until("the copy", () => !$<HTMLDialogElement>("review-copy").open && view.shownId() !== id(), SHOWN_MS);
    await finished(view, view.shownId()!);
    book = new ReviewInSight(view.shownId()!);
    await book.drawn();
    await until("word of it", () => said() === t("calendars.copy.done", { title: COPY }));
    const { entry, undo, made: copy } = await book.open();
    const alike = same(copy!.pages.map(({ id: one, name }) => [one, name]), made.pages.map(({ id: one, name }) => [one, name]));
    const named = entry.title === COPY && text("review-title") === COPY;
    const more = (await act<number>({ op: "folders" })) === folders + 1;
    return allTrue({ proposes, alike, named, nothing_to_undo: !undo && !shown($("review-undo")), more, focus: hasFocus() });
  });
  await pageSteps(tools, () => book);
  await textSteps(tools, () => book);
  await photoSteps(tools, () => book);
  await typingSteps(tools, () => book);
  await writingSteps(tools, () => book);
  await wholeSteps(tools, () => book, out);

  await run("copy_deleted_and_the_first_one_as_it_was", async () => {
    await openBook(view, book.id);
    const empty = await leftOpen(tools, book);
    const before = rows().length;
    const deleted = await deletedAfterQuestion(tools, book.id);
    // What was written for it stays nowhere, also not out of sight.
    return allTrue({ deleted: deleted === true, empty: empty(), rows: rows().length === before - 1 || before === 0, same: JSON.stringify(await reviews.open(id())) === original }, { deleted });
  });

  // To be taken back after the restart.
  await run("changed_for_the_restart", async () => {
    await openBook(view, id());
    const first = new ReviewInSight(id());
    await first.goTo("cover");
    await first.change(() => click($("review-colour-chapter")));
    return (await first.open()).undo;
  });
}

async function pageSteps({ run }: ReviewTools, now: () => ReviewInSight): Promise<void> {
  await run("buttons_of_each_page", async () => {
    const book = now();
    const { pages, optional } = await book.made();
    const wrong: string[] = [];
    for (const [on, { page, name, fields, takes_photo, texts, actions }] of pages.entries()) {
      await book.go(on);
      const isPhotos = typeof page === "object" && "photos" in page;
      const wanted: Record<string, boolean> = {
        "review-count-1": isPhotos,
        "review-photo": !isPhotos && (fields.length > 0 || takes_photo),
        "review-insert": actions.insert !== null,
        // But for the only page of a month, which has none to open it.
        "review-remove": isPhotos && (photosOf({ pages }, page.photos[0]).length > 1 || openerOf({ pages }, page.photos[0]) !== null),
        "review-hide": optional.some((one) => one.page === page),
        "review-optional": page === "cover",
        "review-write": texts.some(({ what }) => what === "text"),
        "review-proposed": actions.as_proposed === false,
        ...Object.fromEntries((["title", "below", "text", "place"] as const).map((key) => [`review-edit-${key}`, texts.some(({ what }) => what === key)])),
      };
      for (const [id, is] of Object.entries(wanted)) if (shown($(id)) !== is) wrong.push(`${name}: ${id}`);
      if (text("review-sheet-title") !== name) wrong.push(`${name}: title`);
      if (actions.other_colour !== (shown($("review-colour")) || shown($("review-colour-chapter")))) wrong.push(`${name}: colour`);
    }
    // The list of a review is on the same page, with names of its own.
    const ids = all("[id]").map(({ id }) => id);
    wrong.push(...ids.filter((id, i) => ids.indexOf(id) !== i).map((id) => `twice: ${id}`));
    return wrong.length === 0 || wrong;
  });

  await run("page_changed_and_as_proposed", async () => {
    const book = now();
    const { on } = roomy(await book.made());
    await book.go(on);
    const before = await book.state();
    const first = (await book.page(on)).fields.length;
    let steps = 0;
    const wrong: string[] = [];
    const change = async (name: string, press: () => void, is: (made: MadeReview, had: MadeReview) => boolean) => {
      const had = await book.made();
      const made = await book.change(press);
      steps++;
      if (!is(made, had)) wrong.push(name);
      if (!hasFocus()) wrong.push(`${name}: focus`);
    };
    for (const n of [1, 2, 3, 4].filter((one) => one !== first)) {
      await change(`count ${n}`, () => enterOn($(`review-count-${n}`)), ({ pages }) => pages[on]!.fields.length === n);
      if ($(`review-count-${n}`).getAttribute("aria-pressed") !== "true") wrong.push(`count ${n}: button`);
    }
    const areas = ({ pages }: MadeReview) => JSON.stringify(pages[on]!.fields.map(({ x, y, w, h }) => [x, y, w, h]));
    if ((await book.page(on)).actions.other_cut) await change("cut", () => enterOn($("review-cut")), (made, had) => areas(made) !== areas(had));
    else wrong.push("no other cut");
    await change("colour", () => enterOn($("review-colour")), (made, had) => made.pages[on]!.key !== had.pages[on]!.key);
    await change("as proposed", () => enterOn($("review-proposed")), ({ pages }) => pages[on]!.fields.length === first && pages[on]!.actions.as_proposed === true);
    const gone = !shown($("review-proposed")) && focused() === "review-undo";
    return allTrue({ gone, back: await book.back(before, steps), right: wrong.length === 0 }, { wrong });
  });

  await run("page_in_and_out", async () => {
    const book = now();
    const had = await book.made();
    const { on } = roomy(had);
    await book.go(on);
    const before = await book.state();
    let sent = 0;
    const { change } = reviews;
    const twice = (id: string) =>
      instead(reviews, { change: (...its) => (sent++, change(...its)) }, async () => {
        const made = await book.change(() => clickTwice($(id)));
        await sleep(NO_MS);
        return made;
      });
    const more = await twice("review-insert");
    // Its picture may take its time.
    await until("the new page", () => at() === on + 1, SHOWN_MS);
    const there = more.pages.length === had.pages.length + 1;
    const inserted = said() === t("reviews.edit.was.inserted", { page: more.pages[on + 1]!.name }) && hasFocus();
    const less = await twice("review-remove");
    const gone = same(less.pages.map(({ id }) => id), had.pages.map(({ id }) => id));
    const removed = said() === t("reviews.edit.was.removed", { page: more.pages[on + 1]!.name }) && hasFocus();
    const once = sent === 2;
    // Taken back it is there again, and comes into sight from wherever one is.
    await book.goTo("cover");
    ctrlZ();
    await until("the page that came back", () => at() === on + 1, SHOWN_MS);
    await book.drawn(on + 1);
    await undone(t("reviews.changed.removed"));
    await book.undo(ctrlZ);
    await undone(t("reviews.changed.inserted"));
    return allTrue({ there, inserted, gone, removed, once, back: (await book.state()) === before }, { sent });
  });

  await run("map_hidden_and_shown_again", async () => {
    const book = now();
    const had = await book.made();
    const on = await book.goTo("map");
    const { name } = had.pages[on]!;
    const before = await book.state();
    const without = await book.change(() => click($("review-hide")));
    const hidden = without.pages.every(({ page }) => page !== "map") && at() === on;
    const told = said().includes(t("reviews.edit.was.hidden", { page: name })) && said().includes(t("reviews.edit.was.hidden.back")) && hasFocus();
    await book.goTo("cover");
    const tick = () => input("review-optional-map");
    const all_there = all("#review-optional input").length === had.optional.length && !tick().checked;
    tick().focus();
    const again = await book.change(() => click(tick()));
    const back = again.pages[on]!.page === "map" && tick().checked && document.activeElement === tick() && at() === 0;
    const shows = said() === t("reviews.edit.was.shown", { page: name });
    return allTrue({ hidden, told, all_there, back, shows, as_it_was: await book.back(before, 2) });
  });
}

async function textSteps({ run, view }: ReviewTools, now: () => ReviewInSight): Promise<void> {
  await run("texts_typed", async () => {
    const book = now();
    const { chapter, on } = roomy(await book.made());
    const before = await book.state();
    await book.goTo("cover");
    click(field("title"));
    typeInto(field("title"), "Emma und Opa");
    await book.change(() => pressKey("Enter"));
    await until("the title above", () => text("review-title") === "Emma und Opa");
    await book.write("below", "Ein Jahr am See");
    const cover = (await book.open()).entry.title === "Emma und Opa" && (await book.text("cover", "below")).text === "Ein Jahr am See";
    // Turning stores what was typed.
    const opener = { opener: chapter };
    await book.goTo(opener);
    const title = await book.text(opener, "title");
    typeInto(field("title"), "Rund um den See");
    typeInto(field("text"), "Paul war dabei.");
    await book.go(on);
    enter("place");
    typeInto(field("place"), "Bei Oma");
    click($("review-prev"));
    await until("the page before", () => at() === on - 1, SHOWN_MS);
    const { page } = await book.page(on);
    await untilCore("all three", async () => (await book.text(opener, "text")).text === "Paul war dabei." && (await book.text(page, "place")).text === "Bei Oma");
    await book.goTo(opener);
    const typed = field("title").value === "Rund um den See" && field("text").value === "Paul war dabei.";
    // Without a title the proposed one is back; a text stays empty, until its button brings it back.
    await book.write("title", "");
    const proposed = field("title").value === title.proposed && !shown($("review-proposed-title"));
    await book.write("text", "");
    const empty = field("text").value === "" && shown($("review-proposed-text"));
    await book.change(() => enterOn($("review-proposed-text")));
    const { text: now_, proposed: was, own } = await book.text(opener, "text");
    const brought = now_ === was && !own && field("text").value === was && hasFocus();
    const back = await book.back(before, 8);
    return allTrue({ cover, typed, proposed, empty, brought, back, title: text("review-title") === COPY });
  });

  await run("text_too_long_is_told", async () => {
    const book = now();
    await book.go(roomy(await book.made()).on);
    const before = await book.state();
    await book.write("place", "W".repeat(80));
    const hint = () => text("review-hints").includes(t("reviews.hint.long.place"));
    const told = hint();
    return allTrue({ told, back: await book.back(before, 1), gone: !hint() });
  });

  await run("saved_with_what_is_typed", async () => {
    const book = now();
    const { on } = roomy(await book.made());
    await book.go(on);
    const before = await book.state();
    enter("place");
    typeInto(field("place"), "Musterhafen");
    const names: string[] = [];
    const { autoSave } = view;
    view.autoSave = (name) => (names.push(name), autoSave!(name));
    const pdf = await save("screen");
    view.autoSave = autoSave;
    const made = await book.made();
    const pages = pdf.pages === made.pages.length && pdf.words.includes("Musterhafen");
    // With another change it is no longer of this review.
    const old = text("review-saved");
    const back = await book.back(before, 1);
    return allTrue({ pages, name: names[0]!.includes(COPY), told: old !== "", back, outdated: text("review-saved") !== old }, { names });
  });
}

async function photoSteps({ run }: ReviewTools, now: () => ReviewInSight): Promise<void> {
  await run("photo_exchanged", async () => {
    const book = now();
    const { on } = roomy(await book.made());
    await book.go(on);
    const before = await book.state();
    const photo = await book.choosePhoto(on, 0);
    // Only the photo is meant now.
    const alone = !shown(field("place")) && !shown($("review-insert")) && isSeen("review-photo-other", "review-photo-out");
    await book.showPhotos();
    const heads = ["calendars.photo.kept", "reviews.photo.chapter"].every((head) => text("review-photos").includes(t(head as "reviews.photo.chapter")));
    const taken = tiles("kept").find((one) => one.getAttribute("aria-pressed") !== "true" && !["", t("reviews.photo.this")].includes(markOn(one)!))!;
    const other = taken.dataset.photo!;
    const swapped = await book.change(() => enterOn(taken));
    const swap = photosOn(swapped, on).includes(other) && swapped.pages.some((_, page) => page !== on && photosOn(swapped, page).includes(photo));
    const follows = chosen() === `photo:${other}` && hasFocus();
    const free = [...tiles("kept"), ...tiles("chapter")].find((one) => markOn(one) === "");
    const put = free === undefined || photosOn(await book.change(() => click(free)), on).includes(free.dataset.photo!);
    const back = await book.back(before, free === undefined ? 1 : 2);
    pressKey("Escape");
    return allTrue({ alone, heads, swap, follows, put, back, nothing: chosen() === null, focus: hasFocus() }, { free: free !== undefined });
  });

  await run("photo_of_the_cover_by_its_button", async () => {
    const book = now();
    await book.goTo("cover");
    const before = await book.state();
    enterOn($("review-photo"));
    await until("photos to choose", () => tiles("kept").length > 0 && chosen()?.startsWith("photo:") === true, SHOWN_MS);
    const one_name = text("review-photo") === text("review-photo-other");
    const no_way_out = !shown($("review-photo-out")) && text("review-photos").includes(t("reviews.photo.kept.book"));
    const tile = tiles("kept").find((one) => one.getAttribute("aria-pressed") !== "true")!;
    const made = await book.change(() => click(tile));
    const there = photosOn(made, 0)[0] === tile.dataset.photo;
    pressKey("Escape");
    return allTrue({ one_name, no_way_out, there, focus: focused() === "review-photo", back: await book.back(before, 1) });
  });

  await run("crop_moved", async () => {
    const book = now();
    const { on } = roomy(await book.made());
    await book.go(on);
    const before = await book.state();
    let photo = "";
    for (const i of photosOn(await book.made(), on).keys()) {
      photo = await book.choosePhoto(on, i);
      if (shown($("review-crop"))) break;
    }
    const crop = async () => (await book.page(on)).fields.find((one) => one.photo === photo)!.shown!;
    const where = async () => JSON.stringify((await crop()).crop);
    const proposed = await where();
    const moving = () => document.querySelector<HTMLElement>("#review-stage .book-spot.moving");
    const start = async () => {
      await until("that it can be moved", () => !button("review-crop").disabled, SHOWN_MS);
      click($("review-crop"));
      await until("the photo that moves", () => moving() !== null && document.activeElement === moving(), SHOWN_MS);
    };
    await start();
    // One of the two directions has room.
    for (const key of ["ArrowRight", "ArrowDown", "ArrowLeft", "ArrowUp"]) {
      arrow(key);
      await sleep(100);
      if (shown($("review-crop-reset"))) break;
    }
    await untilCore("where the keys moved it", async () => (await where()) !== proposed, SHOWN_MS);
    await book.change(() => click($("review-crop-reset")));
    const reset = !(await crop()).crop_edited && (await where()) === proposed && moving() === null && hasFocus();
    await start();
    let by = 40;
    drag(moving()!, by, by);
    await sleep(100);
    if (!shown($("review-crop-reset"))) drag(moving()!, (by = -40), by);
    await untilCore("where it was pulled to", async () => (await where()) !== proposed, SHOWN_MS);
    const pulled = await where();
    // Half the way back, and off to another window with the button held.
    drag(moving()!, -by / 2, -by / 2, true);
    await untilCore("where the window was left", async () => (await where()) !== pulled, SHOWN_MS);
    // Neither that nor the click after the mouse let go ended it.
    const holds = moving() !== null && chosen() === `photo:${photo}` && !document.body.classList.contains("book-moving");
    click($("review-crop"));
    await book.drawn();
    const own = (await crop()).crop_edited;
    await book.change(() => click($("review-crop-automatic")));
    const automatic = !(await crop()).crop_edited && (await where()) === proposed;
    pressKey("Escape");
    for (let i = 0; i < 8 && (await book.state()) !== before; i++) await book.undo();
    return allTrue({ reset, holds, own, automatic, back: (await book.state()) === before });
  });

  await run("left_out_to_an_empty_page", async () => {
    const book = now();
    const { on } = roomy(await book.made());
    await book.go(on);
    const before = await book.state();
    await book.change(() => click($("review-count-1")));
    await book.choosePhoto(on, 0);
    let sent = 0;
    const { change } = reviews;
    const made = await instead(reviews, { change: (...its) => (sent++, change(...its)) }, async () => {
      await book.change(() => clickTwice($("review-photo-out")));
      await sleep(NO_MS);
      return book.made();
    });
    const once = sent === 1 && hasFocus();
    const empty = made.pages[on]!.empty && same(photosOn(made, on), [null]) && text("review-hints") === t("reviews.hint.empty");
    // It is not in the PDF.
    const pdf = await save("screen");
    const left = pdf.pages === made.pages.length - 1;
    click(spots("empty:")[0]!);
    await until("photos to choose", () => tiles("kept").length > 0, SHOWN_MS);
    const tile = tiles("kept").find((one) => markOn(one) === "")!;
    const filled = photosOn(await book.change(() => click(tile)), on)[0] === tile.dataset.photo;
    pressKey("Escape");
    return allTrue({ once, empty, left, filled, back: await book.back(before, 3) }, { sent, pages: [pdf.pages, made.pages.length] });
  });

  await run("refused_change_is_told", async () => {
    const book = now();
    const { on } = roomy(await book.made());
    await book.go(on);
    const before = await book.state();
    const fails = () => Promise.reject({ code: "review_photo_gone", message: "x" });
    const reason = t("error.review_photo_gone");
    const isReason = (words: string) => said() === words && isTold(words);
    await instead(reviews, { change: fails }, async () => {
      click($("review-colour"));
      await until("the reason", () => isReason(reason), SHOWN_MS);
    });
    // The values of the tours are still being made: no page comes, and none goes.
    const away = () => Promise.reject({ code: "review_values_away", message: "x" });
    await instead(reviews, { change: away }, async () => {
      for (const id of ["review-insert", "review-remove"]) {
        click($(id));
        await until("the reason", () => isReason(t("error.review_values_away")), SHOWN_MS);
      }
      await sleep(NO_MS);
    });
    const waits = at() === on && isReason(t("error.review_values_away")) && hasFocus();
    const none = (await book.state()) === before && menuItem("copy") === null && seen("review-pane");
    await book.change(() => click($("review-colour")));
    return allTrue({ none, waits, gone: said() === "", back: await book.back(before, 1) });
  });
}
