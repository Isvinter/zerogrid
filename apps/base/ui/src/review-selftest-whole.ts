/**
 * The steps of the review self-test that look at a finished review as a whole, see
 * `review-selftest-change.ts`: a photo that was taken out in its list is nowhere in it, and
 * after changes of every kind, one after the other, it is printed and taken back to the start.
 */
import { reviews, type MadeReview } from "./api";
import { click } from "./books-selftest";
import { arrow, button, ctrlZ, enterOn, input, markOn, SHOWN_MS } from "./calendar-selftest-tools";
import { pressKey, sleep, text, until, untilCore } from "./diagnostics";
import { $ } from "./messages-selftest-tools";
import { allTrue, same } from "./photo-selftest-tools";
import { fills, save } from "./review-selftest-book";
import type { TakenOut } from "./review-selftest-list";
import { at, photosOn, type ReviewInSight, roomy, spots, tiles } from "./review-selftest-pages";
import type { ReviewTools } from "./review-selftest-tools";

/** The page in sight is this one, by the picture of it. */
const isPicture = (made: MadeReview, page: number) => {
  const image = document.querySelector<HTMLImageElement>("#review-stage .book-page > img");
  return at() === page && image!.src.includes(`k=${encodeURIComponent(made.pages[page]!.key)}&`) && text("review-sheet-title") === made.pages[page]!.name;
};

export async function wholeSteps({ run }: ReviewTools, now: () => ReviewInSight, out: () => TakenOut): Promise<void> {
  await run("photo_taken_out_is_nowhere", async () => {
    const book = now();
    const { photo, others } = out();
    const made = await book.made();
    const has = (one: string | null, id: string) => one !== null && one.includes(id);
    const on_no_page = made.pages.every((_, page) => photosOn(made, page).every((one) => !has(one, photo)));
    const wrong: string[] = [];
    let beside = 0;
    for (const { page, name, fields, takes_photo } of made.pages) {
      if (fields.length === 0 && !takes_photo) continue;
      const { kept, chapter } = await reviews.candidates(book.id, page);
      const offered = [...kept, ...chapter].map((one) => one.photo);
      if (offered.some((one) => has(one, photo))) wrong.push(name);
      if (others.every((other) => offered.some((one) => has(one, other)))) beside++;
    }
    // Nor is it among those that are seen, where the others of its day are.
    const on = made.pages.findIndex(({ page }, i) => typeof page === "object" && "photos" in page && photosOn(made, i).some((one) => others.some((other) => has(one, other))));
    await book.go(on);
    await book.choosePhoto(on, photosOn(made, on).findIndex((one) => one !== null));
    await book.showPhotos();
    const seen = [...tiles("kept"), ...tiles("chapter")].map((tile) => tile.dataset.photo!);
    const in_sight = seen.every((one) => !has(one, photo)) && others.every((other) => seen.some((one) => has(one, other)));
    pressKey("Escape");
    return allTrue({ on_no_page, offered_nowhere: wrong.length === 0, others_are: beside > 0, in_sight }, { wrong, beside });
  });

  let before = "";
  let start: MadeReview;
  let steps = 0;

  await run("changed_in_every_way", async () => {
    const book = now();
    start = await book.made();
    before = await book.state();
    const { chapter } = roomy(start);
    const press = async (id: string) => {
      await until(`${id} to take a click`, () => !button(id).disabled, SHOWN_MS);
      await book.change(() => click($(id)));
      steps++;
    };
    const write = async (key: "title" | "below" | "text" | "place", words: string) => {
      await book.write(key, words);
      steps++;
    };
    await book.goTo("cover");
    await write("title", "Emma und Paul");
    await write("below", "Von Oma erzählt");
    await book.change(() => click(input("review-optional-map")));
    steps++;
    await book.goTo({ opener: chapter });
    await write("title", "Ein Anfang");
    await write("text", "Opa kam auch.");
    await press("review-colour-chapter");
    const page = { photos: [chapter, 0] as [number, number] };
    const here = await book.goTo(page);
    for (const count of [4, 3]) if ((await book.page(here)).fields.length !== count) await press(`review-count-${count}`);
    await press("review-cut");
    await press("review-colour");
    await write("place", "Bei Oma");
    await book.choosePhoto(here, 0);
    await book.showPhotos();
    await book.change(() => click(tiles("kept").find((one) => one.getAttribute("aria-pressed") !== "true" && !["", null].includes(markOn(one)))!));
    steps++;
    pressKey("Escape");
    for (const i of photosOn(await book.made(), here).keys()) {
      if (photosOn(await book.made(), here)[i] === null) continue;
      await book.choosePhoto(here, i);
      if ($("review-crop").getClientRects().length > 0) break;
    }
    await until("that it can be moved", () => !button("review-crop").disabled, SHOWN_MS);
    click($("review-crop"));
    const had = await book.state();
    for (const key of ["ArrowRight", "ArrowDown", "ArrowLeft", "ArrowUp"]) {
      arrow(key);
      await sleep(100);
      if ($("review-crop-reset").getClientRects().length > 0) break;
    }
    await untilCore("the crop", async () => (await book.state()) !== had, SHOWN_MS);
    steps++;
    click($("review-crop"));
    await book.drawn();
    await press("review-photo-out");
    await press("review-insert");
    await book.drawn(here + 1);
    // It may have come with what was just left out.
    if (spots("empty:").length === 0) {
      await book.choosePhoto(at(), 0);
      await press("review-photo-out");
      pressKey("Escape");
    }
    click(spots("empty:")[0]!);
    await until("photos to choose", () => tiles("kept").length > 0, SHOWN_MS);
    await book.change(() => click(tiles("kept").find((one) => markOn(one) === "")!));
    steps++;
    pressKey("Escape");
    await book.goTo("numbers");
    await press("review-hide");
    // The last page for photos there is.
    const made = await book.made();
    const last = made.pages.map(({ page: name }) => typeof name === "object" && "photos" in name).lastIndexOf(true);
    await book.go(last);
    await press("review-remove");
    const { pages } = await book.made();
    return allTrue({ pages: pages.length === start.pages.length - 2 }, { steps, pages: [start.pages.length, pages.length] });
  });

  await run("printed_after_changes", async () => {
    const made = await now().made();
    const print = await save("print");
    const words = print.words.replace(/\s+/g, " ");
    // Without the pages that are empty or hidden.
    const filled = { ...made, pages: made.pages.filter(({ empty }) => !empty) };
    const size = print.size![0] > made.size.width && print.size![1] > made.size.height;
    const has = ["Emma und Paul", "Von Oma erzählt", "Ein Anfang", "Opa kam auch.", "Bei Oma"].filter((one) => !words.includes(one));
    return allTrue({ pages: fills(filled, print), size, has: has.length === 0 }, { has, pages: [made.pages.length, made.blank_pages, print.pages] });
  });

  await run("all_taken_back_page_by_page_as_it_was", async () => {
    const book = now();
    // With the keys and with the button, in turn.
    for (let i = 0; i < steps; i++) {
      $("review-sheet-title").focus();
      await book.undo(i % 2 === 0 ? () => void ctrlZ() : () => enterOn($("review-undo")));
    }
    const as_it_was = (await book.state()) === before;
    $("review-sheet-title").focus();
    pressKey("Home");
    const wrong: string[] = [];
    for (const [page, { name }] of start.pages.entries()) {
      if (page > 0) pressKey("ArrowRight");
      await until(`page ${page} as it was`, () => isPicture(start, page), SHOWN_MS).catch(() => wrong.push(name));
    }
    return allTrue({ as_it_was, pages: same(wrong, []) }, { wrong, steps });
  });
}
