/**
 * The self-test of the photo calendars (`OUTDOOR_SELFTEST_CALENDAR=1`): a year of
 * drawn photos in a folder and a tour, with the faces of Emma and Oma, and a played
 * finder and Ollama, see `calendar_selftest.rs`. Every click lands on whatever lies
 * on top at that place, every key on what has the focus; what is seen is compared
 * with the core. The dialog for the file and the question before something is deleted
 * are answered here.
 *
 * With `OUTDOOR_SELFTEST_CALENDAR_PART=restart` it looks at the same calendar after
 * another start of the program. The changes are in `calendar-selftest-change.ts`,
 * what is typed into the birthdays while they are stored in `calendar-selftest-days.ts`.
 */
import { invoke } from "@tauri-apps/api/core";
import { api, books, calendars, faces, people, photoFolders, type MadeCalendar, type OpenCalendar } from "./api";
import { click, menuItem, seen } from "./books-selftest";
import { dateText, entryText } from "./calendar-days";
import { copyTitle } from "./calendar-edit-logic";
import { MOST_TEXT } from "./calendar-logic";
import { changeSteps } from "./calendar-selftest-change";
import { enterDay, typedOn } from "./calendar-selftest-days";
import {
  act,
  at,
  button,
  choose,
  ctrlZ,
  hasFocus,
  inMenu,
  input,
  InSight,
  instead,
  isTold,
  MAKING_MS,
  NO_MS,
  shown,
  SHOWN_MS,
  tiles,
  type CalendarSelftestSetup,
  type CalendarTools,
  type Kept,
  type Pdf,
} from "./calendar-selftest-tools";
import type { CalendarView } from "./calendar-view";
import { errorCode, layoutProblems, openSection, openView, pressKey, sleep, text, until, untilCore } from "./diagnostics";
import { t } from "./i18n";
import { $, all, typeInto } from "./messages-selftest-tools";
import { act as ollama, allTrue, same, told } from "./photo-selftest-tools";

const UNCHANGED = "photos_tours_and_book_unchanged";
/** Longer than any step takes: one that waits for an answer that never comes ends as well. */
const STEP_MS = 600_000;
/** A photo has the year in its name, those of the tour are of 2026. */
const YEARS = ["2024", "2026"] as const;
const MARCH = 3;
/** The day of the photo that is too coarse for a whole sheet (`calendar_selftest.rs`), as its tile says it. */
const COARSE = "2.3.2024";
const BOOK = "Seebuch";
/** Whose birthday is when: day, month. Of one the year is known. */
const EMMA = { name: "Emma", day: 12, month: MARCH };
const OMA = { name: "Oma", day: 29, month: 2 };
const OPA = { name: "Opa", day: 20, month: MARCH };

const rows = () => all("#books-list > li");
const rowOf = (id: string) => document.querySelector<HTMLElement>(`#books-list > li[data-calendar="${id}"]`);
const person = (name: string) => all("#calendar-new-persons button").find((one) => one.textContent === name)!;
/** The form knows what there is for what is chosen now. */
const counted = () => until("the number of photos", () => /\d/.test(text("calendar-new-found")) && !button("calendar-new-create").disabled);

export async function calendarSelfTest(view: CalendarView, setup: CalendarSelftestSetup): Promise<void> {
  const report: Record<string, unknown> = {};
  const layout = new Set<string>();
  let failed = false;
  const run: CalendarTools["run"] = async (name, check) => {
    // Each step begins where the one before ended; whether Base changed a photo is asked in any case.
    if (failed && name !== UNCHANGED) {
      report[name] = "skipped";
      return;
    }
    const late = sleep(STEP_MS).then(() => Promise.reject(new Error("it does not end")));
    late.catch(() => undefined);
    try {
      report[name] = await Promise.race([check(), late]);
    } catch (e) {
      // Of others only the code, as they can name files.
      report[name] = e instanceof Error ? e.message : errorCode(e);
    }
    failed ||= report[name] !== true;
    layoutProblems().forEach((problem) => layout.add(`${name}: ${problem}`));
  };
  // Whatever the page asks for by http, for whom.
  const asked = new Set<string>();
  const watch = new PerformanceObserver((list) => {
    for (const { name } of list.getEntries()) if (/^(https?|wss?):/.test(name)) asked.add(new URL(name).hostname);
  });
  watch.observe({ type: "resource", buffered: true });
  try {
    // Before anything is asked: only the played one is known.
    const { address, problem } = await books.models();
    if (address !== setup.ollama || problem !== null) throw new Error("the played Ollama does not answer");
    const tools = { run, view, setup };
    if (setup.kept === null) await firstSteps(tools);
    else await restartSteps(tools, setup.kept);
    const away = [...asked].filter((host) => !/^(127\.0\.0\.1|(\w+\.)?localhost)$/.test(host));
    report.no_net = away.length === 0 || away;
    report.layout = layout.size === 0 || [...layout];
    report.ok = Object.values(report).every((value) => value === true);
  } catch (e) {
    report.ok = false;
    report.error = e instanceof Error ? e.message : errorCode(e);
  }
  watch.disconnect();
  await api.probeReport(report);
}

/** The tour with its photos and the persons, which Base only reads for a calendar. */
async function readOnly(tour: string): Promise<string> {
  const { persons, ignored } = await people.overview();
  // Not when it was read last: that is at every start.
  const folders = (await photoFolders.list()).map(({ id, path, photos }) => [id, path, photos]);
  return JSON.stringify([await api.trackDetail(tour), persons, ignored, folders]);
}

/** The folder is read, Emma and Oma have their names, and there is a book: other self-tests do that by hand. */
async function prepare({ folder, with: many, tour }: CalendarSelftestSetup): Promise<string> {
  await photoFolders.add(folder);
  await untilCore("the photos", async () => (await photoFolders.list()).every(({ reading, read_at_ms }) => reading === null && read_at_ms !== null), MAKING_MS);
  await faces.setOn(true);
  await untilCore("the faces", async () => (await faces.state()).running === null && (await people.overview()).groups.length === 2, MAKING_MS);
  const { groups } = await people.overview();
  for (const [i, name] of [EMMA.name, OMA.name].entries()) {
    await people.name(groups.find(({ size }) => size === many[i])!.faces, [], name, null);
  }
  const book = await books.create({ tours: [tour!.id], other_days: false, amount: "short", title: BOOK }, true);
  await untilCore("the book", async () => (await books.overview()).books.some(({ id, stage }) => id === book && stage === "finished"), MAKING_MS);
  return book;
}

async function openForm(): Promise<void> {
  await openView("creative");
  await until("that nothing is being made", () => !button("calendars-new").disabled);
  click($("calendars-new"));
  await until("the form", () => seen("calendar-new-form") && all("#calendar-new-sources input").length > 0);
}

async function openCalendar(view: CalendarView, id: string): Promise<InSight> {
  await openView("creative");
  await until("the row of the calendar", () => rowOf(id) !== null);
  click(rowOf(id)!.querySelector<HTMLElement>(".zg-list-head")!);
  await finished(view, id);
  return new InSight(id);
}

const finished = (view: CalendarView, id: string) => until("the finished calendar", () => seen("calendar-finished") && view.shownId() === id && at() >= 0, MAKING_MS);

const isEntered = (what: string) => until("what was entered", () => text("days-said") === t("calendars.days.added", { what }));
const named = (one: typeof EMMA) => `${dateText(one)} · ${one.name}`;

async function firstSteps(tools: CalendarTools): Promise<void> {
  const { run, view, setup } = tools;
  const tour = setup.tour!.id;
  let book = "";
  let before = "";
  let year = 0;
  let id = "";
  const questions: string[] = [];
  let yes = false;
  view.autoConfirm = (question) => (questions.push(question), yes);

  await run("folder_persons_and_book", async () => {
    book = await prepare(setup);
    await openView("creative");
    await until("the book in the list", () => rows().length === 1);
    await act({ op: "remember", book });
    before = await readOnly(tour);
    return true;
  });

  await run("form_with_presets", async () => {
    await openForm();
    const title = input("calendar-new-title");
    year = Number($<HTMLSelectElement>("calendar-new-year").value);
    const january = $<HTMLSelectElement>("calendar-new-month").value === "1" && title.value === String(year);
    choose("calendar-new-month", "7");
    const two_years = title.value === `${year}/${String((year + 1) % 100).padStart(2, "0")}`;
    choose("calendar-new-month", "1");
    const back = title.value === String(year) && input("calendar-new-below").value === t("calendars.new.below.first");
    // A year that is none is told, and then the right ones.
    click(document.querySelector<HTMLElement>('#calendar-new-period input[value="years"]')!);
    typeInto(input("calendar-new-from"), "24");
    input("calendar-new-from").dispatchEvent(new Event("change", { bubbles: true }));
    const wrong = text("calendar-new-form").includes(t("calendars.new.wrong.year"));
    YEARS.forEach((typed, i) => typeInto(input(["calendar-new-from", "calendar-new-to"][i]!), typed));
    await counted();
    const count = t("calendars.new.photos.many", { n: setup.photos + setup.tour!.photos.length });
    await until("all photos", () => text("calendar-new-found").startsWith(count));
    const sources = all("#calendar-new-sources input") as HTMLInputElement[];
    const all_ticked = sources.length === 2 && sources.every(({ checked }) => checked);
    const october = text("calendar-new-found").includes(new Intl.DateTimeFormat("de", { month: "long" }).format(new Date(2024, 9, 1)));
    click(person(EMMA.name));
    const emma = person(EMMA.name).getAttribute("aria-pressed") === "true" && person(OMA.name).getAttribute("aria-pressed") === "false";
    // Without a Land nothing begins.
    click($("calendar-new-create"));
    const land = document.activeElement?.id === "calendar-new-land" && text("calendar-new-form").includes(t("calendars.new.wrong.land"));
    choose("calendar-new-land", "bayern");
    return allTrue({ january, two_years, back, wrong, all_ticked, october, emma, land, nothing: (await calendars.overview()).calendars.length === 0 });
  });

  await run("birthdays_entered", async () => {
    const list = $("days-fields").querySelector<HTMLElement>(".name-field-list")!;
    let come = () => {};
    const gate = new Promise<void>((resolve) => (come = resolve));
    const { overview } = people;
    const begins = await instead(people, { overview: () => gate.then(overview) }, async () => {
      click($("calendar-new-days-open"));
      await until("the dialog", () => $<HTMLDialogElement>("days-dialog").open);
      await until("that the list is empty", () => seen("days-empty"));
      const inName = document.activeElement?.id === "days-text";
      // Base knows her already, but the persons come only after the first letters.
      typeInto(input("days-text"), "Em");
      await sleep(50);
      return inName && !shown(list);
    });
    come();
    await until("the names", () => shown(list));
    const suggested = same([...list.children].map((one) => one.textContent), [EMMA.name]);
    enterDay(EMMA, "birthday", String(year - 3));
    await isEntered(named(EMMA));
    const next = document.activeElement?.id === "days-text" && input("days-text").value === "";
    enterDay(OMA);
    await isEntered(named(OMA));
    enterDay(OPA);
    await isEntered(named(OPA));
    // Twice is once, and there is no 31. April.
    enterDay(OPA);
    await until("that it is there", () => text("days-said") === t("calendars.days.there"));
    enterDay({ ...EMMA, day: 31, month: 4 });
    const wrong = text("days-wrong") === t("calendars.days.wrong.date") && document.activeElement?.id === "days-day";
    // No hand is as fast as the next line would be.
    await sleep(50);
    typeInto(input("days-text"), "");
    enterDay({ name: "Umzug", day: 8, month: 1 }, "once", String(year));
    await isEntered(`${dateText({ day: 8, month: 1 })} · Umzug`);
    // The first row is that of January.
    click(document.querySelector<HTMLElement>("#days-rows .icon")!);
    await until("the button to take it back", () => document.getElementById("days-undo") !== null);
    const removed = (await calendars.preset()).own.length === 3 && document.activeElement?.id === "days-undo";
    click($("days-undo"));
    await until("four days", () => all("#days-rows tr").length === 4);
    click($("days-done"));
    await until("the form", () => !$<HTMLDialogElement>("days-dialog").open);
    await until("the number of days", () => text("calendar-new-days").includes(t("calendars.days.count", { n: 4 })));
    return allTrue({ begins, suggested, next, wrong, removed, focus: document.activeElement?.id === "calendar-new-days-open" });
  });

  await run("birthdays_typed_on_while_they_are_stored", () => typedOn());

  await run("made_alone_cancelled_and_resumed", async () => {
    await counted();
    // The model is held: the calendar stands still at its first question.
    await ollama({ op: "hold_books", on: true });
    click($("calendar-new-create"));
    await untilCore("the question for the model", async () => (await told()).book_waits, MAKING_MS);
    await until("how far it is", () => seen("calendar-progress") && /\d/.test(text("calendar-progress")));
    id = view.shownId()!;
    const hidden = !seen("calendar-pane");
    click($("rail-creative"));
    await until("the list", () => rows().length === 2 && rowOf(id) !== null);
    const alone = button("books-new").disabled && button("calendars-new").disabled && text("creative-busy") === t("calendars.busy");
    click(rowOf(id)!.querySelector<HTMLElement>(".zg-list-head")!);
    await until("its page", () => seen("calendar-cancel"));
    click($("calendar-cancel"));
    await ollama({ op: "hold_books", on: false });
    await until("the halted calendar", () => seen("calendar-halted"), MAKING_MS);
    const halted = (await calendars.open(id)).entry.stage === "stopped" && !button("calendars-new").disabled;
    click($("calendar-resume"));
    await finished(view, id);
    const { entry, asked, undo, made } = await calendars.open(id);
    const right = entry.title === String(year) && asked.order.persons.length === 1 && !undo && made?.pages.length === 13;
    return allTrue({ hidden, alone, halted, right });
  });

  await run("pages_turned_with_their_days", async () => {
    const calendar = new InSight(id);
    const made = await calendar.made();
    await calendar.drawn(0);
    const was: number[] = [];
    const turn = async (how: () => void, to: number) => {
      how();
      await until(`page ${to}`, () => at() === to, SHOWN_MS);
      was.push(at());
    };
    await turn(() => pressKey("ArrowRight"), 1);
    await calendar.drawn(1);
    const { pages } = made;
    const january = pages[1]!.entries.map(({ day, text: what }) => `${day} ${what}`);
    const holidays = same(january, ["1 Neujahr", "6 Heilige Drei Könige", "8 Umzug"]);
    await turn(() => click($("calendar-next")), 2);
    const [leap] = pages[2]!.entries;
    const february = leap?.day === new Date(year, 2, 0).getDate() && leap.text === entryText({ text: OMA.name, kind: { birthday: { born: null } } }, year);
    await turn(() => pressKey("ArrowRight"), 3);
    const march = pages[MARCH]!.entries.filter(({ own }) => own !== null).map(({ day, text: what }) => [day, what]);
    const emma = same(march[0], [EMMA.day, "Emma wird 3"]) && march[1]?.[0] === OPA.day;
    const ticked = all("#calendar-entries input").length === 2;
    await turn(() => pressKey("End"), 12);
    const end = button("calendar-next").disabled;
    await turn(() => pressKey("Home"), 0);
    // October has no photos of its own: they are of the months beside it, and that is said here.
    await calendar.go(10);
    const borrowed = pages[10]!.fields.every(({ photo, from }) => photo !== null && from !== null) && text("calendar-hints") !== "";
    const every = photosOf(made);
    const once = new Set(every).size === every.length && !every.includes(null);
    return allTrue({ turned: same(was, [1, 2, 3, 12, 0]), holidays, february, emma, ticked, end, borrowed, once }, { january, was });
  });

  await changeSteps(tools, () => new InSight(id), year);

  await run("made_again_as_it_was_changed", async () => {
    const calendar = await openCalendar(view, id);
    const state = await calendar.state();
    await calendar.go(0);
    await calendar.change(() => choose("calendar-land", "none"));
    // Without a title and with another line below, and that is on its way still.
    await calendar.change(() => {
      click(document.querySelector<HTMLElement>('#calendar-stage [data-place="title"]')!);
      typeInto(input("calendar-edit-title"), "");
      pressKey("Enter");
    });
    typeInto(input("calendar-edit-below"), "Für Oma und Opa");
    const { edit } = calendars;
    await instead(calendars, { edit: (...change) => sleep(NO_MS).then(() => edit(...change)) }, async () => {
      await inMenu("again");
      await until("the form", () => seen("calendar-new-form"), SHOWN_MS);
    });
    await counted();
    const [title, below] = [input("calendar-new-title"), input("calendar-new-below").value];
    const fields = title.value === "" && title.placeholder === "" && below === "Für Oma und Opa";
    const land = $<HTMLSelectElement>("calendar-new-land").value === "none";
    let sent: unknown[] = [];
    const refused = { code: "busy", message: "x" };
    await instead(calendars, { create: (...order) => ((sent = order), Promise.reject(refused)) }, async () => {
      click($("calendar-new-create"));
      await until("the order", () => sent.length > 0 && !button("calendar-new-create").disabled);
    });
    const { order } = sent[0] as { order: { title: string; below: string; holidays: { land: string | null } } };
    const ordered = order.title === "" && order.below === below && order.holidays.land === null;
    await openCalendar(view, id);
    return allTrue({ fields, land, ordered, back: await calendar.back(state, 3) }, { sent });
  });

  await run("made_again_only_when_all_is_read", async () => {
    // The folders and persons come late.
    let let_go = () => {};
    const gate = new Promise<void>((resolve) => (let_go = resolve));
    const [list, overview, create] = [photoFolders.list, people.overview, calendars.create];
    let ordered = 0;
    const early = await instead(photoFolders, { list: () => gate.then(list) }, () =>
      instead(people, { overview: () => gate.then(overview) }, () =>
        instead(calendars, { create: (...order) => (ordered++, create(...order)) }, async () => {
          await inMenu("again");
          await until("the form", () => seen("calendar-new-form"));
          await sleep(NO_MS);
          const waits = button("calendar-new-create").disabled && text("calendar-new-found") === t("calendars.new.reading");
          $<HTMLFormElement>("calendar-new-form").requestSubmit();
          await sleep(NO_MS);
          let_go();
          await until("the persons", () => person(EMMA.name) !== undefined);
          await counted();
          return waits && ordered === 0;
        }),
      ),
    );
    const asked = [input("calendar-new-from").value, input("calendar-new-to").value, $<HTMLSelectElement>("calendar-new-land").value];
    const emma = person(EMMA.name).getAttribute("aria-pressed") === "true" && person(OMA.name).getAttribute("aria-pressed") === "false";
    click(document.querySelector<HTMLElement>("#view-creative-calendar-new .zg-back")!);
    await until("the list", () => seen("view-creative"));
    return allTrue({ early, same: same(asked, [...YEARS, "bayern"]), emma, focus: hasFocus() });
  });

  let copy = "";
  await run("copied_and_changed_alone", async () => {
    const calendar = await openCalendar(view, id);
    const was = await calendar.state();
    const { title } = await calendar.made();
    const offers = async () => {
      await inMenu("copy");
      await until("the dialog", () => $<HTMLDialogElement>("calendar-copy").open);
      return input("calendar-copy-name").value === copyTitle(title, MOST_TEXT) && document.activeElement === input("calendar-copy-name");
    };
    const offered = await offers();
    click($("calendar-copy-cancel"));
    await until("no dialog", () => !$<HTMLDialogElement>("calendar-copy").open);
    const cancelled = hasFocus() && (await calendars.overview()).calendars.length === 1;
    await offers();
    typeInto(input("calendar-copy-name"), "Für Oma");
    pressKey("Enter");
    await until("the copy", () => view.shownId() !== id && text("calendar-title") === "Für Oma" && !$<HTMLDialogElement>("calendar-copy").open, SHOWN_MS);
    copy = view.shownId()!;
    const focus = hasFocus();
    const other = new InSight(copy);
    await other.drawn(0);
    const alike = photosOf(await other.made()).join() === photosOf(JSON.parse(was) as MadeCalendar).join();
    await other.go(1);
    const nothing_to_undo = !shown($("calendar-undo"));
    const { pages } = await other.change(() => choose("calendar-land", "berlin"));
    await other.change(() => click($("calendar-colour")));
    const berlin = !pages[1]!.entries.some(({ day }) => day === 6);
    return allTrue({ offered, cancelled, focus, alike, nothing_to_undo, berlin, untouched: (await calendar.state()) === was });
  });

  await run("copy_deleted_after_question", async () => {
    await inMenu("delete");
    await sleep(NO_MS);
    const kept = (await act<number>({ op: "folders" })) === 2 && view.shownId() === copy && seen("calendar-pane");
    yes = true;
    await inMenu("delete");
    await until("the list", () => seen("view-creative") && rows().length === 2 && rowOf(copy) === null);
    const question = t("calendars.delete.confirm", { title: "Für Oma" });
    const there = rowOf(id) !== null && (await act<number>({ op: "folders" })) === 1;
    return allTrue({ kept, asked: same(questions, [question, question]), there, focus: document.activeElement?.id === "calendars-new" });
  });

  await run("saved_as_pdf", () => savePdfs(tools, id));

  await run(UNCHANGED, async () => {
    await act({ op: "unchanged", book });
    return (await readOnly(tour)) === before || "a tour, a folder or a person changed";
  });

  await run("kept_for_the_restart", async () => {
    const calendar = await openCalendar(view, id);
    await calendar.go(1);
    const last = await calendar.state();
    await calendar.change(() => click($("calendar-colour")));
    const page: Kept = { id, before: last, after: await calendar.state(), days: JSON.stringify(await calendars.preset()), read_only: before };
    await act({ op: "keep", what: { book, tour, page } });
    return true;
  });
}

const photosOf = (made: MadeCalendar) => made.pages.flatMap(({ fields }) => fields.map(({ photo }) => photo));

/** Both kinds of PDF; the first is asked for while the title is still being typed. */
async function savePdfs({ view, setup }: CalendarTools, id: string): Promise<unknown> {
  const calendar = await openCalendar(view, id);
  const names: string[] = [];
  view.autoSave = (name) => (names.push(name), setup.pdf);
  const save = async (kind: "screen" | "print") => {
    click($("calendar-pdf"));
    await until("the menu of the PDF", () => menuItem(kind) !== null);
    const home = document.querySelector(".zg-menu-note")?.textContent === t("calendars.pdf.home");
    const old = $("calendar-saved").firstElementChild;
    click(menuItem(kind)!);
    await until("the PDF", () => !button("calendar-pdf").disabled && $("calendar-saved").firstElementChild !== old && text("calendar-saved") !== "", MAKING_MS);
    return { ...(await act<Pdf>({ op: "pdf" })), home, told: text("calendar-saved") };
  };
  await calendar.go(MARCH);
  if ((await calendar.page(MARCH)).fields.length > 1) await calendar.change(() => click($("calendar-count-1")));
  await calendar.choosePhoto(MARCH, 0);
  await calendar.showPhotos();
  const tile = [...tiles("kept"), ...tiles("month")].find((one) => one.querySelector(".book-tile-time")!.textContent === COARSE)!;
  if (tile.getAttribute("aria-pressed") !== "true") await calendar.change(() => click(tile));
  pressKey("Escape");
  const coarse = text("calendar-hints").includes("zu grob");
  await calendar.go(0);
  click(document.querySelector<HTMLElement>('#calendar-stage [data-place="title"]')!);
  typeInto(input("calendar-edit-title"), "Unser Kalender");
  // Not without the title, nor without any other change; and why is told.
  const refused = async (what: string) => {
    click($("calendar-pdf"));
    await until("the menu of the PDF", () => menuItem("screen") !== null);
    click(menuItem("screen")!);
    await until("why there is no PDF", () => text("calendar-saved") === what, SHOWN_MS);
    return isTold(t("error.calendar_photo_gone")) && names.length === 0 && !button("calendar-pdf").disabled;
  };
  const fails = () => sleep(NO_MS).then((): Promise<OpenCalendar> => Promise.reject({ code: "calendar_photo_gone", message: "x" }));
  const without = await instead(calendars, { edit: fails }, async () => {
    const title = await refused(t("books.pdf.unstored", { what: t("calendars.changed.title") }));
    const kept = input("calendar-edit-title").value === "Unser Kalender";
    typeInto(input("calendar-edit-title"), (await calendar.made()).title);
    click($("calendar-colour"));
    return title && kept && (await refused(t("calendars.pdf.unstored")));
  });
  typeInto(input("calendar-edit-title"), "Unser Kalender");
  const screen = await save("screen");
  const print = await save("print");
  const words = screen.words.replace(/\s+/g, " ");
  return allTrue(
    {
      without,
      // Both have the title that was still being typed.
      names: names.length === 2 && names.every((name) => /Kalender Unser Kalender\.pdf$/.test(name)),
      pages: screen.pages === 13 && print.pages === 13,
      sizes: same([screen.size, print.size], [[297, 210], [303, 216]]),
      note: screen.home && screen.told.includes(t("calendars.pdf.home")),
      coarse: coarse && print.told.includes(t("books.pdf.coarse")),
      title: words.includes("Unser Kalender"),
      days: ["Januar", "Neujahr", "Emma wird 3", "Dezember"].every((one) => words.includes(one)),
      // That is only said in Base.
      borrowed: !words.includes("Aus "),
    },
    { names, sizes: [screen.size, print.size], pages: [screen.pages, print.pages], coarse },
  );
}

async function restartSteps({ run, view }: CalendarTools, { book, tour, page }: NonNullable<CalendarSelftestSetup["kept"]>): Promise<void> {
  const { id } = page;
  const questions: string[] = [];
  view.autoConfirm = (question) => (questions.push(question), true);

  await run("all_there_after_a_restart", async () => {
    await openView("creative");
    await until("both in the list", () => rows().length === 2);
    const calendar = await openCalendar(view, id);
    await calendar.go(1);
    const days = JSON.stringify(await calendars.preset()) === page.days;
    await openSection("creative-models");
    const n = (JSON.parse(page.days) as { own: unknown[] }).own.length;
    await until("the number of days", () => text("creative-days").includes(t("calendars.days.count", { n })));
    return allTrue({ calendar: (await calendar.state()) === page.after, days });
  });

  await run("undone_after_a_restart", async () => {
    const calendar = await openCalendar(view, id);
    await calendar.go(1);
    let taken = false;
    await calendar.change(() => (taken = ctrlZ()));
    return allTrue({ taken, back: (await calendar.state()) === page.before });
  });

  await run("deleted_with_the_book_left", async () => {
    await inMenu("delete");
    await until("the book alone", () => seen("view-creative") && rows().length === 1 && rows()[0]!.dataset.book === book);
    return allTrue({ asked: questions.length === 1, folders: (await act<number>({ op: "folders" })) === 0, days: (await calendars.preset()).own.length > 0 });
  });

  await run(UNCHANGED, async () => {
    await act({ op: "unchanged", book });
    return (await readOnly(tour)) === page.read_only || "a tour, a folder or a person changed";
  });
}

/** `null` outside of this self-test. */
export const calendarSetup = () => invoke<CalendarSelftestSetup | null>("selftest_calendar");
