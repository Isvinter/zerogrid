/**
 * The steps of the review self-test in which a list is changed, see `review-selftest.ts`:
 * after each change the page shows what the core has then. What they leave is what the
 * book is made from: a chapter with a title of its own, one with keywords and a tour that
 * was in between, one without its tick, and a day with a chapter of its own.
 */
import { api, reviews, type OpenReview, type ReviewDay, type ReviewList } from "./api";
import { click, menuItem, seen } from "./books-selftest";
import { button, enterOn, hasFocus, instead, NO_MS, SHOWN_MS } from "./calendar-selftest-tools";
import { deleteInMenu, gate, openTour, openView, pressKey, sleep, text, until, untilCore } from "./diagnostics";
import { t } from "./i18n";
import { $, all, typeInto } from "./messages-selftest-tools";
import { allTrue, same } from "./photo-selftest-tools";
import { chapterKey, dayKey, sportQuestion, suspectsText } from "./review-list-logic";
import { focused, Held, inMenu, isDragging, isSaid, openList, part, pressCorner, rests, row, target, type ListInSight, type ReviewTools } from "./review-selftest-tools";

/** The chapters Base proposes for the invented year, in the order of time (`review_selftest.rs`). */
export const PROPOSED = [
  "Auf Ski im Februar",
  "Mit dem Rad im April",
  "In den Bergen im Juni",
  "Mit dem Rad im August und September",
  "Klettern und Hochtouren im September",
];
export const OWN_TITLE = "Auf Schnee";
const LONGEST_TITLE = 80;

const daysOf = (list: ReviewList, chapter: string) => list.chapters.find(({ id }) => id === chapter)?.days.map(({ date }) => date.slice(5)) ?? [];
const dates = (list: ReviewList) => list.chapters.map(({ id }) => daysOf(list, id));
const fold = (key: string) => click(part(key, "fold"));
/** The small pictures of an unfolded day. */
const pictures = (key: string) => [...row(key)!.querySelectorAll<HTMLButtonElement>(".review-picture > .library-tile")];

/** As if the photos of this day were not there any more. */
const withoutPhotos = (date: string, now: OpenReview): OpenReview => {
  const days = (those: ReviewDay[]) => those.map((day) => (day.date === date ? { ...day, photos: 0, photos_key: "", photos_without: [] } : day));
  return { ...now, list: { ...now.list!, chapters: now.list!.chapters.map((chapter) => ({ ...chapter, days: days(chapter.days) })) } };
};

/** A click there would reach it. */
function takes(el: HTMLElement): boolean {
  el.scrollIntoView({ block: "nearest" });
  const { left, top, width, height } = el.getBoundingClientRect();
  return el.contains(document.elementFromPoint(left + width / 2, top + height / 2));
}

/** Goes through the menus of a row with the keys alone. */
async function byKeys(key: string, ...actions: string[]): Promise<void> {
  enterOn(part(key, "more"));
  for (const action of actions) {
    await until("the menu", () => menuItem(action) !== null);
    for (let i = 0; document.activeElement !== menuItem(action); i++) {
      if (i > 20) throw new Error("the arrows do not reach the entry");
      pressKey("ArrowDown");
    }
    pressKey("Enter");
  }
}

export async function listSteps({ run, view, tours, setup, questions, answer }: ReviewTools, id: () => string): Promise<void> {
  const { year } = setup;
  const [animal, chalk] = setup.texts.map(([word]) => word) as [string, string];
  const tour = (name: string) => setup.tours.find((one) => one.name === name)!.id;
  let list: ListInSight;
  let [ski, april, june, summer, climb] = ["", "", "", "", ""];
  const on = (chapter: string, day: string) => dayKey(chapter, `${year}-${day}`);

  await run("list_as_the_core_has_it", async () => {
    list = await openList(view, id());
    const proposed = await list.list();
    [ski, april, june, summer, climb] = proposed.chapters.map((chapter) => chapter.id) as [string, string, string, string, string];
    const titles = same(
      proposed.chapters.map(({ title }) => title),
      PROPOSED,
    );
    // What has no pages is closed at first.
    const closed = all("#review-list-body .review-day").length === 16;
    for (const key of ["between", "loose"]) fold(key);
    await list.drawn();
    const opened = all("#review-list-body .review-day").length === 16 + 4 + 1;
    const suspects = text("review-suspects").startsWith(suspectsText(1)) && seen("review-suspects") && !seen("review-outdated");
    const alone = seen("review-list") && !seen("review-pane") && !seen("review-plain") && seen("review-make");
    return allTrue({ titles, closed, opened, suspects, alone }, { chapters: proposed.chapters.map(({ title }) => title) });
  });

  await run("renamed_and_a_title_refused", async () => {
    const key = chapterKey(ski);
    const field = () => part<HTMLInputElement>(key, "field");
    const title = async () => (await list.list()).chapters[0]!;
    const rename = async (typed: string, how = () => click(part(key, "title"))) => {
      how();
      await until("the field for the title", () => document.activeElement === field());
      typeInto(field(), typed);
      pressKey("Enter");
    };
    await list.change(() => rename(OWN_TITLE));
    const named = same([(await title()).title, (await title()).own_title, focused()], [OWN_TITLE, true, `${key} title`]);
    // The field takes no more than there is room for, so the core is asked with more.
    const most = field().maxLength;
    field().maxLength = 200;
    await rename("x".repeat(LONGEST_TITLE + 1));
    field().maxLength = most;
    await until("why the title is refused", () => isSaid(t("error.review_too_long")), SHOWN_MS);
    const stays = field().value.length === LONGEST_TITLE + 1 && field().getAttribute("aria-invalid") === "true" && document.activeElement === field();
    const refused = most === LONGEST_TITLE && stays && (await title()).title === OWN_TITLE;
    pressKey("Escape");
    await list.drawn();
    const dropped = part(key, "title").textContent === OWN_TITLE && focused() === `${key} title`;
    // Without a title Base proposes one again.
    await list.change(() => rename(""));
    const proposed = (await title()).title === PROPOSED[0] && !(await title()).own_title;
    await list.change(() => rename(OWN_TITLE, () => void inMenu(key, "rename")));
    return allTrue({ named, refused, dropped, proposed, again: (await title()).title === OWN_TITLE });
  });

  await run("keywords_typed_while_a_change_runs", async () => {
    const words = (chapter: string) => part<HTMLInputElement>(chapterKey(chapter), "keywords");
    const stored = async (chapter: string) => (await list.list()).chapters.find((one) => one.id === chapter)!;
    const held = gate();
    const { edit } = reviews;
    const typed = await instead(reviews, { edit: (...change) => held.opened.then(() => edit(...change)) }, async () => {
      click(part(chapterKey(summer), "tick"));
      const at_once = !part<HTMLInputElement>(chapterKey(summer), "tick").checked && row(chapterKey(summer))!.hasAttribute("data-dimmed");
      click(words(june));
      typeInto(words(june), animal);
      const waits = (await stored(summer)).ticked;
      held.open();
      // Nothing that comes back touches the words, until they are stored themselves.
      let kept = true;
      for (let on_its_way = true; on_its_way; await sleep(20)) {
        kept &&= document.activeElement === words(june) && words(june).value === animal;
        const now = await list.list();
        on_its_way = now.chapters[3]!.ticked || now.chapters[2]!.keywords !== animal;
      }
      // And on, at the end of the words.
      document.execCommand("insertText", false, " am Joch");
      return at_once && waits && kept;
    });
    await untilCore("the keywords", async () => (await stored(june)).keywords === `${animal} am Joch`);
    await list.drawn();
    // Nobody waits until they are stored.
    typeInto(words(climb), chalk);
    await openView("tours");
    const gone = !seen("review-list");
    await untilCore("the last words", async () => (await stored(climb)).keywords === chalk);
    list = await openList(view, id());
    return allTrue({ typed, gone, back: words(climb).value === chalk });
  });

  await run("days_dragged_into_other_chapters", async () => {
    const body = $("review-list-body");
    const before = JSON.stringify(dates(await list.list()));
    let seen_on_the_way = false;
    const moved = await list.change(() => {
      const held = new Held(on(climb, "09-14"));
      held.over(part(chapterKey(summer), "title"));
      seen_on_the_way = target() === summer && isDragging();
      held.release();
    });
    const into = same([daysOf(moved, summer), daysOf(moved, climb)], [["08-04", "08-18", "09-01", "09-14"], ["09-21", "09-28"]]);
    const over = target() === null && !isDragging();
    // Esc, and letting go where no other chapter is.
    const held = new Held(on(june, "06-08"));
    held.over(part(chapterKey(summer), "title"));
    const begun = target() === summer;
    pressKey("Escape");
    const ended = begun && !isDragging();
    held.release();
    const away = new Held(on(june, "06-08"));
    away.over(part(chapterKey(summer), "title"));
    const was_held = target() === summer;
    away.leave();
    const window_left = was_held && !isDragging();
    away.release();
    const own = new Held(on(june, "06-08"));
    own.over(part(chapterKey(june), "title"));
    const nowhere = isDragging() && target() === null;
    own.release();
    await sleep(NO_MS);
    const unmoved = same(dates(await list.list()), dates(moved));
    // To a chapter that is out of sight: the list goes on as long as the mouse rests near its edge.
    body.scrollTop = 0;
    await sleep(100);
    const { left, width, bottom } = body.getBoundingClientRect();
    const head = part(chapterKey(climb), "title");
    const hidden = head.getBoundingClientRect().top > bottom;
    const scrolled = await list.change(async () => {
      const first = new Held(on(ski, "02-10"));
      first.to(left + width / 2, bottom - 8);
      await until("the chapter below", () => head.getBoundingClientRect().bottom < bottom - 60);
      first.over(head);
      await until("that it would take the day", () => target() === climb);
      first.release();
    });
    const far = hidden && body.scrollTop > 0 && daysOf(scrolled, climb).join() === "02-10,09-21,09-28";
    return allTrue({ seen_on_the_way, into, over, ended, window_left, nowhere, unmoved, hidden, far }, { before, now: dates(scrolled) });
  });

  await run("days_moved_with_the_keyboard", async () => {
    await list.change(() => byKeys(on(climb, "02-10"), "move", `to-${ski}`));
    const first = hasFocus() && focused() !== "";
    const back = await list.change(() => byKeys(on(summer, "09-14"), "move", `to-${climb}`));
    const wanted = [
      ["02-10", "02-11", "02-12", "02-13"],
      ["04-07", "04-14", "04-28"],
      ["06-08", "06-15", "06-29"],
      ["08-04", "08-18", "09-01"],
      ["09-14", "09-21", "09-28"],
    ];
    const titles = back.chapters.map(({ title }) => title);
    return allTrue({ first, back: same(dates(back), wanted), titles: same(titles, [OWN_TITLE, ...PROPOSED.slice(1)]), focus: focused() !== "" }, { titles, now: dates(back) });
  });

  await run("photos_of_a_day_unfolded", async () => {
    // With photos of its tour, and with some of the folder.
    const [sea, peak] = [on(june, "06-15"), on(june, "06-08")];
    const photos = (key: string) => part(key, "photos");
    const isUnfolded = (key: string) => photos(key).getAttribute("aria-expanded") === "true";
    const isLoaded = (picture: HTMLImageElement | null) => picture !== null && picture.complete && picture.naturalWidth > 0;
    /** As many as its line says, each with its picture. They load once they are in sight. */
    const loaded = async (key: string) => {
      const count = Number.parseInt(photos(key).textContent!, 10);
      await until("the small pictures", () => pictures(key).length === count, SHOWN_MS);
      for (const picture of pictures(key)) {
        picture.scrollIntoView({ block: "nearest" });
        await until("a small picture", () => isLoaded(picture.querySelector("img")), SHOWN_MS);
      }
      return pictures(key);
    };
    const { edit } = reviews;
    /** Changes the list, and does something before the core has the change. */
    const meanwhile = (change: () => unknown, then: () => unknown) => {
      const held = gate();
      return instead(reviews, { edit: (...what) => held.opened.then(() => edit(...what)) }, () =>
        list.change(async () => {
          await change();
          await then();
          held.open();
        }),
      );
    };
    enterOn(photos(sea));
    const own = await loaded(sea);
    photos(peak).scrollIntoView({ block: "center" });
    const top = photos(peak).getBoundingClientRect().top;
    click(photos(peak));
    // The line that was clicked stays, whoever has the focus.
    const held = Math.abs(photos(peak).getBoundingClientRect().top - top) < 1;
    const ofFolder = await loaded(peak);
    const both = isUnfolded(sea) && own.length === 4 && ofFolder.length === 3 && focused() === `${sea} photos`;

    // They stay while the list changes, also where the day is dragged to.
    await list.change(() => click(part(sea, "tick")));
    await list.change(() => click(part(sea, "tick")));
    const same_ones = pictures(sea).every((picture, i) => picture === own[i]);
    await list.change(() => {
      const day = new Held(peak);
      day.over(part(chapterKey(summer), "title"));
      day.release();
    });
    const along = (await loaded(on(summer, "06-08"))).length === 3;
    await list.change(() => inMenu(on(summer, "06-08"), "move", `to-${june}`));
    const stays = same_ones && along && (await loaded(peak)).length === 3 && isUnfolded(sea);

    const large = () => document.querySelector<HTMLElement>("#review-list .library-photo");
    /** The photo of this small picture is there in full. */
    const isLarge = (at: number) => {
      const picture = large()?.querySelector<HTMLImageElement>(".library-photo-picture img") ?? null;
      const id = own[at]!.dataset.part!.split(" ")[1]!.slice(1);
      return isLoaded(picture) && picture!.src.includes(id) && !picture!.src.includes("thumb");
    };
    click(own[1]!);
    await until("the photo in large", () => isLarge(1), SHOWN_MS);
    const said = () => large()!.querySelector("header")!.textContent!;
    const taken = said().startsWith("Foto 2 von 4") && said().includes(`15. Juni ${year}`) && !takes(part(sea, "tick"));
    pressKey("ArrowRight");
    await until("the next one", () => isLarge(2), SHOWN_MS);
    click($("review-photo-next"));
    await until("the last one", () => isLarge(3), SHOWN_MS);
    const last = button("review-photo-next").disabled && !button("review-photo-prev").disabled && said().startsWith("Foto 4 von 4");
    pressKey("Escape");
    const back = large() === null && document.activeElement === own[3] && takes(own[3]!);
    pressKey("Home");
    enterOn(document.activeElement as HTMLElement);
    await until("the first one", () => isLarge(0), SHOWN_MS);
    click($("review-photo-close"));
    const clicked = back && large() === null && document.activeElement === own[0];
    pressKey("Enter");
    enterOn($("review-photo-close"));
    // The key is still held.
    pressKey("Enter", true);
    const closed = clicked && large() === null && document.activeElement === own[0];

    // The list changes below a photo in large: it goes on with its day, and closes once it is not there any more.
    await meanwhile(
      () => inMenu(sea, "move", `to-${summer}`),
      () => click(own[1]!),
    );
    const moved = on(summer, "06-15");
    pressKey("ArrowRight");
    await until("the next one", () => isLarge(2), SHOWN_MS);
    pressKey("Escape");
    const goes_on = large() === null && focused() === `${moved} ${own[2]!.dataset.part}`;
    const going = gate();
    const gone = await instead(reviews, { edit: (...change) => going.opened.then(async () => withoutPhotos(`${year}-06-15`, await edit(...change))) }, async () => {
      click(part(moved, "tick"));
      click(pictures(moved)[2]!);
      const open = large() !== null;
      going.open();
      await until("the photo in large to go", () => large() === null, SHOWN_MS);
      return open && focused().startsWith(moved) && pictures(moved).length === 0;
    });
    await list.change(() => click(part(moved, "tick")));
    await loaded(moved);
    // The focus goes along with a day if its line is in sight, also where there is no room for its photos.
    const [body, after] = [$("review-list-body"), on(june, "06-29")];
    const lowest = () => body.getBoundingClientRect().bottom;
    body.style.flex = "0 0 240px";
    await meanwhile(
      () => inMenu(moved, "move", `to-${june}`),
      async () => {
        // The focus that came back from the menu scrolls a little later.
        await sleep(100);
        body.scrollTop += row(after)!.getBoundingClientRect().top + 1.5 * row(after)!.offsetHeight - lowest();
      },
    );
    const cut = part(sea, "more").getBoundingClientRect().bottom <= lowest() && row(sea)!.getBoundingClientRect().bottom > lowest();
    const goes_along = cut && focused() === `${sea} more`;
    body.style.flex = "";
    const follows = goes_on && gone && (await loaded(sea)).length === 4;
    click(photos(sea));
    photos(peak).focus();
    pressKey(" ");
    const folded = !isUnfolded(sea) && !isUnfolded(peak) && all("#review-list .review-pictures").length === 0;
    // Who leaves the review finds them folded.
    click(photos(sea));
    await loaded(sea);
    await openView("tours");
    list = await openList(view, id());
    return allTrue({ held, both, stays, taken, last, closed, follows, goes_along, folded, left: !isUnfolded(sea) });
  });

  await run("photos_taken_out_and_in_again", async () => {
    const key = on(june, "06-15");
    const count = () => part(key, "photos").textContent;
    const facts = () => row(chapterKey(june))!.querySelector(".zg-list-facts")!.textContent!;
    const all_in = facts();
    const without = async () => (await list.list()).chapters[2]!.days.find(({ date }) => date === `${year}-06-15`)!.photos_without.length;
    click(part(key, "photos"));
    await until("the small pictures", () => pictures(key).length === 4, SHOWN_MS);
    const own = pictures(key);
    for (const picture of own) {
      picture.scrollIntoView({ block: "nearest" });
      await until("a small picture", () => picture.querySelector("img")?.naturalWidth! > 0, SHOWN_MS);
    }
    const images = own.map((picture) => picture.querySelector("img"));
    let loads = 0;
    for (const image of images) image!.addEventListener("load", () => loads++);
    const corner = (at: number) => own[at]!.nextElementSibling as HTMLButtonElement;
    const isSeen = (at: number) => getComputedStyle(corner(at)).visibility === "visible";
    const isOut = (at: number) => own[at]!.parentElement!.hasAttribute("data-out") && own[at]!.getAttribute("aria-label")!.endsWith(", nicht im Buch");
    own[0]!.focus();
    const quiet = (isSeen(0) || !document.hasFocus()) && !isSeen(1) && !isOut(1);
    // At its corner, which nobody hovers here: so it is seen by the focus. And with the key on the next one.
    await list.change(() => pressCorner(own[1]!));
    const mouse = isOut(1) && isSeen(1) && document.activeElement === own[1] && count() === "3 von 4 Fotos" && (await without()) === 1;
    pressKey("ArrowRight");
    await list.change(() => pressKey("Delete"));
    const keys = isOut(2) && document.activeElement === own[2] && count() === "2 von 4 Fotos" && facts() !== all_in;
    const stops = own.flatMap((picture) => [picture, picture.nextElementSibling as HTMLButtonElement]).filter(({ tabIndex }) => tabIndex === 0).length === 1;
    // In large: the key, and the button below it.
    pressKey("Enter");
    const large = () => document.querySelector<HTMLElement>("#review-list .library-photo");
    await until("the photo in large", () => large() !== null);
    const taker = () => $("review-photo-take");
    const told = () => large()!.querySelector("header")!.textContent!;
    const tells = taker().textContent === t("reviews.list.photo.in") && told().startsWith("Foto 3 von 4, nicht im Buch");
    await list.change(() => pressKey("Delete"));
    const said = () => document.querySelector("#review-list > .unseen[role=status]")!.textContent;
    const heard = said() === "Foto 3 von 4 ist wieder aufgenommen.";
    const in_again = tells && heard && taker().textContent === t("reviews.list.photo.out") && !told().includes("nicht im Buch") && large() !== null;
    pressKey("ArrowLeft");
    await list.change(() => click(taker()));
    const both = in_again && told().startsWith("Foto 2 von 4") && !isOut(1) && !isOut(2);
    await list.change(() => click(taker()));
    // The head tells that.
    const not_twice = said() === "";
    // The list tells it as well, but below this view.
    const note = () => large()!.querySelector<HTMLElement>(".zg-status")!;
    const refused = { code: "review_not_here", message: "x" };
    let asked = 0;
    await instead(reviews, { edit: () => (asked++, Promise.reject(refused)) }, async () => {
      // Of a key that is held down only the first stroke counts.
      taker().focus();
      pressKey("Enter", true);
      pressKey(" ", true);
      pressKey("Delete");
      await until("why not", () => !note().hidden);
    });
    const once = asked === 1;
    const why = note().textContent === t("error.review_not_here") && told().startsWith("Foto 2 von 4, nicht im Buch");
    pressKey("Escape");
    const back = large() === null && document.activeElement === own[1] && isOut(1);
    const same_ones = loads === 0 && pictures(key).every((picture) => images.includes(picture.querySelector("img")));
    // It goes along with its day.
    const moved = on(summer, "06-15");
    await list.change(() => inMenu(key, "move", `to-${summer}`));
    const along = pictures(moved)[1]?.parentElement?.hasAttribute("data-out") === true && part(moved, "photos").textContent === "3 von 4 Fotos";
    await list.change(() => inMenu(moved, "move", `to-${june}`));
    pictures(key)[1]!.focus();
    await list.change(() => pressKey("Delete"));
    const all_again = count() === "4 Fotos" && facts() === all_in && (await without()) === 0;
    click(part(key, "photos"));
    return allTrue({ quiet, mouse, keys, stops, both, not_twice, once, why, back, along, all_again, same_ones });
  });

  await run("split_joined_and_a_chapter_of_its_own", async () => {
    const split = await list.change(() => inMenu(on(june, "06-15"), "split"));
    const two = split.chapters.length === 6 && same([daysOf(split, june), dates(split)[3]], [["06-08"], ["06-15", "06-29"]]);
    const joined = await list.change(() => inMenu(chapterKey(june), "join"));
    const one = joined.chapters.length === 5 && daysOf(joined, june).length === 3 && joined.chapters[2]!.keywords.startsWith(animal);
    const own = await list.change(() => inMenu(on(april, "04-28"), "move", "to-own"));
    const alone = same(dates(own)[2], ["04-28"]);
    const back = await list.change(() => inMenu(on(own.chapters[2]!.id, "04-28"), "move", `to-${april}`));
    return allTrue({ two, one, alone, back: same(dates(back), dates(joined)) }, { split: dates(split), own: dates(own) });
  });

  await run("left_out_and_taken_back", async () => {
    const before = await list.list();
    const without = await list.change(() => inMenu(chapterKey(april), "leave_out"));
    await until("where it went", () => isSaid(t("reviews.list.left_out"), false));
    const out = without.chapters.length === 4 && without.left_out.length === 3 && row(chapterKey(april)) === null;
    fold("left");
    for (const day of ["04-07", "04-14", "04-28"]) {
      const back = () => part(`left ${april} ${year}-${day} 0`, "back");
      await list.change(() => (day === "04-14" ? enterOn(back()) : click(back())));
    }
    const again = same((await list.list()).chapters, before.chapters) && row("left") === null;
    // One of the recordings in between is not to count, another one gets pages.
    const fewer = await list.change(() => inMenu(`recording ${tour("Moosweg")}`, "leave_out"));
    const counted = fewer.between!.recordings.length === 3 && fewer.between!.values.startsWith("3 ") && fewer.left_out.length === 1;
    const more = await list.change(() => inMenu(`recording ${tour("Uferweg")}`, "move", `to-${june}`));
    const taken = daysOf(more, june).join() === "06-08,06-15,06-29,07-06" && more.chapters[2]!.values.startsWith("2 Touren");
    const last = await list.change(() => inMenu(`loose ${year}-10-19`, "move", "to-own"));
    const own = last.chapters.length === 6 && last.loose.length === 0 && dates(last)[5]?.join() === "10-19" && last.chapters[5]!.days[0]!.ticked;
    return allTrue({ out, again, counted, taken, own }, { between: fewer.between!.values, june: more.chapters[2]!.values });
  });

  await run("ticks_kinds_and_sports", async () => {
    const off = await list.change(() => click(part("between", "tick")));
    const between = off.between!.ticked === false;
    await list.change(() => click(part("between", "tick")));
    const day = await list.change(() => click(part(on(climb, "09-28"), "tick")));
    const ticked = day.chapters[4]!.days.map((one) => one.ticked).join() === "true,true,false" && day.chapters[4]!.ticked;
    const autumn = day.chapters[5]!.id;
    const named = await list.change(() => inMenu(on(autumn, "10-19"), "kind", "kind-mountains"));
    const kind = named.chapters[5]!.days[0]!.what === "mountains";
    // The tours themselves are changed, so it is asked before.
    const wood = tour("Waldweg");
    const asked = questions.length;
    const ride = () => inMenu(`recording ${wood}`, "sport", "sport-bike");
    answer(false);
    await ride();
    await until("the question", () => questions.length === asked + 1);
    await sleep(NO_MS);
    const sport = async () => (await api.tracksList()).find((one) => one.id === wood)!.activity;
    const kept = (await sport()) === "hike";
    answer(true);
    await ride();
    await untilCore("the list with another sport", async () => (await list.list()).between!.recordings.some(({ name }) => name === "Radtour"));
    const changed = await list.drawn();
    answer(false);
    const recording = changed.between!.recordings.find((one) => one.id === wood)!;
    const rides = (await sport()) === "bike" && recording.name === "Radtour";
    return allTrue({ between, ticked, kind, kept, rides, question: questions.at(-1) === sportQuestion(1, "bike", ["Waldweg"]) });
  });

  await run("tours_checked_and_back", async () => {
    click($("review-check"));
    await until("the tours that stand out", () => seen("tour-check") && text("tour-check-groups").includes("Feldrunde"), SHOWN_MS);
    const label = $("tour-check-back").getAttribute("aria-label") === t("reviews.list.check.back") && !seen("review-list");
    click($("tour-check-back"));
    await until("the list", () => seen("review-list") && view.shownId() === id(), SHOWN_MS);
    await list.drawn();
    return allTrue({ label, focus: hasFocus() });
  });

  await run("tour_deleted_and_list_renewed", async () => {
    const before = await list.list();
    const wood = tour("Waldweg");
    await openView("tours");
    await openTour(wood);
    tours.autoConfirm = () => true;
    deleteInMenu();
    await untilCore("the tour to be gone", async () => !(await api.tracksList()).some((one) => one.id === wood));
    tours.autoConfirm = null;
    list = await openList(view, id());
    await until("that something changed", () => seen("review-outdated"));
    const told = text("review-outdated").includes(t("reviews.list.outdated")) && (await list.list()).outdated;
    // What was just typed goes before the new list, and until that is there the rows take nothing.
    const held = gate();
    const { renew } = reviews;
    const words = "Regen und Kuchen";
    const key = chapterKey(summer);
    const sea = on(june, "06-15");
    click(part(sea, "photos"));
    await until("the small pictures", () => pictures(sea).length === 4, SHOWN_MS);
    const own = pictures(sea);
    const waits = await instead(reviews, { renew: (one) => held.opened.then(() => renew(one)) }, async () => {
      typeInto(part<HTMLInputElement>(key, "keywords"), words);
      click($("review-renew"));
      await until("that the list is put together anew", () => text("review-make-why") === t("reviews.list.renewing"));
      const covered = (["tick", "title", "keywords", "more"] as const).every((name) => !takes(part(key, name)));
      await untilCore("the words", async () => (await list.list()).chapters[3]!.keywords === words);
      const still = rests() && button("review-make").disabled && (await list.list()).outdated;
      held.open();
      await untilCore("the new list", async () => !(await list.list()).outdated);
      return covered && still;
    });
    const now = await list.drawn();
    const over = !seen("review-outdated") && !seen("review-lost") && takes(part(key, "tick")) && hasFocus();
    // All the user did is there still.
    const chapters = before.chapters.map((one) => (one.id === summer ? { ...one, keywords: words } : one));
    const kept = same(now.chapters, chapters) && same(now.left_out, before.left_out);
    const unfolded = same(pictures(sea).map((picture) => own.indexOf(picture)), [0, 1, 2, 3]);
    const left = now.between!.recordings.map((one) => one.id);
    return allTrue({ told, waits, over, kept, unfolded, gone: same(left, [tour("Quellweg")]) });
  });
}

/** A photo that was taken out in the list, and the others of its day. */
export interface TakenOut {
  photo: string;
  others: string[];
}

/** Takes the first photo of a day in June out with its corner, before the book is made. */
export async function takenOut({ view, setup }: ReviewTools, id: string): Promise<TakenOut> {
  const date = `${setup.year}-06-08`;
  const list = await openList(view, id);
  const chapter = (await list.list()).chapters.find(({ days }) => days.some((day) => day.date === date))!;
  if (!chapter.ticked) throw new Error("its chapter is not in the book");
  const [first, ...others] = (await reviews.dayPhotos(id, { day: { chapter: chapter.id, date } })).map((one) => one.id);
  const key = dayKey(chapter.id, date);
  click(part(key, "photos"));
  await until("the small pictures", () => pictures(key).length === others.length + 1, SHOWN_MS);
  const [picture] = pictures(key);
  await list.change(() => pressCorner(picture!));
  if (!picture!.parentElement!.hasAttribute("data-out")) throw new Error("it is not taken out");
  click(part(key, "photos"));
  return { photo: first!, others };
}
