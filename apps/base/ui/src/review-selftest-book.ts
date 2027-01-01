/**
 * The steps of the review self-test in which its book is made, leafed through and saved,
 * and its list taken for another one, see `review-selftest.ts`.
 */
import { reviews, type MadeReview, type OpenReview } from "./api";
import { click, menuItem, seen } from "./books-selftest";
import { button, MAKING_MS, NO_MS, SHOWN_MS } from "./calendar-selftest-tools";
import { pressKey, sleep, text, until, untilCore } from "./diagnostics";
import { t } from "./i18n";
import { $ } from "./messages-selftest-tools";
import { act as ollama, allTrue, same, told } from "./photo-selftest-tools";
import { act, ListInSight, openList, part, rowOf, rows, toRow, type Pdf, type ReviewTools } from "./review-selftest-tools";
import { chapterKey } from "./review-list-logic";
import { OWN_TITLE, PROPOSED } from "./review-selftest-list";
import type { ReviewView } from "./review-view";

const image = () => document.querySelector<HTMLImageElement>("#review-stage .book-page > img");
/** The page whose picture is in sight. */
const at = () => Number(image()?.dataset.part ?? -1);
export const finished = (view: ReviewView, id: string) =>
  until("the finished review", () => seen("review-finished") && seen("review-pane") && view.shownId() === id && at() >= 0, MAKING_MS);

export async function openBook(view: ReviewView, id: string): Promise<MadeReview> {
  click(await toRow(id));
  await finished(view, id);
  return (await reviews.open(id)).made!;
}

/** Something in the menu of the page of a review. */
export async function inPageMenu(action: string): Promise<void> {
  click($("review-more"));
  await until("the menu", () => menuItem(action) !== null);
  click(menuItem(action)!);
}

/** Saves the review in sight, and reads what came of it. */
async function save(kind: "screen" | "print"): Promise<Pdf & { told: string }> {
  click($("review-pdf"));
  await until("the menu of the PDF", () => menuItem(kind) !== null);
  const old = $("review-saved").firstElementChild;
  click(menuItem(kind)!);
  await until("the PDF", () => !button("review-pdf").disabled && $("review-saved").firstElementChild !== old && text("review-saved") !== "", MAKING_MS);
  return { ...(await act<Pdf>({ op: "pdf" })), told: text("review-saved") };
}

/** A print has empty pages at its end, up to a number that four divides. */
const fills = ({ pages, blank_pages }: MadeReview, print: Pdf) => print.pages === pages.length + blank_pages && print.pages % 4 === 0 && blank_pages < 4;

/** The family's review is too short to fill a print: Base adds empty pages and tells it. */
export async function printWithEmptyPages(view: ReviewView, id: string): Promise<unknown> {
  const made = await openBook(view, id);
  const n = made.blank_pages;
  const print = await save("print");
  const told = print.told.includes(t(`reviews.pdf.blank.${n === 1 ? "one" : "many"}`, { n }));
  return allTrue({ some: n > 0, filled: fills(made, print), told }, { pages: [made.pages.length, n, print.pages] });
}

export async function bookSteps({ run, view, setup }: ReviewTools, id: () => string, other: () => string): Promise<void> {
  let list: ListInSight;
  let ordered: OpenReview;

  await run("made_alone_cancelled_and_resumed", async () => {
    list = await openList(view, id());
    // The model is held: the review stands still at its first question.
    await ollama({ op: "hold_books", on: true });
    click($("review-make"));
    await untilCore("the question for the model", async () => (await told()).book_waits, MAKING_MS);
    await until("how far it is", () => seen("review-progress") && /\d/.test(text("review-progress")));
    const hidden = !seen("review-list") && !seen("review-pane") && (await list.open()).list === null;
    click($("rail-creative"));
    await until("the list", () => rowOf(id())?.dataset.kind === "running");
    const alone = button("books-new").disabled && button("calendars-new").disabled && text("creative-busy") === t("reviews.busy");
    // A list can be put together and changed all the same, but there is no second book.
    const free = !button("reviews-new").disabled;
    await openList(view, other());
    const waits = button("review-make").disabled && text("review-make-why") === t("reviews.busy");
    click(await toRow(id()));
    await until("its page", () => seen("review-cancel"));
    click($("review-cancel"));
    await ollama({ op: "hold_books", on: false });
    await until("the halted review", () => seen("review-halted"), MAKING_MS);
    await until("its list", () => seen("review-list"), SHOWN_MS);
    const halted = (await list.open()).entry.stage === "stopped" && !seen("review-make") && text("review-reason") === t("books.halted.stopped");
    // Until there is a book the list can be changed.
    const now = await list.drawn();
    const day = now.chapters[1]!.days[0]!;
    const changed = await list.change(() => click(part(`day ${now.chapters[1]!.id} ${day.date}`, "tick")));
    const off = changed.chapters[1]!.days[0]!.ticked === false;
    ordered = await list.open();
    click($("review-resume"));
    await finished(view, id());
    const { entry, made, list: gone } = await list.open();
    const right = entry.stage === "finished" && gone === null && made!.pages.length === entry.pages && !seen("review-list");
    return allTrue({ hidden, alone, free, waits, halted, off, right });
  });

  await run("pages_turned", async () => {
    const made = (await list.open()).made!;
    const { pages } = made;
    const last = pages.length - 1;
    const was: [number, string][] = [];
    const turn = async (how: () => void, to: number) => {
      how();
      await until(`page ${to}`, () => at() === to && image()!.src.includes(encodeURIComponent(pages[to]!.key)), SHOWN_MS);
      was.push([at(), text("review-at")]);
    };
    await turn(() => pressKey("Home"), 0);
    const begin = button("review-prev").disabled;
    await turn(() => pressKey("ArrowRight"), 1);
    await turn(() => click($("review-next")), 2);
    await turn(() => pressKey("End"), last);
    const end = button("review-next").disabled;
    await turn(() => click($("review-prev")), last - 1);
    await turn(() => pressKey("Home"), 0);
    const names = pages.map(({ name }) => name);
    const right = same(
      was,
      [0, 1, 2, last, last - 1, 0].map((page) => [page, names[page]]),
    );
    // The chapters that have a tick, by their place in the list, and none of the others.
    const begins = names.filter((name) => name.endsWith(", Anfang"));
    const chapters = same(begins, ordered.list!.chapters.flatMap(({ ticked }, place) => (ticked ? [`Kapitel ${place + 1}, Anfang`] : [])));
    // About as many as the list said.
    const size = Math.abs(pages.length - ordered.list!.pages) <= 4 && new Set(pages.map(({ key }) => key)).size === pages.length;
    return allTrue({ begin, end, right, chapters, size, first: names[0] === "Deckblatt" }, { names, expected: ordered.list!.pages });
  });

  await run("saved_as_pdf", async () => {
    const made = await openBook(view, id());
    const files: string[] = [];
    view.autoSave = (name) => (files.push(name), setup.pdf);
    const screen = await save("screen");
    const print = await save("print");
    const words = screen.words.replace(/\s+/g, " ");
    const has = (...those: string[]) => those.every((one) => words.includes(one));
    const { width, height } = made.size;
    return allTrue(
      {
        files: same(files, [`Rückblick ${setup.year}.pdf`, `Rückblick ${setup.year}.pdf`]),
        screen: screen.pages === made.pages.length && same(screen.size, [width, height]),
        print: fills(made, print) && print.size![0] > width && print.size![1] > height,
        titles: has(OWN_TITLE, ...ordered.list!.chapters.filter(({ ticked }) => ticked).map(({ title }) => title), String(setup.year), "Unterwegs"),
        // What the model made of the keywords of two chapters; the others have nothing it could tell.
        texts: has(...setup.texts.map(([, told]) => told), "Vier Tage auf Ski im Februar."),
        without: ordered.list!.chapters.every(({ ticked, title }) => ticked || !has(title)) && !has(PROPOSED[0]!),
        end: has("Höhepunkte"),
      },
      { files, sizes: [screen.size, print.size], pages: [screen.pages, print.pages, made.blank_pages], words },
    );
  });

  await run("list_changed_for_another_book", async () => {
    const before = JSON.stringify(await reviews.open(id()));
    await inPageMenu("list");
    await until("the new draft", () => view.shownId() !== id() && seen("review-list"), SHOWN_MS);
    const draft = new ListInSight(view.shownId()!);
    const there = await draft.drawn();
    const alike = same(there.chapters, ordered.list!.chapters) && same(there.left_out, ordered.list!.left_out);
    const { entry } = await draft.open();
    const named = entry.stage === "draft" && entry.title === String(setup.year) && rows().length > 0;
    await draft.change(() => click(part(chapterKey(there.chapters[3]!.id), "tick")));
    const untouched = JSON.stringify(await reviews.open(id())) === before;
    return allTrue({ alike, named, untouched });
  });
}

/** Deletes the review in sight with its menu: not without the answer "yes". */
export async function deletedAfterQuestion({ view, questions, answer }: ReviewTools, id: string): Promise<unknown> {
  const { title } = (await reviews.open(id)).entry;
  const before = await act<number>({ op: "folders" });
  const asked = questions.length;
  answer(false);
  await inPageMenu("delete");
  await sleep(NO_MS);
  const kept = (await act<number>({ op: "folders" })) === before && view.shownId() === id && (seen("review-pane") || seen("review-list"));
  answer(true);
  await inPageMenu("delete");
  await until("the list", () => seen("view-creative") && rowOf(id) === null, SHOWN_MS);
  answer(false);
  const question = t("reviews.delete.confirm", { title });
  const gone = (await act<number>({ op: "folders" })) === before - 1;
  return allTrue({ kept, asked: same(questions.slice(asked), [question, question]), gone, focus: document.activeElement?.id === "reviews-new" });
}
