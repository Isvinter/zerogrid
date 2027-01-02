/**
 * The steps of the review self-test in which a model writes the text of a chapter anew,
 * see `review-selftest-change.ts`. The played model knows two words, and has nothing to
 * say of a chapter without them: so the wish decides what comes.
 */
import { api, reviews } from "./api";
import { click, seen } from "./books-selftest";
import { ctrlZ, hasFocus, instead, NO_MS, SHOWN_MS } from "./calendar-selftest-tools";
import { gate, openView, pressKey, sleep, text, until } from "./diagnostics";
import { t } from "./i18n";
import { $, pressEnter, typeInto } from "./messages-selftest-tools";
import { allTrue, same } from "./photo-selftest-tools";
import { at, chosen, field, photosOf, spots, type ReviewInSight } from "./review-selftest-pages";
import { atTheModel, message, modelHeld, type ReviewTools } from "./review-selftest-tools";

const wish = () => $<HTMLTextAreaElement>("review-write-wish");
const status = () => text("review-write-status");
const proposed = () => text("review-write-proposed");
const ready = () => seen("review-write-take");
const unfold = async () => {
  if (!seen("review-write-wish")) click($("review-write"));
  await until("a model", () => $("review-write-ask").getAttribute("aria-disabled") === "false", SHOWN_MS);
};
/** Lets the model write, and waits for the proposal. */
async function written(what: string): Promise<void> {
  await unfold();
  typeInto(wish(), what);
  click($("review-write-ask"));
  await until("the proposal", ready, SHOWN_MS);
}

/** Leaves a wish and a proposal at a chapter of a review that is deleted next: whether nothing of them is there then. */
export async function leftOpen({ setup }: ReviewTools, book: ReviewInSight): Promise<() => boolean> {
  const { pages } = await book.made();
  await book.go(pages.findIndex(({ texts }) => texts.some(({ what }) => what === "text")));
  const [[animal]] = setup.texts;
  await written(animal);
  if (wish().value !== animal || proposed() === "") throw new Error("nothing is written");
  return () => wish().value === "" && proposed() === "" && status() === "";
}
/** How far something stands below the wish: that must not change when the words between them do. */
const below = (id: string) => Math.round($(id).getBoundingClientRect().top - wish().getBoundingClientRect().top);

export async function writingSteps({ run, setup }: ReviewTools, now: () => ReviewInSight): Promise<void> {
  const [[animal, about_animal], [chalk, about_chalk]] = setup.texts;
  /** A chapter of whose keywords the model has nothing to say. */
  let [on, chapter] = [-1, -1];
  const stored = async () => (await now().page(on)).texts.find(({ what }) => what === "text")!.text;
  let before = "";

  await run("nothing_good_enough", async () => {
    const book = now();
    const { pages } = await book.made();
    on = pages.findIndex(({ page, texts }) => typeof page === "object" && "opener" in page && texts.some(({ what, text: one }) => what === "text" && one !== about_animal && one !== about_chalk));
    chapter = (pages[on]!.page as { opener: number }).opener;
    await book.go(on);
    before = await stored();
    await unfold();
    const asks = document.activeElement === wish() && wish().value === "" && status() === t("reviews.write.about");
    const places = text("review-write-places") === t("reviews.write.places") && wish().getAttribute("aria-describedby") === "review-write-places";
    // Without a wish.
    click($("review-write-ask"));
    await until("word of it", () => status() === t("reviews.write.nothing"), SHOWN_MS);
    return allTrue({ asks, places, stays: (await stored()) === before && field("text").value === before, again: seen("review-write-ask"), focus: hasFocus() });
  });

  await run("stopped_while_the_model_writes", async () => {
    typeInto(wish(), `Bitte vom ${animal} erzählen`);
    const refused = await modelHeld(async () => {
      const taken = pressEnter(wish());
      const runs = status() === t("reviews.write.running") && wish().readOnly && document.activeElement === wish();
      await atTheModel();
      const where = below("review-write-stop");
      click($("review-write-stop"));
      await until("that it ends", () => status() === t("reviews.write.stopping"));
      const calm = below("review-write-stop") === where && $("review-write-stop").getAttribute("aria-disabled") === "true" && hasFocus();
      // Until the model is done with its sentence nobody else is asked.
      const code = await reviews.rewrite(now().id, 0, null).then(() => "", ({ code: one }: { code: string }) => one);
      return { taken, runs, calm, busy: code === "book_rewriting" };
    });
    await until("that it ended", () => status() === t("error.review_rewrite_stopped"), SHOWN_MS);
    return allTrue({ ...refused, kept: wish().value.includes(animal) && !wish().readOnly, stays: (await stored()) === before });
  });

  await run("proposal_beside_the_text", async () => {
    const where = await modelHeld(async () => {
      pressEnter(wish());
      await atTheModel();
      return [below("review-write-stop"), below("review-write-proposed")];
    });
    await until("the proposal", ready, SHOWN_MS);
    // What comes in place of "Abbrechen" does no harm, and nothing moved.
    const calm = same(where, [below("review-write-keep"), below("review-write-proposed")]) && hasFocus();
    const beside = proposed() === about_animal && field("text").value === before && seen("review-edit-text");
    const not_yet = (await stored()) === before;
    click($("review-write-keep"));
    const dropped = !ready() && proposed() !== about_animal && document.activeElement === wish() && (await stored()) === before;
    return allTrue({ calm, beside, not_yet, dropped }, { where });
  });

  await run("proposal_taken_over", async () => {
    const book = now();
    const state = await book.state();
    typeInto(wish(), `Lieber ${chalk}`);
    click($("review-write-ask"));
    await until("the proposal", ready, SHOWN_MS);
    await book.change(() => click($("review-write-take")));
    const there = (await stored()) === about_chalk && field("text").value === about_chalk && !seen("review-write-wish");
    // Not in a text, where the keys would take back what was typed there.
    const focus = document.activeElement === $("review-write");
    // Held down a little too long, the key that opens the wish does not ask as well.
    pressKey("Enter");
    pressKey("Enter", true);
    const held = document.activeElement === wish() && status() === t("reviews.write.about");
    click($("review-write-close"));
    await book.undo(ctrlZ);
    return allTrue({ there, focus, held, back: (await book.state()) === state && field("text").value === before });
  });

  await run("written_while_elsewhere", async () => {
    const book = now();
    await unfold();
    typeInto(wish(), animal);
    const what = `Kapitel ${chapter + 1}`;
    await modelHeld(async () => {
      pressEnter(wish());
      await atTheModel();
      await book.go(photosOf(await book.made(), chapter)[0]!);
      // Meanwhile another page can be changed.
      await book.change(() => click($("review-colour")));
      await openView("tours");
    });
    await until("the news", () => message().startsWith(t("reviews.write.news.ready", { what })), SHOWN_MS);
    const still = seen("view-tours") && !seen("review-pane");
    // The button keeps off the words, beside them or below.
    const [words, show] = [...$("message").children].map((one) => [...one.getClientRects()].at(-1)!) as [DOMRect, DOMRect];
    const apart = show.top - words.bottom >= 4 || show.left - words.right >= 4;
    click($("message").querySelector("button")!);
    await until("its chapter", () => at() === on && ready(), SHOWN_MS);
    const there = proposed() === about_animal && message() === "";
    // With its buttons, below all that stands beside the page.
    const { top, bottom } = $("review-write-take").getBoundingClientRect();
    const in_sight = top >= 0 && bottom <= window.innerHeight;
    // The keys are for the proposal now, which may be longer than its room.
    const focus = document.activeElement === $("review-write-proposed");
    for (const key of ["ArrowRight", "ArrowLeft", "End", "Home", "ArrowLeft"]) pressKey(key);
    await sleep(NO_MS);
    const stays = at() === on;
    // From the buttons below it they turn the pages.
    $("review-write-take").focus();
    pressKey("ArrowRight");
    await until("the next page", () => at() === on + 1, SHOWN_MS);
    pressKey("ArrowLeft");
    await until("the proposal", () => at() === on && ready(), SHOWN_MS);
    click($("review-write-keep"));
    click($("review-write-close"));
    const closed = !seen("review-write-wish") && document.activeElement === $("review-write");
    await book.undo();
    return allTrue({ still, apart, there, in_sight, focus, stays, closed }, { words, show });
  });

  await run("written_while_a_photo_is_chosen", async () => {
    const book = now();
    await book.go(on);
    await unfold();
    typeInto(wish(), animal);
    await modelHeld(async () => {
      pressEnter(wish());
      await atTheModel();
      click(spots("photo:")[0]!);
      await until("the chosen photo", () => chosen() !== null && !seen("review-write-wish"));
    });
    await until("the news", () => message().startsWith(t("reviews.write.news.ready", { what: `Kapitel ${chapter + 1}` })), SHOWN_MS);
    pressKey("Escape");
    await until("the proposal", ready, SHOWN_MS);
    const gone = message() === "";
    click($("review-write-keep"));
    click($("review-write-close"));
    return allTrue({ gone, nothing: chosen() === null });
  });

  await run("stopped_before_the_model_is_asked", async () => {
    const book = now();
    await book.go(on);
    const state = await book.state();
    const held = gate();
    const sent: string[] = [];
    const { change, rewrite, stopRewriting } = reviews;
    const calls = {
      change: ((id, edit) => (sent.push("change"), held.opened.then(() => change(id, edit)))) satisfies typeof change,
      rewrite: ((...its) => (sent.push("rewrite"), rewrite(...its))) satisfies typeof rewrite,
      stopRewriting: (() => (sent.push("stop"), stopRewriting())) satisfies typeof stopRewriting,
    };
    const halted = await instead(reviews, calls, async () => {
      click($("review-colour-chapter"));
      await unfold();
      typeInto(wish(), animal);
      pressEnter(wish());
      click($("review-write-stop"));
      const stops = status() === t("reviews.write.stopping");
      held.open();
      await until("that it ended", () => status() === t("error.review_rewrite_stopped"), SHOWN_MS);
      await sleep(NO_MS);
      return stops && seen("review-write-ask");
    }).finally(held.open);
    click($("review-write-close"));
    await book.drawn();
    return allTrue({ halted, only: same(sent, ["change"]), back: await book.back(state, 1) }, { sent });
  });

  await run("failed_just_before_the_enter", async () => {
    const book = now();
    await book.go(on);
    const held = gate();
    let [asked, logged] = [0, 0];
    const { log } = api;
    const fails = () => (asked++, held.opened.then(() => Promise.reject({ code: "io", message: "x" })));
    return instead(api, { log: ((...its) => (logged++, log(...its))) satisfies typeof log }, () =>
      instead(reviews, { rewrite: fails }, async () => {
        await unfold();
        click($("review-write-ask"));
        $("review-write-stop").focus();
        held.open();
        await until("why not", () => seen("review-write-ask") && status() !== "", SHOWN_MS);
        const why = status();
        const safe = document.activeElement === $("review-write-close");
        // It is said each time the page is drawn, and logged once.
        await book.go(on + 1);
        await book.go(on);
        const stays = status() === why && logged === 1;
        $("review-write-close").focus();
        pressKey("Enter");
        await sleep(NO_MS);
        return allTrue({ safe, stays, once: asked === 1, closed: !seen("review-write-wish") }, { logged, asked });
      }),
    );
  });

  await run("places_near_home_not_checked", async () => {
    const book = now();
    await book.go(on);
    let where = 0;
    const answer = { text: about_animal, home_unchecked: true };
    await instead(reviews, { rewrite: () => sleep(NO_MS).then(() => answer) }, async () => {
      await unfold();
      click($("review-write-ask"));
      where = below("review-write-proposed");
      await until("the proposal", ready, SHOWN_MS);
    });
    const told = status() === t("reviews.text.home_unchecked") && proposed() === about_animal;
    // The longest of all there is to say here: it has its room too.
    const calm = below("review-write-proposed") === where;
    click($("review-write-keep"));
    click($("review-write-close"));
    return allTrue({ told, calm, stays: (await stored()) === before });
  });
}
