/**
 * The steps of the review self-test in which the user goes elsewhere while Base still
 * looks for an answer, see `review-selftest.ts`: nothing comes into sight that nobody
 * waits for any more, nothing is told of it, and what was asked for is done all the same.
 */
import { books, reviews, type OpenReview } from "./api";
import { click, menuItem, seen } from "./books-selftest";
import { instead, MAKING_MS, NO_MS, SHOWN_MS } from "./calendar-selftest-tools";
import { gate, openView, sleep, text, until, untilCore } from "./diagnostics";
import { t } from "./i18n";
import { $ } from "./messages-selftest-tools";
import { allTrue, same } from "./photo-selftest-tools";
import { chapterKey } from "./review-list-logic";
import { atTheModel, message, modelHeld, openList, part, rowOf, rows, toRow, type ReviewTools } from "./review-selftest-tools";

/** "Touren" stays in sight, and nothing is told. */
async function nothingComes(): Promise<boolean> {
  await sleep(NO_MS);
  return seen("view-tours") && !seen("review-list") && !seen("review-pane") && message() === "";
}

/** Presses "Zusammenstellen" in the form in sight and goes to "Touren" meanwhile; returns the new draft. */
export async function composedElsewhere(): Promise<{ id: string; gathers: boolean; still: boolean }> {
  const before = new Set((await reviews.overview()).reviews.map(({ id }) => id));
  const held = gate();
  const { compose } = reviews;
  let sent = false;
  const late: typeof compose = (asked) => {
    sent = true;
    return held.opened.then(() => compose(asked));
  };
  return instead(reviews, { compose: late }, async () => {
    click($("review-new-compose"));
    // Who leaves before the core is asked has no draft.
    await until("that Base gathers", () => sent && text("review-new-found") === t("reviews.gathering"));
    const gathers = $<HTMLButtonElement>("review-new-compose").disabled;
    await openView("tours");
    held.open();
    let id = "";
    await untilCore("the draft", async () => {
      id = (await reviews.overview()).reviews.find((one) => !before.has(one.id))?.id ?? "";
      return id !== "";
    });
    return { id, gathers, still: await nothingComes() };
  });
}

/** Opening and changing a list. */
export async function openingSteps({ run, view }: ReviewTools, id: () => string): Promise<void> {
  await run("opened_while_elsewhere", async () => {
    const { open } = reviews;
    const gathering = t("reviews.gathering");
    const leave = async (answer: () => Promise<OpenReview>) => {
      const head = await toRow(id());
      const held = gate();
      return instead(reviews, { open: () => held.opened.then(answer) }, async () => {
        click(head);
        await until("that Base gathers", () => message() === gathering);
        await openView("tours");
        // Not only once the answer is there.
        await until("that nothing is told any more", () => message() === "");
        held.open();
        return nothingComes();
      });
    };
    const late = await leave(() => open(id()));
    // That it failed matters to nobody any more.
    const failed = await leave(() => Promise.reject({ code: "io", message: "x" }));
    const list = await openList(view, id());
    return allTrue({ late, failed, back: (await list.list()).chapters.length === 6 });
  });

  await run("change_refused_while_elsewhere", async () => {
    const list = await openList(view, id());
    const before = await list.list();
    const held = gate();
    const refused = { code: "review_not_here", message: "x" };
    const { title } = (await list.open()).entry;
    const words = t("reviews.list.elsewhere", { title, text: t("error.review_not_here") });
    const key = chapterKey(before.chapters[1]!.id);
    const told = await instead(reviews, { edit: () => held.opened.then(() => Promise.reject(refused)) }, async () => {
      click(part(key, "tick"));
      await openView("tours");
      held.open();
      await until("what was refused", () => message() === words);
      return $("message").className.includes("error") && seen("view-tours");
    });
    await openList(view, id());
    // Who is back sees how it is.
    const back = message() === "" && part<HTMLInputElement>(key, "tick").checked && same(await list.list(), before);
    return allTrue({ told, back });
  });
}

/** "Buch erstellen" of a list, and a new list of a finished one. */
export async function makingSteps({ run, view }: ReviewTools, id: () => string, made: () => string): Promise<void> {
  await run("begun_while_elsewhere_and_its_end_told", async () => {
    await openList(view, id());
    const held = gate();
    const { models } = books;
    const begin = async () => {
      click($("review-make"));
      await until("that it is about to begin", () => text("review-make-why") === t("reviews.list.begins"));
      await openView("tours");
      held.open();
      await untilCore("the run", async () => (await reviews.overview()).running?.review === id(), SHOWN_MS);
      await atTheModel();
      return nothingComes();
    };
    // It must not be over before that was looked at: then its end is told.
    const began = await modelHeld(() => instead(books, { models: () => held.opened.then(models) }, begin));
    const { title } = (await reviews.overview()).reviews.find((one) => one.id === id())!;
    await until("that it is finished", () => message().startsWith(t("reviews.finished", { title })), MAKING_MS);
    const still = seen("view-tours") && !seen("review-pane");
    click($("message").querySelector("button")!);
    await until("its pages", () => seen("review-finished") && seen("review-pane") && view.shownId() === id(), SHOWN_MS);
    return allTrue({ began, still, over: message() === "" });
  });

  await run("list_changed_while_elsewhere", async () => {
    click(await toRow(made()));
    await until("the finished review", () => seen("review-finished") && view.shownId() === made(), SHOWN_MS);
    const before = rows().length;
    const held = gate();
    const { changeList } = reviews;
    let draft = "";
    const still = await instead(reviews, { changeList: (one) => held.opened.then(async () => (draft = await changeList(one))) }, async () => {
      click($("review-more"));
      await until("the menu", () => menuItem("list") !== null);
      click(menuItem("list")!);
      await openView("tours");
      held.open();
      await untilCore("the draft", async () => draft !== "");
      return nothingComes();
    });
    await openView("creative");
    await until("the draft in the list", () => rows().length === before + 1 && rowOf(draft)?.dataset.kind === "draft");
    await reviews.delete(draft);
    return allTrue({ still });
  });
}
