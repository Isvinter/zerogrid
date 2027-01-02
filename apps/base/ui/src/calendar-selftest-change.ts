/**
 * The steps of the calendar self-test in which a finished calendar is changed, see
 * `calendar-selftest.ts`. All but the last one take back what they did with the
 * button or Strg+Z, and compare the calendar with how they found it.
 */
import { calendars, library, type LibraryQuery, type MadeCalendar, type OpenCalendar } from "./api";
import { click } from "./books-selftest";
import {
  at,
  button,
  chosen,
  clickTwice,
  ctrlZ,
  enterOn,
  hasFocus,
  input,
  InSight,
  instead,
  isTold,
  markOn,
  NO_MS,
  said,
  shown,
  SHOWN_MS,
  spots,
  ticks,
  tiles,
  choose,
  type CalendarTools,
} from "./calendar-selftest-tools";
import { pressKey, sleep, text, until, untilCore } from "./diagnostics";
import { t } from "./i18n";
import { $, typeInto } from "./messages-selftest-tools";
import { allTrue } from "./photo-selftest-tools";

/** The sheet of January is changed most: it has photos of its own to spare. */
const JANUARY = 1;
const MARCH = 3;
const APRIL = 4;

const photosOn = (made: MadeCalendar, page: number) => made.pages[page]!.fields.map(({ photo }) => photo);
const focused = () => document.activeElement?.id ?? "";
const undone = (what: string) => until(`"${what}" to be told`, () => said() === t("calendars.undone", { what }));
const moving = () => document.querySelector<HTMLElement>("#calendar-stage .book-spot.moving");

/** Moves the photo that is held by an arrow key, which is let go again. */
function arrow(key: string): void {
  pressKey(key);
  document.activeElement!.dispatchEvent(new KeyboardEvent("keyup", { key, bubbles: true }));
}

/** Pulls `el` with the mouse in small steps. */
function drag(el: HTMLElement, dx: number, dy: number): void {
  const { left, top, width, height } = el.getBoundingClientRect();
  const [x, y] = [left + width / 2, top + height / 2];
  const send = (target: EventTarget, type: string, part: number, buttons: number) =>
    target.dispatchEvent(new MouseEvent(type, { clientX: x + dx * part, clientY: y + dy * part, button: 0, buttons, bubbles: true, cancelable: true }));
  send(document.elementFromPoint(x, y)!, "mousedown", 0, 1);
  for (let i = 1; i <= 8; i++) send(document, "mousemove", i / 8, 1);
  send(document, "mouseup", 1, 0);
}

/** Looks for photos in a month and in a year, with words and without; at the end nothing is looked for. */
async function inThePeriod(field: HTMLInputElement): Promise<Record<string, boolean>> {
  const list = (part: string) => $<HTMLSelectElement>(`calendar-photos-${part}`);
  const values = (part: string) => [...list(part).options].map(({ value }) => value);
  const found = async (query: Partial<LibraryQuery>) => {
    const { months } = await library.find({ text: "", shows: null, source: "all", years: null, month: null, person: null, ...query });
    return months.flatMap(({ photos }) => photos.map(({ id }) => id));
  };
  const shows = (ids: string[]) => tiles("found").map((tile) => tile.dataset.photo).join() === ids.join();
  await until("the years", () => list("from").options.length > 1);
  const year = values("from")[1]!;
  const years: [number, number] = [Number(year), Number(year)];
  const only = await found({ month: MARCH });
  choose("calendar-photos-month", String(MARCH));
  await until("the photos of March", () => shows(only), SHOWN_MS);
  const without_words = only.length > 0 && tiles("kept").length === 0 && $("calendar-photos-list-found").textContent!.includes(t("calendars.photo.found.period"));
  const oma = await found({ text: "Oma", month: MARCH });
  typeInto(field, "Oma");
  await until("those with Oma", () => shows(oma), SHOWN_MS);
  const with_words = oma.length > 0 && oma.length < only.length;
  const of_year = await found({ text: "Oma", years });
  choose("calendar-photos-month", "");
  choose("calendar-photos-from", year);
  choose("calendar-photos-to", year);
  await until("those of the year", () => shows(of_year), SHOWN_MS);
  typeInto(field, "");
  const all = await found({ years });
  await until("all of the year", () => shows(all.slice(0, tiles("found").length)) && tiles("found").length > of_year.length, SHOWN_MS);
  // Another try begins without a period.
  click($("calendar-photo-other"));
  await until("the photos to go", () => !shown($("calendar-photos")));
  click($("calendar-photo-other"));
  await until("the shortlist without a period", () => tiles("kept").length > 0 && tiles("found").length === 0, SHOWN_MS);
  return { without_words, with_words, year: of_year.length > oma.length, forgotten: list("from").value === "" && list("to").value === "" };
}

export async function changeSteps({ run }: CalendarTools, now: () => InSight, year: number): Promise<void> {
  await run("cover_photo_and_title", async () => {
    const calendar = now();
    await calendar.go(0);
    const before = await calendar.state();
    const photo = await calendar.choosePhoto(0, 0);
    // The fields are hidden while the photo is chosen.
    const hidden = !shown(input("calendar-edit-title"));
    click(spots("title")[0]!);
    const title = focused() === "calendar-edit-title" && chosen() === "title";
    typeInto(input("calendar-edit-title"), `Familie ${year}`);
    const named = (await calendar.change(() => pressKey("Enter"))).title === `Familie ${year}`;
    await until("the title above", () => text("calendar-title") === `Familie ${year}`);
    // What is typed is stored when the field is left.
    click(spots("below")[0]!);
    typeInto(input("calendar-edit-below"), "Emma und Paul");
    const below = (await calendar.change(() => click(spots("photo:")[0]!))).below === "Emma und Paul";
    const again = chosen() === `photo:${photo}`;
    await calendar.showPhotos();
    // Whatever stands on a sheet changes places with it.
    const tile = tiles("kept").find((one) => one.getAttribute("aria-pressed") !== "true")!;
    const other = tile.dataset.photo!;
    const swapped = await calendar.change(() => click(tile));
    const swap = photosOn(swapped, 0)[0] === other && swapped.pages.slice(1).some(({ fields }) => fields.some((field) => field.photo === photo));
    const follows = chosen() === `photo:${other}`;
    const back = await calendar.back(before, 3);
    pressKey("Escape");
    return allTrue({ hidden, title, named, below, again, swap, follows, back });
  });

  await run("strg_z_in_a_field", async () => {
    const calendar = now();
    const state = await calendar.state();
    click(spots("title")[0]!);
    typeInto(input("calendar-edit-title"), "Nur getippt");
    // There it is for the letters.
    const left_alone = !ctrlZ();
    typeInto(input("calendar-edit-title"), (await calendar.made()).title);
    pressKey("Escape");
    await sleep(NO_MS);
    return allTrue({ left_alone, same: (await calendar.state()) === state });
  });

  await run("sheet_changed", async () => {
    const calendar = now();
    await calendar.go(JANUARY);
    const before = await calendar.state();
    const first = (await calendar.page(JANUARY)).fields.length;
    let steps = 0;
    const wrong: string[] = [];
    const change = async (name: string, press: () => void, is: (made: MadeCalendar, had: MadeCalendar) => boolean) => {
      const had = await calendar.made();
      const made = await calendar.change(press);
      steps++;
      if (!is(made, had)) wrong.push(name);
      if (!hasFocus()) wrong.push(`${name}: focus`);
    };
    for (const n of [1, 2, 3, 4].filter((one) => one !== first)) {
      await change(`count ${n}`, () => enterOn($(`calendar-count-${n}`)), ({ pages }) => pages[JANUARY]!.fields.length === n);
      if ($(`calendar-count-${n}`).getAttribute("aria-pressed") !== "true") wrong.push(`count ${n}: button`);
    }
    if ((await calendar.page(JANUARY)).other_cut) {
      const areas = ({ pages }: MadeCalendar) => JSON.stringify(pages[JANUARY]!.fields.map(({ x, y, w, h }) => [x, y, w, h]));
      await change("cut", () => enterOn($("calendar-cut")), (made, had) => areas(made) !== areas(had));
    } else wrong.push("no other cut");
    await change("colour", () => enterOn($("calendar-colour")), (made, had) => made.pages[JANUARY]!.key !== had.pages[JANUARY]!.key);
    await change("as proposed", () => enterOn($("calendar-proposed")), ({ pages }) => pages[JANUARY]!.as_proposed === true && pages[JANUARY]!.fields.length === first);
    // The button went, and the focus had to go somewhere.
    const gone = !shown($("calendar-proposed")) && focused() === "calendar-undo";
    const last = steps;
    const back = await calendar.back(before, last);
    return allTrue({ gone, back, right: wrong.length === 0 }, { wrong });
  });

  await run("undone_by_key_and_from_another_page", async () => {
    const calendar = now();
    const before = await calendar.state();
    await calendar.change(() => click($("calendar-colour")));
    await calendar.change(() => ctrlZ());
    await undone(t("calendars.changed.colour"));
    const back = (await calendar.state()) === before;
    // Nothing is left to take back, and the button goes.
    const none = !(await calendar.open()).undo;
    const focus = hasFocus();
    await calendar.change(() => click($("calendar-colour")));
    await calendar.go(APRIL);
    ctrlZ();
    await until("the sheet that was changed", () => at() === JANUARY, SHOWN_MS);
    await calendar.drawn(JANUARY);
    await undone(t("calendars.changed.colour"));
    return allTrue({ back, none, focus, all_back: (await calendar.state()) === before });
  });

  await run("exchanged_from_the_shortlist", async () => {
    const calendar = now();
    await calendar.go(JANUARY);
    const before = await calendar.state();
    const photo = await calendar.choosePhoto(JANUARY, 0);
    await calendar.showPhotos();
    const spare = tiles("kept").find((one) => markOn(one) === "")!;
    const wanted = spare.dataset.photo!;
    const made = await calendar.change(() => enterOn(spare));
    // The field may be another one: where the photos change, the cut is chosen again.
    const there = photosOn(made, JANUARY).includes(wanted) && !JSON.stringify(made.pages).includes(photo);
    // The next one can be tried at once: the tile stays, and the place is still chosen.
    const stays = document.activeElement === spare && spare.isConnected && markOn(spare) === t("calendars.photo.here") && chosen() === `photo:${wanted}`;
    const next = tiles("kept").find((one) => markOn(one) === "")!;
    const second = await calendar.change(() => enterOn(next));
    const tried = photosOn(second, JANUARY).includes(next.dataset.photo!);
    const back = await calendar.back(before, 2);
    await undone(t("calendars.changed.photo"));
    const focus = hasFocus();
    pressKey("Escape");
    return allTrue({ there, stays, tried, back, focus });
  });

  await run("exchanged_by_search", async () => {
    const calendar = now();
    const before = await calendar.state();
    const photo = await calendar.choosePhoto(JANUARY, 0);
    await calendar.showPhotos();
    const field = document.querySelector<HTMLInputElement>("#calendar-photos .photo-search input")!;
    typeInto(field, "Oma");
    await until("photos with Oma", () => tiles("found").length > 0 && tiles("kept").length === 0, SHOWN_MS);
    // One of another sheet: the two change places.
    const { pages } = await calendar.made();
    const elsewhere = pages.findIndex(({ fields }, page) => page > JANUARY && fields.some((one) => tiles("found").some((tile) => tile.dataset.photo === one.photo)));
    const on = pages[elsewhere]!;
    const tile = tiles("found").find((one) => on.fields.some((had) => had.photo === one.dataset.photo))!;
    const wanted = tile.dataset.photo!;
    const made = await calendar.change(() => click(tile));
    const swapped = photosOn(made, JANUARY).includes(wanted) && photosOn(made, elsewhere).includes(photo);
    // Now a photo that stands nowhere.
    const free = tiles("found").find((one) => markOn(one) === "");
    if (free === undefined) return "no photo that was found is free";
    const put = free.dataset.photo!;
    const filled = photosOn(await calendar.change(() => click(free)), JANUARY).includes(put);
    const back = await calendar.back(before, 2);
    await undone(t("calendars.changed.swap", { page: on.name }));
    typeInto(field, "");
    await until("the shortlist again", () => tiles("kept").length > 0 && tiles("found").length === 0);
    const period = await inThePeriod(field);
    click($("calendar-photo-other"));
    const closed = !shown($("calendar-photos"));
    pressKey("Escape");
    return allTrue({ swapped, filled, back, ...period, closed, nothing_chosen: chosen() === null });
  });

  await run("crop_moved", async () => {
    const calendar = now();
    const before = await calendar.state();
    const field = await movable(calendar);
    const photo = await calendar.choosePhoto(JANUARY, field);
    const crop = async () => (await calendar.page(JANUARY)).fields.find((one) => one.photo === photo)!.shown!;
    const { crop: proposed } = await crop();
    const start = async () => {
      await until("that it can be moved", () => !button("calendar-crop").disabled, SHOWN_MS);
      click($("calendar-crop"));
      await until("the photo that moves", () => moving() !== null && document.activeElement === moving(), SHOWN_MS);
    };
    // One of the two directions has room.
    const byKeys = async () => {
      const had = JSON.stringify((await crop()).crop);
      for (const key of ["ArrowRight", "ArrowDown", "ArrowLeft", "ArrowUp"]) {
        arrow(key);
        await sleep(100);
        if (shown($("calendar-crop-reset"))) break;
      }
      await untilCore("where it is now", async () => JSON.stringify((await crop()).crop) !== had, SHOWN_MS);
    };
    await start();
    await byKeys();
    const moved = (await crop()).crop_edited;
    await calendar.change(() => click($("calendar-crop-reset")));
    const reset = !(await crop()).crop_edited && moving() === null && hasFocus();
    await start();
    const was = JSON.stringify(await crop());
    drag(moving()!, 40, 40);
    await sleep(100);
    if (!shown($("calendar-crop-reset"))) drag(moving()!, -40, -40);
    await untilCore("where it was pulled to", async () => JSON.stringify(await crop()) !== was, SHOWN_MS);
    // The click after the mouse let go did not end it.
    const holds = moving() !== null && chosen() === `photo:${photo}`;
    click($("calendar-crop"));
    await calendar.drawn();
    const by_mouse = JSON.stringify(await crop());
    // Back to that of Base, and at once back to one's own; then it can still be moved.
    await until("the button", () => shown($("calendar-crop-automatic")));
    click($("calendar-crop-automatic"));
    ctrlZ();
    await until("that it is taken back", () => said() !== "", SHOWN_MS);
    await calendar.drawn();
    const own = JSON.stringify(await crop()) === by_mouse;
    await start();
    const moves_again = moving() !== null;
    click($("calendar-crop"));
    await calendar.change(() => click($("calendar-crop-automatic")));
    const automatic = !(await crop()).crop_edited && JSON.stringify((await crop()).crop) === JSON.stringify(proposed) && !shown($("calendar-crop-automatic"));
    pressKey("Escape");
    await allBack(calendar, before);
    return allTrue({ moved, reset, holds, own, moves_again, automatic });
  });

  await run("left_out_once_by_a_double_click", async () => {
    const calendar = now();
    const before = await calendar.state();
    let steps = 0;
    if ((await calendar.page(JANUARY)).fields.length < 3) {
      await calendar.change(() => click($("calendar-count-3")));
      steps++;
    }
    const count = (await calendar.page(JANUARY)).fields.length;
    const photo = await calendar.choosePhoto(JANUARY, 1);
    let sent = 0;
    const edit = calendars.edit;
    const made = await instead(calendars, { edit: (...change) => (sent++, edit(...change)) }, async () => {
      const after = await calendar.change(() => clickTwice($("calendar-photo-out")));
      await sleep(NO_MS);
      return after;
    });
    const at = document.activeElement?.id || document.activeElement?.tagName;
    const once = sent === 1 && photosOn(made, JANUARY).length === count - 1 && !photosOn(made, JANUARY).includes(photo);
    const focus = hasFocus();
    return allTrue({ once, nothing_chosen: chosen() === null, focus, back: await calendar.back(before, steps + 1) }, { sent, at });
  });

  await run("empty_field_filled", async () => {
    const calendar = now();
    const before = await calendar.state();
    const steps = await emptied(calendar, JANUARY);
    const focus = hasFocus();
    const [empty] = spots("empty:");
    const offers = spots().length === 1 && empty!.textContent === t("calendars.photo.choose") && text("calendar-hints").includes(t("calendars.hint.empty.one"));
    // There is nothing else to do with it: the photos are there at once.
    click(empty!);
    await until("photos to choose", () => tiles("kept").length > 0, SHOWN_MS);
    const only = text("calendar-photo-other") === t("calendars.photo.choose") && !shown($("calendar-photo-out")) && !shown($("calendar-crop"));
    const tile = tiles("kept").find((one) => markOn(one) === "")!;
    const put = tile.dataset.photo!;
    const made = await calendar.change(() => click(tile));
    const filled = photosOn(made, JANUARY).join() === put && chosen() === `photo:${put}`;
    const back = await calendar.back(before, steps + 1);
    pressKey("Escape");
    return allTrue({ focus, offers, only, filled, back });
  });

  await run("failed_change_undoes_nothing_older", async () => {
    const calendar = now();
    const before = await calendar.state();
    await calendar.change(() => click($("calendar-colour")));
    const older = await calendar.state();
    const reason = t("error.calendar_photo_gone");
    let undos = 0;
    const undo = calendars.undo;
    const fails = () => sleep(NO_MS).then((): Promise<OpenCalendar> => Promise.reject({ code: "calendar_photo_gone", message: "x" }));
    const taken = await instead(calendars, { edit: fails, undo: (id) => (undos++, undo(id)) }, async () => {
      click($("calendar-colour"));
      await sleep(50);
      const by_key = ctrlZ();
      await until("the reason", () => isTold(reason));
      await sleep(NO_MS);
      return by_key;
    });
    const stays = isTold(reason) && (await calendar.state()) === older;
    // Asked for once it is known, it is for the older one.
    return allTrue({ taken, stays, nothing_sent: undos === 0, back: await calendar.back(before, 1) }, { undos });
  });

  await run("click_on_the_page_before", async () => {
    const calendar = now();
    await calendar.go(JANUARY);
    const before = await calendar.state();
    // Two sheets with an empty field at the same place: that of the one in sight must not mean the other.
    const steps: [number, number][] = [];
    for (const page of [JANUARY, JANUARY + 1]) {
      await calendar.go(page);
      steps.unshift([page, await emptied(calendar, page)]);
    }
    await calendar.go(JANUARY);
    click($("calendar-next"));
    const still = at() === JANUARY;
    click(spots("empty:")[0]!);
    const nothing = chosen() === null && !shown($("calendar-photos"));
    await until("the next page", () => at() === JANUARY + 1, SHOWN_MS);
    await calendar.drawn(JANUARY + 1);
    const later = chosen() === null;
    // On its own page it goes.
    click(spots("empty:")[0]!);
    const chosen_there = chosen() === "empty:0";
    for (const [page, count] of steps) {
      await calendar.go(page);
      for (let i = 0; i < count; i++) await calendar.change(() => click($("calendar-undo")));
    }
    return allTrue({ still, nothing, later, chosen_there, back: (await calendar.state()) === before });
  });

  await run("birthday_hidden_and_back", async () => {
    const calendar = now();
    await calendar.go(MARCH);
    const before = await calendar.state();
    const [emma] = ticks();
    const has = ({ pages }: MadeCalendar) => pages[MARCH]!.entries.some(({ own }) => own === emma!.value);
    emma!.focus();
    const hidden = !has(await calendar.change(() => click(emma!))) && !emma!.checked;
    const focus = document.activeElement === emma;
    // A tick has nothing of its own to take back.
    const shows = has(await calendar.change(() => ctrlZ()));
    await undone(t("calendars.changed.hidden"));
    await until("the tick", () => emma!.checked);
    return allTrue({ hidden, focus, shows, back: (await calendar.state()) === before });
  });

  await run("failed_tick_is_told_by_the_buttons", async () => {
    const calendar = now();
    await calendar.go(MARCH);
    const before = await calendar.state();
    const [emma] = ticks();
    const reason = t("error.calendar_photo_gone");
    const fails = () => sleep(NO_MS).then((): Promise<OpenCalendar> => Promise.reject({ code: "calendar_photo_gone", message: "x" }));
    const told = await instead(calendars, { setDays: fails }, async () => {
      click(emma!);
      await until("the reason", () => isTold(reason), SHOWN_MS);
      await until("the tick as it was", () => emma!.checked);
      const land = $<HTMLSelectElement>("calendar-land");
      const had = land.value;
      choose("calendar-land", "berlin");
      // Not of this one any more.
      const cleared = said() === "";
      await until("the reason", () => isTold(reason), SHOWN_MS);
      await until("the Land as it was", () => land.value === had);
      return cleared && text("message") === "";
    });
    await calendar.change(() => click(emma!));
    const cleared = said() === "";
    await calendar.change(() => ctrlZ());
    await undone(t("calendars.changed.hidden"));
    // What was said of the undo goes with the next tick.
    await calendar.change(() => click(emma!));
    const gone = said() === "";
    return allTrue({ told, cleared, gone, back: await calendar.back(before, 1) });
  });

  await run("changed_birthdays_taken_over", async () => {
    const calendar = now();
    const entries = async () => (await calendar.page(MARCH)).entries.map(({ text: what }) => what).join();
    const had = await entries();
    click($("calendar-days-open"));
    await until("the dialog", () => $<HTMLDialogElement>("days-dialog").open && shown($("days-fields")));
    typeInto(input("days-text"), "Paul");
    choose("days-kind", "birthday");
    choose("days-day", "25");
    choose("days-month", String(MARCH));
    click($("days-add"));
    await until("four days and one", () => document.querySelectorAll("#days-rows tr").length === 5);
    click($("days-done"));
    await until("the news", () => text("calendar-news").includes(t("calendars.changed")), SHOWN_MS);
    const focus = focused() === "calendar-days-open";
    const not_yet = (await entries()) === had;
    // No change of the calendar comes of it by itself.
    enterOn($("calendar-take"));
    await untilCore("the new day", async () => (await entries()).includes("Paul"), SHOWN_MS);
    await calendar.drawn();
    await until("no news", () => $("calendar-news").childElementCount === 0 && ticks().length === 3);
    const after = focused() === "calendar-sheet-title";
    await calendar.change(() => ctrlZ());
    await undone(t("calendars.changed.own"));
    const back = (await entries()) === had && text("calendar-news").includes(t("calendars.changed"));
    await calendar.change(() => click($("calendar-take")));
    return allTrue({ focus, not_yet, after, back, there: (await entries()).includes("Paul") });
  });
}

/** A field of January whose photo is cut off, so that it can be moved. */
async function movable(calendar: InSight): Promise<number> {
  const { fields } = await calendar.page(JANUARY);
  for (let i = 0; i < fields.length; i++) {
    await calendar.choosePhoto(JANUARY, i);
    if (shown($("calendar-crop"))) return i;
  }
  throw new Error("no photo can be moved");
}

/** Leaves out all photos of the sheet in sight; how many changes that took. */
async function emptied(calendar: InSight, page: number): Promise<number> {
  const several = (await calendar.page(page)).fields.length > 1;
  if (several) await calendar.change(() => click($("calendar-count-1")));
  await calendar.choosePhoto(page, 0);
  await calendar.change(() => enterOn($("calendar-photo-out")));
  return several ? 2 : 1;
}

/** Takes back whatever was done since `state`. */
async function allBack(calendar: InSight, state: string): Promise<void> {
  for (let i = 0; i < 12 && (await calendar.state()) !== state; i++) await calendar.change(() => click($("calendar-undo")));
  if ((await calendar.state()) !== state) throw new Error("the calendar is not as it was");
}
