/**
 * The steps of the review self-test in which the user types or turns away while Base
 * still works on a change that puts pages in or takes them out, see
 * `review-selftest-change.ts`. The core answers late here; the focus and the `input`
 * events are those of the window.
 */
import { reviews } from "./api";
import { click } from "./books-selftest";
import { hasFocus, instead, NO_MS } from "./calendar-selftest-tools";
import { gate, sleep, until, untilCore } from "./diagnostics";
import { t } from "./i18n";
import { $ } from "./messages-selftest-tools";
import { SHOWN_MS } from "./pages-selftest";
import { allTrue, same } from "./photo-selftest-tools";
import { at, enter, field, keys, type ReviewInSight, said, twoPages } from "./review-selftest-pages";
import type { ReviewTools } from "./review-selftest-tools";

const works = () => document.querySelector(".review-works")!.textContent === t("reviews.edit.works");

/** Presses something, does `meanwhile` while the core does not answer, and then waits until it did. Returns what was asked of it. */
async function late<T>(press: () => void, meanwhile: () => Promise<T>, answered: (now: T) => Promise<void>): Promise<string[]> {
  const held = gate();
  const { change, undo } = reviews;
  const asked: string[] = [];
  const calls = {
    change: ((id, edit) => (asked.push(Object.keys(edit)[0]!), held.opened.then(() => change(id, edit)))) satisfies typeof change,
    undo: ((id) => (asked.push("undo"), held.opened.then(() => undo(id)))) satisfies typeof undo,
  };
  await instead(reviews, calls, async () => {
    press();
    await until("that it works", works);
    const now = await meanwhile();
    held.open();
    await answered(now);
    await sleep(NO_MS);
  });
  return asked;
}

export async function typingSteps({ run }: ReviewTools, now: () => ReviewInSight): Promise<void> {
  await run("typed_while_a_page_comes", async () => {
    const book = now();
    const { on } = twoPages(await book.made());
    await book.go(on);
    const before = await book.state();
    const count = (await book.made()).pages.length;
    const had = field("place").value;
    let stays = true;
    const isThere = () => (stays &&= at() === on && document.activeElement === field("place") && field("place").value.startsWith(`${had}Steg`));
    const asked = await late(
      () => click($("review-insert")),
      async () => {
        enter("place");
        for (const letter of "Steg") keys(letter);
      },
      async () => {
        // On and on while the answer comes.
        for (let here = count; here === count; here = (await book.made()).pages.length) {
          keys("o");
          await sleep(20);
          isThere();
        }
        keys("!");
        isThere();
      },
    );
    isThere();
    const typed = field("place").value;
    await book.change(() => $("review-sheet-title").focus());
    const made = await book.made();
    const [own, fresh] = [made.pages[on]!, made.pages[on + 1]!].map(({ texts }) => texts.find(({ what }) => what === "place")?.text ?? "");
    const all = typed.startsWith(`${had}Steg`) && typed.endsWith("!") && own === typed;
    const empty = !fresh!.includes("Steg") && made.pages.length === count + 1;
    return allTrue({ stays, all, empty, only: same(asked, ["insert_page"]), back: await book.back(before, 2) }, { typed, own, fresh, asked });
  });

  await run("typed_while_a_change_elsewhere_is_taken_back", async () => {
    const book = now();
    const { on, behind } = twoPages(await book.made());
    await book.go(on);
    const before = await book.state();
    const { name } = await book.page(on);
    await book.change(() => click($("review-remove")));
    await book.go(behind);
    const had = field("place").value;
    await late(
      () => click($("review-undo")),
      async () => {
        enter("place");
        keys(" am");
      },
      async () => {
        await until("what was taken back", () => said() !== "", SHOWN_MS);
        keys(" Ufer");
      },
    );
    const there = (await book.made()).pages.findIndex(({ name: one }) => one === name);
    const told = said() === t("calendars.undone.on", { what: t("reviews.changed.removed"), page: name }) && there === on;
    const typed = document.activeElement === field("place") && field("place").value === `${had} am Ufer`;
    // The page that came back stands before it.
    const stays = at() === behind + 1;
    await book.change(() => $("review-sheet-title").focus());
    return allTrue({ told, typed, stays, back: await book.back(before, 1) }, { said: said(), at: [at(), behind + 1] });
  });

  await run("typed_on_a_page_that_goes", async () => {
    const book = now();
    const { on } = twoPages(await book.made());
    await book.go(on);
    const before = await book.state();
    const next = await book.page(on + 1);
    const asked = await late(
      () => click($("review-remove")),
      async () => {
        enter("place");
        keys(" weg");
      },
      async () => {
        await until("that the field is left", () => document.activeElement === $("review-sheet-title"), SHOWN_MS);
        // The hands still type.
        keys(" und mehr");
      },
    );
    await book.drawn(on);
    const made = await book.made();
    const place = ({ texts }: typeof next) => texts.find(({ what }) => what === "place")?.text;
    const there = made.pages[on]!.id === next.id && at() === on;
    const title = document.activeElement === $("review-sheet-title");
    const as_before = place(made.pages[on]!) === place(next) && (place(next) === undefined || field("place").value === place(next));
    return allTrue({ there, title, as_before, nothing_sent: same(asked, ["remove_page"]), back: await book.back(before, 1) }, { asked });
  });

  await run("only_clicked_while_a_page_comes", async () => {
    const book = now();
    const { on } = twoPages(await book.made());
    await book.go(on);
    const before = await book.state();
    const asked = await late(
      () => click($("review-insert")),
      async () => enter("place"),
      () => until("the new page", () => at() === on + 1, SHOWN_MS),
    );
    await book.drawn(on + 1);
    const title = document.activeElement === $("review-sheet-title");
    return allTrue({ title, only: same(asked, ["insert_page"]), back: await book.back(before, 1) }, { asked, focus: document.activeElement?.id });
  });

  await run("nothing_lost_while_base_works", async () => {
    const book = now();
    const { on, behind } = twoPages(await book.made());
    await book.go(on);
    const before = await book.state();
    const steps = (await book.page(on)).fields.length === 1 ? 3 : 4;
    // Three buttons and a text one after the other, and away: all of it is done, each for its page.
    const asked = await late(
      () => click($("review-colour")),
      async () => {
        click($("review-colour"));
        enter("place");
        keys("wartet");
        if (steps === 4) click($("review-count-1"));
        click($("review-next"));
      },
      () => untilCore("all of it", async () => (await book.page(on)).texts.some(({ text: one }) => one.endsWith("wartet")) && (await book.page(on)).fields.length === 1, SHOWN_MS),
    );
    const turned = at() === on + 1 && hasFocus();
    const sent = asked.length === steps && asked.filter((one) => one === "next_colour").length === 2;
    const quiet = (await book.page(behind)).texts.every(({ text: one }) => !one.includes("wartet"));
    await book.drawn();
    return allTrue({ turned, sent, quiet, back: await book.back(before, steps) }, { asked });
  });
}
