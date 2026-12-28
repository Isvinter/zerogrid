/**
 * Steps of the part `change` of the books self-test: the labels that come by
 * themselves (`labelSteps`), what the user wants of a new text (`wishSteps`),
 * and another photo by what it shows (`findSteps`).
 */
import { books, photoSearch, type OpenBook } from "./api";
import { placeName, shown, textOf } from "./book-edit-logic";
import { act, click, seen } from "./books-selftest";
import { allTrue, button, candidates, changeOf, chosen, drawn, SHOWN_MS, spot, spotsOf, tiles } from "./books-selftest-change";
import { pressKey, text, until, untilCore } from "./diagnostics";
import { t } from "./i18n";
import { $, all, pressEnter, typeInto } from "./messages-selftest-tools";

type Run = (name: string, check: () => Promise<unknown>) => Promise<void>;

/** A book has just been made, and nobody asked for labels. */
export async function labelSteps(run: Run, id: string): Promise<void> {
  await run("photos_labelled_by_itself", async () => {
    const { tours } = (await books.open(id)).order;
    await untilCore(
      "the labels",
      async () => {
        const { labelled, all: count, running } = await photoSearch.state(tours);
        return count > 0 && labelled === count && running === null;
      },
      60_000,
    );
    return true;
  });
}

/** `caption` and `day` are places with a text on the spread `part`, which is in sight. */
export async function wishSteps(run: Run, id: string, caption: string, day: string): Promise<void> {
  const wish = () => $<HTMLTextAreaElement>("book-text-wish");
  const WISH = "Das Wetter weglassen, dafür den Kiosk";
  const which = { Caption: caption.slice("caption:".length) };
  const captionNow = async () => shown(textOf(await books.open(id), which));

  await run("wish_sent_and_kept", async () => {
    const before = await captionNow();
    click(spot(caption)!);
    await until("a model", () => !button("book-text-write").disabled);
    const empty = wish().value === "" && !wish().readOnly;
    await act({ op: "say", words: "Der Kiosk am Weg" });
    await act({ op: "hold", on: true });
    typeInto(wish(), WISH);
    const taken = pressEnter(wish());
    const runs = text("book-text-status") === t("books.write.running") && button("book-text-write").disabled;
    // Nothing can be typed there now, and the cursor stays.
    const locked = wish().readOnly && document.activeElement === wish();
    await act({ op: "hold", on: false });
    await until("the proposal", () => seen("book-text-proposed") && text("book-text-proposed") === "Der Kiosk am Weg", SHOWN_MS);
    const asked = await act<boolean>({ op: "asked", words: WISH });
    const kept = wish().value === WISH && !wish().readOnly;
    click($("book-text-keep"));
    return allTrue({ empty, taken, runs, locked, asked, kept, after_the_answer: wish().value === WISH, text_stays: (await captionNow()) === before });
  });

  await run("wish_kept_after_a_failure", async () => {
    // Nobody on the photos is known: such a caption is refused, twice.
    await act({ op: "say", words: "Ein Wanderer am Weg" });
    pressEnter(wish());
    await until("word of it", () => text("book-text-status") === t("books.write.nothing"), SHOWN_MS);
    await act({ op: "say", words: null });
    return wish().value === WISH && !wish().readOnly;
  });

  await run("wish_is_for_one_text", async () => {
    wish().focus();
    pressKey("Escape");
    const left = chosen() === null;
    click(spot(caption)!);
    const after_escape = wish().value === WISH;
    click(spotsOf("photo:")[0]!);
    click(spot(caption)!);
    const after_a_photo = wish().value === WISH;
    click(spot(day)!);
    const elsewhere = wish().value === "";
    click(spot(caption)!);
    const gone = wish().value === "";
    pressKey("Escape");
    return allTrue({ left, after_escape, after_a_photo, elsewhere, gone });
  });
}

/** Leaves the spread `part`, which is in sight, as it was. */
export async function findSteps(run: Run, id: string, part: number): Promise<void> {
  const open = (): Promise<OpenBook> => books.open(id);
  const search = () => document.querySelector<HTMLInputElement>('#book-edit .photo-search input[type="text"]')!;
  const offered = () => tiles().map((tile) => tile.dataset.photo!);
  const count = () => document.querySelector("#book-edit .photo-labels-said p")!.textContent;

  await run("photo_found_by_what_it_shows", async () => {
    const { photo } = (await open()).parts[part]!.photos[0]!;
    click(spot(`photo:${photo}`)!);
    await candidates();
    await until("the search", () => search().getClientRects().length > 0, SHOWN_MS);
    const before = offered();
    // One of the four words of the played model that finds a photo not in the book.
    const { photos } = await open();
    const found = async (words: string) => {
      const { found: fit } = await photoSearch.find({ text: words, shows: null }, { photos: before });
      return before.filter((one) => fit.some(({ media }) => media === one));
    };
    let [word, wanted, hits]: [string, string | undefined, string[]] = ["", undefined, []];
    for (word of ["Hütte", "Kuh", "Brunnen", "Zelt"]) {
      hits = await found(word);
      wanted = hits.find((one) => !(one in photos));
      if (wanted !== undefined && hits.length < before.length) break;
    }
    if (wanted === undefined) return "no word finds a new photo";
    typeInto(search(), word);
    await until("the photos found", () => JSON.stringify(offered()) === JSON.stringify(hits), SHOWN_MS);
    const line = count() === t("labels.found", { found: hits.length, all: before.length });
    await changeOf(id, part, () => click(tiles().find((tile) => tile.dataset.photo === wanted)!));
    const now = await open();
    const there = now.parts[part]!.photos[0]!.photo === wanted && chosen() === `photo:${wanted}`;
    // The search goes on among the photos there are to choose from now.
    await until("the photos without that one", () => !offered().includes(wanted), SHOWN_MS);
    const stays = search().value === word;
    const what = placeName(now, { key: "", what: "photo", photo: wanted });
    const row = all("#book-changes li").find((one) => one.querySelector("span")!.textContent === t("books.change.replaced", { what }))!;
    await changeOf(id, part, () => click(row.querySelector("button")!));
    pressKey("Escape");
    await drawn(id, part);
    const back = (await open()).parts[part]!.photos[0]!.photo === photo;
    return allTrue({ line, there, stays, back }, { found: hits.length, all: before.length });
  });
}
