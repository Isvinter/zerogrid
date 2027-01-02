/**
 * The self-test of the reviews of a year (`OUTDOOR_SELFTEST_REVIEW=1`): an invented year
 * of tours and of drawn photos in two folders, with the faces of Emma and Oma, and a
 * played finder and Ollama, see `review_selftest.rs`. Every click lands on whatever lies
 * on top at that place, every key on what has the focus; what is seen is compared with
 * the core. The dialog for the file and the questions are answered here.
 *
 * With `OUTDOOR_SELFTEST_REVIEW_PART=restart` it looks at the same reviews after another
 * start of the program. The list is changed in `review-selftest-list.ts`, the book made
 * in `review-selftest-book.ts`, and who goes elsewhere meanwhile is in
 * `review-selftest-guards.ts`.
 */
import { invoke } from "@tauri-apps/api/core";
import { api, faces, people, photoFolders, photoSearch, reviews } from "./api";
import { click, seen } from "./books-selftest";
import { button, choose, hasFocus, input, MAKING_MS, shown, SHOWN_MS } from "./calendar-selftest-tools";
import { openView, text, until, untilCore } from "./diagnostics";
import { t } from "./i18n";
import { $, all, typeInto } from "./messages-selftest-tools";
import { allTrue, same } from "./photo-selftest-tools";
import { yearOfNew } from "./review-logic";
import { bookSteps, deletedAfterQuestion, finished, openBook, printWithEmptyPages } from "./review-selftest-book";
import { changeSteps } from "./review-selftest-change";
import { composedElsewhere, makingSteps, openingSteps } from "./review-selftest-guards";
import { listSteps, takenOut, type TakenOut } from "./review-selftest-list";
import { ReviewInSight, undone } from "./review-selftest-pages";
import { act, ListInSight, openList, part, rowOf, rows, type Kept, type ReviewSelftestSetup, type ReviewTools } from "./review-selftest-tools";
import { chapterKey } from "./review-list-logic";
import type { ReviewView } from "./review-view";
import { reportSteps } from "./selftest-run";
import type { ToursPanel } from "./tours";

const UNCHANGED = "photos_and_tours_unchanged";
const [EMMA, OMA] = ["Emma", "Oma"];
/** Deleted on the way, to see what becomes of the list. */
const DELETED = "Waldweg";
const FAMILY = "Unsere Familie";

export async function reviewSelfTest(view: ReviewView, tours: ToursPanel, setup: ReviewSelftestSetup): Promise<void> {
  const questions: string[] = [];
  let yes = false;
  view.autoConfirm = (question) => (questions.push(question), yes);
  await reportSteps(UNCHANGED, setup.ollama, async (run) => {
    const tools: ReviewTools = { run, view, tours, setup, questions, answer: (now) => (yes = now) };
    if (setup.kept === null) await firstSteps(tools);
    else await restartSteps(tools, setup.kept);
  });
}

/** The tours with their photos but the one that is deleted, the persons and the folders: Base only reads them for a review. */
async function readOnly(): Promise<string> {
  const { persons, ignored } = await people.overview();
  // Not when it was read last: that is at every start.
  const folders = (await photoFolders.list()).map(({ id, path, photos }) => [id, path, photos]);
  const tours = (await api.tracksList()).filter(({ name }) => name !== DELETED);
  const details = await Promise.all(tours.map(({ id }) => api.trackDetail(id)));
  return JSON.stringify([details, persons, ignored, folders]);
}

/** The folders are read and their photos labelled, and Emma and Oma have their names: other self-tests do that by hand. */
async function prepare({ folders, with: many }: ReviewSelftestSetup): Promise<void> {
  for (const folder of folders) await photoFolders.add(folder);
  await untilCore("the photos", async () => (await photoFolders.list()).every(({ reading, read_at_ms }) => reading === null && read_at_ms !== null), MAKING_MS);
  await faces.setOn(true);
  await untilCore("the faces", async () => (await faces.state()).running === null && (await people.overview()).groups.length === 2, MAKING_MS);
  const { groups } = await people.overview();
  for (const [i, name] of [EMMA, OMA].entries()) {
    await people.name(groups.find(({ size }) => size === many[i])!.faces, [], name!, null);
  }
  await photoSearch.start("library");
  await untilCore("the labels", async () => (await photoSearch.state(null)).running === null, MAKING_MS);
}

const radio = (name: "span" | "kind", value: string) => document.querySelector<HTMLInputElement>(`#review-new-${name} input[value="${value}"]`)!;
const extent = (value: string) => document.querySelector<HTMLElement>(`#review-new-extent [data-extent="${value}"]`)!;
const person = (name: string) => all("#review-new-persons button").find((one) => one.textContent === name)!;
const sources = () => all("#review-new-sources .review-source > .check:first-child input, #review-source-tours, #review-source-flights") as HTMLInputElement[];

/** Opens the form and waits until it knows the folders and persons. */
async function openForm(): Promise<void> {
  await openView("creative");
  click($("reviews-new"));
  await until("the form", () => seen("review-new-form") && !button("review-new-compose").disabled && sources().length === 4);
}

/** A script cannot type into the parts of a date: what the field reports then. */
function enterDay(id: string, day: string): void {
  input(id).focus();
  input(id).value = day;
  for (const type of ["input", "change"]) input(id).dispatchEvent(new Event(type, { bubbles: true }));
}

/** The form, and a list of each kind. Fills in the ids of the two drafts. */
async function formSteps({ run, view, setup }: ReviewTools, ids: { year: string; family: string }): Promise<void> {
  const none = async () => (await reviews.overview()).reviews.length === 0;

  await run("form_with_presets", async () => {
    await openForm();
    const year = $<HTMLSelectElement>("review-new-year");
    const now = yearOfNew(new Date());
    const presets = same(
      [year.value, input("review-new-title").value, input("review-new-below").value, radio("kind", "outdoor").checked],
      [String(now), String(now), t("reviews.new.below.first"), true],
    );
    const normal = all("#review-new-extent button").map((one) => one.getAttribute("aria-pressed")).join() === "false,true,false";
    const everything = sources().every(({ checked }) => checked) && all("#review-new-persons button").map((one) => one.getAttribute("aria-pressed")).join() === "false,false";
    const names = same(all("#review-new-persons button").map((one) => one.textContent), [EMMA, OMA]);
    choose("review-new-year", String(setup.year));
    const follows = input("review-new-title").value === String(setup.year);
    // Twelve months are the most, and the first day comes first.
    click(radio("span", "days"));
    const days = same([input("review-new-from").value, input("review-new-to").value], [`${setup.year}-01-01`, `${setup.year}-12-31`]) && !shown(year);
    const refused = async (from: string, to: string, why: string) => {
      enterDay("review-new-from", from);
      enterDay("review-new-to", to);
      click($("review-new-compose"));
      await until("what is wrong with the days", () => text("review-new-form").includes(why));
      return (await none()) && seen("review-new-form");
    };
    const long = await refused(`${setup.year}-01-01`, `${setup.year + 1}-01-01`, t("reviews.new.wrong.long"));
    const order = await refused(`${setup.year}-05-02`, `${setup.year}-05-01`, t("reviews.new.wrong.order"));
    // Days of which there is nothing: no draft is left of them.
    const nothing = await refused(`${setup.year}-01-02`, `${setup.year}-01-03`, t("error.review_nothing"));
    for (const box of sources()) click(box);
    const source = text("review-new-found") === t("reviews.new.wrong.sources") && button("review-new-compose").disabled;
    return allTrue({ presets, normal, everything, names, follows, days, long, order, nothing, source });
  });

  await run("always_outdoors_until_it_is_taken_back", async () => {
    const folder = (await photoFolders.list()).find(({ path }) => path === setup.folders[1])!.id;
    const box = () => input(`review-outdoor-${folder}`);
    const stored = async () => (await reviews.form()).folders.filter(({ always_outdoor }) => always_outdoor).map(({ id }) => id);
    await openForm();
    const before = !box().checked && (await stored()).length === 0;
    click(box());
    await untilCore("the tick", async () => same(await stored(), [folder]));
    // It is there again the next time.
    await openForm();
    const there = box().checked;
    click(box());
    await untilCore("the tick to be gone", async () => (await stored()).length === 0);
    return allTrue({ before, there });
  });

  await run("list_for_the_family", async () => {
    await openForm();
    click(radio("kind", "family"));
    typeInto(input("review-new-title"), FAMILY);
    // Another year does not take away what was typed.
    choose("review-new-year", String(setup.year));
    click(extent("short"));
    click(person(EMMA!));
    // "Berge" is not for this one.
    click(sources().find((box) => box.parentElement!.textContent!.includes("Berge"))!);
    click($("review-new-compose"));
    await until("the list", () => seen("review-list") && view.shownId() !== null, SHOWN_MS);
    ids.family = view.shownId()!;
    const list = new ListInSight(ids.family);
    const now = await list.drawn();
    const { order, folders, tours } = (await list.open()).asked;
    const asked = same([order.kind, order.extent, order.title, order.persons.length, folders?.length, tours], ["family", "short", FAMILY, 1, 1, true]);
    // May has too few photos for a chapter.
    const months = same(now.chapters.map(({ title, days }) => [title, days.length]), [["März", 5], ["Dezember", 5]]);
    const counts_nothing = now.between === null && now.loose.length === 0 && now.chapters.every(({ values }) => values === "") && now.chapters[0]!.days.every(({ values }) => values === "");
    // Months can be neither joined nor split.
    click(part(chapterKey(now.chapters[0]!.id), "more"));
    const offers = all(".zg-menu [role=menuitem]").map((one) => one.dataset.action);
    click(part(chapterKey(now.chapters[0]!.id), "more"));
    // Nor do they have a text, for which keywords would be.
    const no_words = now.chapters.every(({ id }) => !shown(part(chapterKey(id), "keywords")));
    return allTrue({ asked, months, counts_nothing, offers: same(offers, ["rename", "leave_out"]), no_words, focus: hasFocus() }, { offers });
  });

  await run("composed_while_elsewhere", async () => {
    await openForm();
    choose("review-new-year", String(setup.year));
    click(extent("short"));
    const { id, gathers, still } = await composedElsewhere();
    ids.year = id;
    await openView("creative");
    await until("the draft in the list", () => rowOf(id)?.dataset.kind === "draft" && rows().length === 2);
    const facts = rowOf(id)!.textContent!;
    return allTrue({ gathers, still, facts: [t("reviews.draft"), t("reviews.kind.outdoor"), String(setup.year)].every((one) => facts.includes(one)) });
  });
}

async function firstSteps(tools: ReviewTools): Promise<void> {
  const { run, view, setup } = tools;
  const ids = { year: "", family: "" };
  const [year, family] = [() => ids.year, () => ids.family];
  let before = "";

  await run("folders_labelled_and_persons_named", async () => {
    await prepare(setup);
    await act({ op: "remember" });
    before = await readOnly();
    return true;
  });
  await formSteps(tools, ids);
  await listSteps(tools, year);
  await openingSteps(tools, year);
  let out: TakenOut;
  await run("photo_taken_out_before_the_book", async () => {
    out = await takenOut(tools, year());
    return out.others.length > 0;
  });
  await bookSteps(tools, year, family);
  let draft = "";
  await run("draft_kept_for_the_restart", async () => {
    draft = view.shownId()!;
    return (await new ListInSight(draft).drawn()).chapters.length === 6;
  });
  await changeSteps(tools, year, () => out);
  await makingSteps(tools, family, year);
  await run("printed_with_empty_pages", () => printWithEmptyPages(view, family()));
  await run("deleted_after_question", async () => {
    await openBook(view, family());
    return deletedAfterQuestion(tools, family());
  });

  await run(UNCHANGED, async () => {
    await act({ op: "unchanged" });
    return (await readOnly()) === before || "a tour, a folder or a person changed";
  });

  await run("kept_for_the_restart", async () => {
    const [book, list] = (await Promise.all([year(), draft].map((id) => reviews.open(id)))).map((open) => JSON.stringify(open));
    await act({ op: "keep", what: { made: year(), draft, book: book!, list: list!, read_only: before } });
    return true;
  });
}

async function restartSteps(tools: ReviewTools, kept: Kept): Promise<void> {
  const { run, view } = tools;

  await run("all_there_after_a_restart", async () => {
    await openView("creative");
    await until("both in the list", () => rows().length === 2);
    await openBook(view, kept.made);
    const book = JSON.stringify(await reviews.open(kept.made)) === kept.book;
    const list = await openList(view, kept.draft);
    return allTrue({ book, list: JSON.stringify(await list.open()) === kept.list });
  });

  await run("list_changed_after_a_restart", async () => {
    const list = new ListInSight(kept.draft);
    const { chapters } = await list.list();
    const now = await list.change(() => click(part(chapterKey(chapters[3]!.id), "tick")));
    return now.chapters[3]!.ticked !== chapters[3]!.ticked;
  });

  await run("change_taken_back_after_a_restart", async () => {
    await openBook(view, kept.made);
    const book = new ReviewInSight(kept.made);
    await book.undo();
    await undone(t("calendars.changed.colour"));
    return !(await book.open()).undo;
  });

  await run("first_one_deleted_after_question", async () => {
    await openBook(view, kept.made);
    return deletedAfterQuestion(tools, kept.made);
  });

  await run("second_one_made_without_the_first", async () => {
    const list = await openList(view, kept.draft);
    const { chapters } = await list.list();
    click($("review-make"));
    await finished(view, kept.draft);
    const names = (await list.open()).made!.pages.map(({ name }) => name).filter((name) => name.endsWith(", Anfang"));
    return names.length === chapters.filter(({ ticked }) => ticked).length || names;
  });

  await run("nothing_left_once_it_is_deleted", async () => {
    const deleted = await deletedAfterQuestion(tools, kept.draft);
    return allTrue({ deleted: deleted === true, folders: (await act<number>({ op: "folders" })) === 0, rows: rows().length === 0 }, { deleted });
  });

  await run(UNCHANGED, async () => {
    await act({ op: "unchanged" });
    return (await readOnly()) === kept.read_only || "a tour, a folder or a person changed";
  });
}

/** `null` outside of this self-test. */
export const reviewSetup = () => invoke<ReviewSelftestSetup | null>("selftest_review");
