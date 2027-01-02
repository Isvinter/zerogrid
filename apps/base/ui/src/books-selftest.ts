/**
 * The self-test of "Kreativ" (`OUTDOOR_SELFTEST_BOOKS=<tour package>`): books
 * of an invented tour package and of a way in the test region, with an Ollama
 * played in the process of Base (see `book_selftest.rs`) and a stand-in for
 * whisper-cli. Every click lands on whatever lies on top at that place, as one
 * of a mouse does. The dialogs of the system are replaced: the question before
 * something is deleted, and the choice of the file for the PDF.
 *
 * With `OUTDOOR_SELFTEST_BOOKS_PART=change` and then `restart` it changes a
 * book instead, see `books-selftest-change.ts`.
 */
import { invoke } from "@tauri-apps/api/core";
import { api, books, events, type BooksOverview } from "./api";
import { progressText } from "./books-logic";
import { changeSteps, restartSteps, type BookTools, type Kept } from "./books-selftest-change";
import type { BooksView } from "./books-view";
import {
  clickElement,
  deleteInMenu,
  errorCode,
  layoutProblems,
  openConnections,
  openTour,
  openView,
  pressKey,
  sleep,
  text,
  until,
  untilCore,
} from "./diagnostics";
import { t } from "./i18n";
import type { MapView } from "./map";
import { $, all, newPassword, typeInto } from "./messages-selftest-tools";
import { undisturbed } from "./selftest-run";
import type { ToursPanel } from "./tours";

export interface BooksSelftestSetup {
  /** The tour package, and a GPX file whose way lies in the test region. */
  tours: [string, string];
  /** Where the PDFs go. */
  pdf: string;
  /** The address of the played Ollama. */
  ollama: string;
  part: "make" | "change" | "restart";
  /** What the part `change` left; `null` in the others. */
  kept: Kept | null;
}

export interface Stored {
  maps: { name: string; tried: boolean; bytes: number; credit: string | null }[];
  captions: string[];
  /** The whole book. */
  all: unknown;
}

export type Request =
  | { op: "hold"; on: boolean }
  | { op: "stop" }
  | { op: "marks" }
  | { op: "stored"; book: string }
  | { op: "asked"; words: string }
  | { op: "folders" }
  | { op: "pdf" }
  | { op: "pdf_text" }
  | { op: "say"; words: string | null }
  | { op: "refuse"; book: string; on: boolean }
  | { op: "lose_photo"; photo: string }
  | { op: "keep"; what: Kept };

export const act = <T = null>(request: Request) => invoke<T>("selftest_books_do", { request });

/** What the stand-in for whisper-cli hears (`fake-whisper.sh`). */
const HEARD = "Abzweig zur Hütte ist zu.";
/** The title the played model writes. */
const TITLE = "Wege am See";
/** The names of the two tours. */
const [PACKAGE, WAY] = ["Zugspitze mini", "Probeweg"];
/** The tour of the part `change`. */
const MANY = "Viele Fotos";
/** A map without any content is smaller as JPEG. */
const LEAST_MAP_BYTES = 200_000;
const MAKING_MS = 60_000;

const button = (id: string) => $<HTMLButtonElement>(id);
export const seen = (id: string) => $(id).getClientRects().length > 0;
const part = () => document.querySelector<HTMLImageElement>("#book-stage img")?.dataset.part ?? null;
export const menuItem = (action: string) =>
  document.querySelector<HTMLElement>(`.zg-menu [role="menuitem"][data-action="${action}"]`);
const signedIn = () => ($("rail-account").hidden ? "" : ($("rail-account").querySelector(".rail-label")?.textContent ?? ""));
const rowOf = (id: string) => document.querySelector<HTMLElement>(`#books-list > li[data-book="${id}"]`);
const tourBoxes = () =>
  all("#book-new-tours li").map((row) => ({
    title: row.querySelector(".book-tour-title")?.textContent ?? "",
    box: row.querySelector("input")!,
  }));
const tourBox = (title: string) => tourBoxes().find((one) => one.title === title)!.box;

/** The words of an error of this file or of a step that timed out; of others only the code, as they can name folders. */
const why = (e: unknown): string => (e instanceof Error ? e.message : errorCode(e));

/** Clicks what lies on top at the centre of `el`; an error if that is something else. */
export function click(el: HTMLElement): void {
  el.scrollIntoView({ block: "nearest" });
  const { left, top, width, height } = el.getBoundingClientRect();
  const hit = document.elementFromPoint(left + width / 2, top + height / 2);
  if (!(hit instanceof Element) || !el.contains(hit)) throw new Error(`${el.id || el.className || el.tagName} is covered`);
  if (el instanceof HTMLButtonElement && el.disabled) throw new Error(`${el.id} is disabled`);
  clickElement(el);
}

/** The flight to the tours just imported is over, and the map keeps its place. */
async function mapRests(view: MapView): Promise<void> {
  let last = "";
  await until("the map at rest", () => {
    const now = mapState(view);
    const rests = now === last && !view.map.isMoving() && view.map.areTilesLoaded();
    last = now;
    return rests;
  });
  // A flight may begin a moment after the import.
  await sleep(500);
  await until("the map at rest", () => !view.map.isMoving());
}

/** Where the map stands and how large it is drawn. */
function mapState(view: MapView): string {
  const { lng, lat } = view.map.getCenter();
  const { width, height } = view.map.getCanvas();
  const place = [lng.toFixed(6), lat.toFixed(6), view.map.getZoom().toFixed(4), view.map.getBearing(), view.map.getPitch()];
  const { sources, layers } = view.map.getStyle();
  return JSON.stringify([place, width, height, Object.keys(sources).sort(), layers.length, all(".book-map").length]);
}

export async function booksSelfTest(
  view: MapView,
  tours: ToursPanel,
  booksView: BooksView,
  setup: BooksSelftestSetup,
): Promise<void> {
  undisturbed();
  const report: Record<string, unknown> = {};
  const run = async (name: string, check: () => Promise<unknown>) => {
    try {
      report[name] = await check();
    } catch (e) {
      report[name] = why(e);
    }
  };
  const layout = new Set<string>();
  const lookAtLayout = () => layoutProblems().forEach((problem) => layout.add(problem));
  const asked: string[] = [];
  booksView.autoConfirm = (question) => (asked.push(question), true);
  booksView.autoSave = () => setup.pdf;
  tours.autoConfirm = () => true;

  /** The first step told of each stage. */
  let begun: { stage: string; done: number; total: number }[] = [];
  await events.onBooksProgress(({ stage, done, total }) => {
    if (begun.at(-1)?.stage !== stage) begun.push({ stage, done, total });
  });

  const overview = (): Promise<BooksOverview> => books.overview();
  const newest = async () => (await overview()).books[0]!.id;
  const openForm = async () => {
    await openView("creative");
    await until("no book is being made", () => !button("books-new").disabled, MAKING_MS);
    click($("books-new"));
    await until("tours to choose", () => tourBoxes().length > 0);
  };
  /** The form with these tours ticked, once the core has looked at them. */
  const tick = async (...titles: string[]) => {
    for (const title of titles) click(tourBox(title));
    await until("the look at the tours", () => !button("book-new-create").disabled);
  };
  const finished = (id: string) =>
    until("the finished book", () => seen("book-finished") && booksView.shownId() === id && part() !== null, MAKING_MS);
  const back = async () => {
    click(document.querySelector<HTMLElement>("#view-creative-book .zg-back")!);
    await until("list of books", () => seen("view-creative"));
  };
  const openBook = async (id: string) => {
    await openView("creative");
    await until("row of the book", () => rowOf(id) !== null);
    click(rowOf(id)!.querySelector<HTMLElement>(".zg-list-head")!);
    await finished(id);
  };
  /** Saves the book in sight; `click` counts or not. */
  const save = async (kind: "screen" | "print", press: (el: HTMLElement) => void = click) => {
    // Of the last time.
    const old = $("book-saved").firstElementChild;
    press($("book-pdf"));
    await until("menu of the PDF", () => menuItem(kind) !== null);
    press(menuItem(kind)!);
    const isNew = () => $("book-saved").firstElementChild !== old && /\d/.test(text("book-saved"));
    await until("the PDF", () => isNew() && !button("book-pdf").disabled, MAKING_MS);
    const { pdf, pages } = await act<{ pdf: boolean; pages: number }>({ op: "pdf" });
    const told = document.querySelector("#book-saved p")?.textContent;
    if (!pdf || told !== t("books.pdf.saved", { n: pages })) throw new Error(`told "${told}", the file has ${pages} pages`);
    return pages;
  };

  /** Signs in to the test server, which takes over what there is; answers the password. */
  const signUp = async () => {
    const { address: server, accounts } = await invoke<{ address: string; accounts: { name: string; code: string }[] }>(
      "selftest_books_server",
    );
    const { name, code } = accounts[0]!;
    const password = newPassword();
    await openConnections();
    await until("server overview", () => !button("publish-check").disabled);
    typeInto($<HTMLInputElement>("publish-address"), server);
    click($("publish-check"));
    await until("links to sign in", () => !$("account-first").hidden, 20_000);
    click($("account-first-invite"));
    await until("invitation form", () => !$("account-gate").hidden && !$("account-invite-form").hidden);
    typeInto($<HTMLInputElement>("account-invite-code"), code);
    typeInto($<HTMLInputElement>("account-invite-password"), password);
    typeInto($<HTMLInputElement>("account-invite-repeat"), password);
    click($("account-invite-submit"));
    // The tour made without an account comes along.
    await until("question to take over", () => $<HTMLDialogElement>("account-confirm").open, 20_000);
    click($("account-confirm-yes"));
    await until("signed in", () => $("account-gate").hidden && signedIn() === name, 20_000);
    return password;
  };

  /** The report of a part in which every step is true. */
  const tell = async () => {
    report.layout = layout.size === 0 || [...layout];
    report.ok = Object.values(report).every((value) => value === true);
    await api.probeReport(report);
  };

  try {
    // Before anything is asked: only the played one is known.
    const { address, problem } = await books.models();
    if (address !== setup.ollama || problem !== null) throw new Error("the played Ollama does not answer");
    const tools: BookTools = { run, layout, view: booksView, openBook, save, signUp };
    if (setup.kept !== null) {
      await restartSteps(tools, setup.kept);
      return await tell();
    }
    await openView("tours");
    await tours.importPaths([...setup.tours]);
    await until("two tours", () => document.querySelectorAll("#track-list li[data-id]").length === 2);
    if (setup.part === "change") {
      const order = async (...titles: string[]) => {
        const last = booksView.shownId();
        await openForm();
        await tick(...titles);
        click($("book-new-create"));
        await until("another book", () => booksView.shownId() !== last, MAKING_MS);
        return newest();
      };
      const make = async () => {
        const id = await order(MANY, WAY);
        await finished(id);
        return id;
      };
      await changeSteps({ ...tools, make, order: () => order(MANY) }, WAY);
      return await tell();
    }
    // Without a note it would only be a line in the table, and have no map.
    const way = (await api.tracksList()).find(({ name }) => name === WAY)!;
    await api.noteAdd(way.id, null, "Blick auf den Eibsee.");
    await openView("plan");
    await mapRests(view);
    const map = mapState(view);

    let first = "";
    await run("clicks_to_pdf", async () => {
      let clicks = 0;
      const press = (el: HTMLElement) => {
        click(el);
        clicks++;
      };
      await openView("creative");
      if (!seen("books-empty")) throw new Error("the list is not empty");
      await act({ op: "hold", on: true });
      press($("books-new"));
      await until("tours to choose", () => tourBoxes().length === 2);
      press(tourBox(PACKAGE));
      await until("the look at the tours", () => !button("book-new-create").disabled);
      lookAtLayout();
      begun = [];
      press($("book-new-create"));
      // The model is held: the book stands still at its first question.
      await run("progress_seen", async () => {
        const words = progressText("judge", 0, 1);
        await until("the judging", () => text("book-progress").includes(words), MAKING_MS);
        const bar = document.querySelector<HTMLProgressElement>("#book-progress progress")!;
        const found = {
          bar: bar.max > 0 && bar.value === 0,
          live: text("books-live") === words,
          rail: $("rail-creative").getAttribute("aria-label")?.includes(t("books.badge")) ?? false,
          pages_hidden: !seen("book-pane"),
        };
        lookAtLayout();
        await act({ op: "hold", on: false });
        first = await newest();
        await finished(first);
        const order = begun.map(({ stage }) => stage).join();
        return (Object.values(found).every(Boolean) && order === "speech,photos,judge,captions,texts,pages") || { ...found, order };
      });
      await act({ op: "hold", on: false });
      report.pdf_pages = await save("screen", press);
      // Nothing is typed on the way: every step up to here is one of these clicks.
      return clicks;
    });

    await run("voice_note_heard", async () => {
      const tour = (await books.open(first)).order.tours[0]!;
      const { media } = await api.trackDetail(tour);
      const texts = media.filter(({ record }) => record.kind === "voice").map(({ record }) => record.text);
      const { all: book, captions } = await act<Stored>({ op: "stored", book: first });
      const inBook = JSON.stringify(book).includes(HEARD);
      return (texts.join() === HEARD && inBook && captions.length > 0 && captions.every((caption) => caption !== "")) || { texts, inBook, captions };
    });

    await run("pages_turned_by_key_and_click", async () => {
      const { parts } = await books.open(first);
      const last = parts.length - 1;
      const was: (string | null)[] = [];
      const turn = async (how: () => void, to: number) => {
        how();
        // One that is not turned to stands in the report.
        await until(`part ${to}`, () => part() === String(to), 20_000).catch(() => undefined);
        was.push(part());
      };
      await turn(() => click($("book-next")), 1);
      await turn(() => click($("book-prev")), 0);
      await turn(() => pressKey("ArrowRight"), 1);
      await turn(() => pressKey("ArrowLeft"), 0);
      await turn(() => pressKey("End"), last);
      const atEnd = button("book-next").disabled && text("book-at") === t("books.page.back");
      await turn(() => pressKey("Home"), 0);
      const atStart = button("book-prev").disabled && text("book-at") === t("books.page.front");
      const drawn = (document.querySelector<HTMLImageElement>("#book-stage img")?.naturalWidth ?? 0) >= 800;
      lookAtLayout();
      const right = last > 2 && was.join() === [1, 0, 1, 0, last, 0].join() && atEnd && atStart && drawn;
      return right || { was, last, atEnd, atStart, drawn };
    });

    let second = "";
    await run("cancelled_then_resumed", async () => {
      await back();
      await openForm();
      await tick(PACKAGE, WAY);
      const hint = text("book-new-title-hint") === t("books.new.title.written");
      // The first book has the same photos, each marked once.
      const photos = await act<number>({ op: "marks" });
      await act({ op: "hold", on: true });
      click($("book-new-create"));
      await until("the judging", () => text("book-progress").includes(progressText("judge", 0, 1)), MAKING_MS);
      second = await newest();
      click($("book-cancel"));
      await until("word of the stop", () => text("book-progress").includes(t("books.stopping")));
      await act({ op: "hold", on: false });
      await until("the halted book", () => seen("book-halted"), MAKING_MS);
      const { books: list, running } = await overview();
      const entry = list.find(({ id }) => id === second);
      const halted = {
        stage: entry?.stage,
        pages: entry?.pages,
        running: running !== null,
        reason: text("book-reason") === t("books.halted.stopped"),
      };
      lookAtLayout();
      begun = [];
      click($("book-resume"));
      await finished(second);
      // The mark that was under way at the stop is kept, not asked for again.
      const marks = (await act<number>({ op: "marks" })) - photos;
      // While the tours are read, which a resumed book does not need, the number of photos is not known.
      const kept = photos > 0 && marks === photos && begun[0]?.stage === "photos" && begun[0].total > 0;
      const right = hint && halted.stage === "stopped" && halted.pages === 0 && !halted.running && halted.reason && kept;
      return right || { hint, ...halted, photos, marks, begun };
    });

    await run("title_by_model", async () => {
      const { title } = (await books.open(second)).entry;
      return (title === TITLE && text("book-title") === TITLE) || { title, shown: text("book-title") };
    });

    await run("map_from_region", async () => {
      const stored = () => act<Stored>({ op: "stored", book: second });
      await untilCore("tried maps", async () => (await stored()).maps.every(({ tried }) => tried), 40_000);
      const { maps } = await stored();
      const inside = maps.find(({ name }) => name === WAY);
      const outside = maps.find(({ name }) => name === PACKAGE);
      report.map_bytes = inside?.bytes ?? 0;
      const right =
        maps.length === 2 &&
        inside !== undefined &&
        inside.bytes >= LEAST_MAP_BYTES &&
        inside.credit?.includes("OpenStreetMap") === true &&
        // No region holds this way: its line stays.
        outside?.bytes === 0;
      // The print has the map; the photos of the package are far too small for one.
      const pages = await save("print");
      const coarse = all("#book-saved li").length > 0;
      return (right && coarse) || { maps, pages, coarse };
    });

    await run("covers_only_in_sight", async () => {
      const covers = () => all("#books-list img[src]").length;
      await openView("plan");
      // As after a change while the list is out of sight, and as at the start.
      await booksView.refresh();
      const rows = all("#books-list > li").length;
      const hidden = covers();
      await openView("creative");
      await until("covers", () => covers() === 2);
      return (rows === 2 && hidden === 0) || { rows, hidden };
    });

    await run("map_untouched_after", async () => {
      await openView("plan");
      await until("the map", () => !$("map-wrap").hidden && !seen("book-pane"));
      await mapRests(view);
      const now = mapState(view);
      return now === map || { before: map, after: now };
    });

    await run("made_again_without_a_deleted_tour", async () => {
      await openView("tours");
      const titleOf = (row: HTMLElement) => row.querySelector(".zg-list-title")?.textContent ?? "";
      const row = all("#track-list li[data-id]").find((one) => titleOf(one).includes(WAY))!;
      await openTour(row.dataset.id!);
      deleteInMenu();
      await until("one tour", () => document.querySelectorAll("#track-list li[data-id]").length === 1);
      // The book that has it stays whole.
      await openBook(second);
      const kept = (await act<Stored>({ op: "stored", book: second })).maps.length === 2;
      click($("book-more"));
      await until("menu of the book", () => menuItem("again") !== null);
      click(menuItem("again")!);
      await until("the look at the tours", () => tourBoxes().length > 0 && !button("book-new-create").disabled);
      const ticked = tourBoxes().map(({ title, box }) => `${title}:${box.checked}`);
      const count = text("book-new-found").startsWith(t("books.new.tour"));
      click($("book-new-create"));
      await until("another book", () => booksView.shownId() !== second);
      const third = await newest();
      await finished(third);
      const { order } = await books.open(third);
      const right = kept && ticked.join() === `${PACKAGE}:true` && count && order.tours.length === 1 && third !== second;
      return right || { kept, ticked, count, tours: order.tours.length };
    });

    await run("deleted_after_question", async () => {
      const id = await newest();
      click($("book-more"));
      await until("menu of the book", () => menuItem("delete") !== null);
      click(menuItem("delete")!);
      await until("the row gone", () => seen("view-creative") && rowOf(id) === null && rowOf(second) !== null);
      const question = asked.join() === t("books.delete.confirm", { title: PACKAGE });
      const folders = await act<number>({ op: "folders" });
      return (question && folders === 2) || { asked, folders };
    });

    await run("plain_offered_without_ollama", async () => {
      const answered = await act<number>({ op: "stop" });
      await openForm();
      await tick(PACKAGE);
      const offered = {
        button: text("book-new-create") === t("books.new.create.plain"),
        reason: text("book-new-hints").includes(t("books.models.ollama_silent")),
        title: text("book-new-title-hint") === t("books.new.title.plain"),
      };
      // The deleted book, whose page is still the last one shown.
      const last = booksView.shownId();
      click($("book-new-create"));
      await until("another book", () => booksView.shownId() !== last);
      const plain = await newest();
      await finished(plain);
      const { captions } = await act<Stored>({ op: "stored", book: plain });
      const unwritten = captions.length > 0 && captions.every((caption) => caption === "");
      const right = Object.values(offered).every(Boolean) && unwritten && answered > 0;
      return right || { ...offered, captions, answered };
    });

    await run("removed_with_account", async () => {
      const password = await signUp();
      await openView("creative");
      await until("books of the account", () => all("#books-list > li").length === 3);

      click($("rail-account"));
      await until("section konto", () => seen("view-account"));
      click($("account-remove"));
      const dialog = $<HTMLDialogElement>("account-remove-dialog");
      await until("the dialog", () => dialog.open);
      const told = seen("account-remove-books") && text("account-remove-books") === t("account.remove.books.many", { n: 3 });
      typeInto($<HTMLInputElement>("account-remove-password"), password);
      click($("account-remove-confirm"));
      await until("no account", () => signedIn() === "" && !dialog.open, 20_000);
      await openView("creative");
      await until("empty list", () => seen("books-empty") && all("#books-list > li").length === 0);
      const folders = await act<number>({ op: "folders" });
      return (told && folders === 0) || { told, folders };
    });

    report.layout = layout.size === 0 || [...layout];
    const numbers = ["clicks_to_pdf", "pdf_pages", "map_bytes"];
    const steps = Object.entries(report).filter(([name]) => !numbers.includes(name));
    const [clicks, pages] = [report.clicks_to_pdf, report.pdf_pages];
    report.ok =
      steps.every(([, value]) => value === true) &&
      typeof clicks === "number" && clicks <= 5 &&
      typeof pages === "number" && pages > 2 && pages % 2 === 0;
  } catch (e) {
    report.ok = false;
    report.error = why(e);
    report.message = text("message");
  }
  await api.probeReport(report);
}
