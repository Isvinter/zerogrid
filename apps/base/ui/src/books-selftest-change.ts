/**
 * Changing a book: the parts `change` and `restart` of the books self-test
 * (`OUTDOOR_SELFTEST_BOOKS_PART`, see `books-selftest.ts`). `change` makes a
 * book of a package with more photos than fit and of a way without any, and
 * changes it with the mouse and the keys. `restart` is another start of the
 * program with the same data folder.
 */
import { books, type BookPart, type OpenBook } from "./api";
import { placeOf, placeName, shown, textOf, textPlace } from "./book-edit-logic";
import { act, click, menuItem, seen, type Stored } from "./books-selftest";
import { findSteps, labelSteps, wishSteps } from "./books-selftest-wish";
import type { BooksView } from "./books-view";
import { layoutProblems, openView, pressKey, sleep, text, until, untilCore } from "./diagnostics";
import { t } from "./i18n";
import { $, all, pressEnter, typeInto } from "./messages-selftest-tools";

export interface BookTools {
  run(name: string, check: () => Promise<unknown>): Promise<void>;
  layout: Set<string>;
  view: BooksView;
  openBook(id: string): Promise<void>;
  /** Saves the book in sight; answers the pages of the file. */
  save(kind: "screen" | "print"): Promise<number>;
  /** Signs in to an account of the test server; answers its password. */
  signUp(): Promise<string>;
}

interface ChangeTools extends BookTools {
  /** Makes the book to be changed. */
  make(): Promise<string>;
  /** Only begins another one. */
  order(): Promise<string>;
}

/** What has to be there after a restart. */
export interface Kept {
  id: string;
  caption: string;
  book: string;
  pdf: string;
}

export const SHOWN_MS = 20_000;
const CAPTION = "Am Steg, kurz vor dem Regen";
const DAY_TEXT = "Von Hand geschrieben: Der Weg war kurz, der Blick weit.";
const BOOK_TITLE = "Mein Seebuch";

export const spot = (key: string) => document.querySelector<HTMLButtonElement>(`.book-spot[data-place="${key}"]`);
export const spotsOf = (kind: string) => all(`.book-spot[data-place^="${kind}"]`);
export const button = (id: string) => $<HTMLButtonElement>(id);
const field = () => $<HTMLTextAreaElement>("book-text");
export const chosen = () => document.querySelector<HTMLElement>('.book-spot[aria-pressed="true"]')?.dataset.place ?? null;
const image = () => document.querySelector<HTMLImageElement>(".book-page > img");
const at = () => Number(image()?.dataset.part);
const rows = () => all("#book-changes li").map((row) => row.querySelector("span")!.textContent ?? "");
const undoFirst = () => click(document.querySelector<HTMLElement>("#book-changes li button")!);
export const tiles = () => all(".book-tiles button");
const isUsed = (tile: HTMLElement) => !tile.querySelector<HTMLElement>(".book-tile-used")!.hidden;
const said = () => text("book-edit-said");
/** True, or what was found. */
export const allTrue = (found: Record<string, boolean>, more: object = {}) =>
  Object.values(found).every(Boolean) || { ...found, ...more };

/** Asks for the photos that can take the place of the chosen one. */
export async function candidates(): Promise<void> {
  click($("book-photo-other"));
  await until("photos to choose", () => tiles().length > 0);
}

/** Presses, moves or releases the mouse there, on whatever lies on top. */
function mouse(type: string, x: number, y: number, buttons = 1): void {
  const target = document.elementFromPoint(x, y) ?? document.body;
  target.dispatchEvent(new MouseEvent(type, { clientX: x, clientY: y, buttons, button: 0, bubbles: true, cancelable: true }));
}

/** What a person does who is done with a field: the browser tells the change when it is left. */
const typeText = (words: string) => typeInto(field(), words);

const showsPart = (part: BookPart) => image()?.src.includes(encodeURIComponent(part.key)) ?? false;

/** The page in sight is the one the core has, with its places. */
export async function drawn(id: string, part: number): Promise<void> {
  await untilCore(
    "the page as it is now",
    async () => {
      const now = (await books.open(id)).parts[part]!;
      const keys = now.left_out ? [] : now.spots.map((one) => placeOf(one).key);
      const there = all(".book-spot").map((one) => one.dataset.place!);
      return at() === part && showsPart(now) && keys.sort().join() === there.sort().join();
    },
    SHOWN_MS,
  );
}

async function turnTo(part: number): Promise<void> {
  while (at() !== part) {
    const before = at();
    click($(before < part ? "book-next" : "book-prev"));
    await until("the next page", () => at() !== before, SHOWN_MS);
  }
}

/** Presses something that changes the part in sight, and waits until it is seen. */
export async function changeOf(id: string, part: number, press: () => void): Promise<void> {
  const before = (await books.open(id)).parts[part]!.key;
  press();
  await untilCore("the change", async () => (await books.open(id)).parts[part]!.key !== before, SHOWN_MS);
  await drawn(id, part);
}

const placesOf = ({ spots }: BookPart) => JSON.stringify(spots.map(({ kind, x, y, w, h }) => [kind, x, y, w, h]));

/** Longer than a caption may be. */
const TOO_LONG = "Sehr lang ".repeat(14).trim();

async function pdfWords(tools: BookTools): Promise<{ pages: number; words: string }> {
  const pages = await tools.save("screen");
  const words = await act<string>({ op: "pdf_text" });
  return { pages, words: words.replace(/\s+/g, " ") };
}

export async function changeSteps(tools: ChangeTools, way: string): Promise<void> {
  const { layout, view } = tools;
  const run = (name: string, check: () => Promise<unknown>) =>
    tools.run(name, async () => {
      const found = await check();
      layoutProblems().forEach((problem) => layout.add(`${name}: ${problem}`));
      return found;
    });

  // A map for a book is a box of its own beside the page, only while it is drawn.
  let maps = 0;
  const watch = new MutationObserver((changes) => {
    for (const { addedNodes } of changes) {
      for (const node of addedNodes) if (node instanceof Element && node.matches(".book-map")) maps++;
    }
  });
  watch.observe(document.body, { childList: true });
  const id = await tools.make();
  await labelSteps(run, id);
  const open = (): Promise<OpenBook> => books.open(id);
  // The page is never empty while something is changed.
  let empty = 0;
  const pageWatch = new MutationObserver(() => {
    if (!(image()?.complete && image()!.naturalWidth > 0)) empty++;
  });
  pageWatch.observe($("book-stage"), { childList: true, subtree: true });

  const change = (part: number, press: () => void) => changeOf(id, part, press);
  const book = await open();
  const last = book.parts.length - 1;
  const part = book.parts.findIndex((p) => p.photos.length >= 2 && p.layouts >= 2);
  if (part < 1) throw new Error("no spread with two photos and another layout");

  await run("table_without_a_map", async () => {
    const stored = () => act<Stored>({ op: "stored", book: id });
    // The way of the package has a page of its own, and lies in no region.
    await untilCore("the other way tried", async () => (await stored()).maps.some(({ tried }) => tried), SHOWN_MS);
    const table = last - 1;
    await turnTo(table);
    await drawn(id, table);
    const { maps: ways } = await stored();
    const { maps: wanted, parts } = await open();
    return allTrue(
      {
        seen: image()!.naturalWidth >= 800,
        nothing_to_choose: parts[table]!.photos.length === 0 && all(".book-spot").length === 0,
        said_so: button("book-layout-next").disabled && seen("book-spread-out"),
        not_asked: maps === 0 && wanted.length === 0,
        untouched: ways.find(({ name }) => name === way)?.tried === false,
      },
      { ways, wanted, maps },
    );
  });
  watch.disconnect();

  await turnTo(part);
  await drawn(id, part);

  await run("chosen_and_left", async () => {
    const first = spotsOf("photo:")[0]!;
    click(first);
    const named = text("book-edit-title") === first.getAttribute("aria-label") && chosen() === first.dataset.place;
    pressKey("ArrowRight");
    const stays = at() === part;
    pressKey("Escape");
    const none = chosen() === null && seen("book-layout-next") && document.activeElement === first;
    click(first);
    const pane = $("book-pane").getBoundingClientRect();
    mouse("click", pane.left + pane.width / 2, pane.top + 4, 0);
    const beside = chosen() === null;
    first.focus();
    pressKey("Enter");
    const inside = document.activeElement?.id === "book-photo-other";
    pressKey("Escape");
    return allTrue({ named, stays, none, beside, inside });
  });

  await run("quote_without_a_place", async () => {
    const quote = book.parts[part]!.texts.find((which) => which !== "Title" && "Quote" in which);
    if (!quote) return "the spread has no quote";
    const { key } = textPlace(quote);
    const line = t("books.edit.quote_lost.one");
    const told = () => all("#book-edit p").some((p) => p.textContent === line && p.offsetParent !== null);
    const lost = spot(key) === null && told() && shown(textOf(await open(), quote)) !== "";
    // Fewer photos make room for it.
    let out = 0;
    while (spot(key) === null && spotsOf("photo:").length > 1) {
      click(spotsOf("photo:").at(-1)!);
      await change(part, () => click($("book-photo-out")));
      out++;
    }
    const has = out > 0 && spot(key) !== null && !told();
    while (rows().length > 0) await change(part, undoFirst);
    return allTrue({ lost, has, back: spot(key) === null && told() }, { out });
  });

  await run("photo_replaced", async () => {
    const before = spotsOf("photo:")[0]!.dataset.place!;
    const slot = book.parts[part]!.photos.findIndex(({ photo }) => `photo:${photo}` === before);
    click(spot(before)!);
    await candidates();
    const used = tiles().map(isUsed);
    const [first] = tiles();
    const wanted = first!.dataset.photo!;
    await until("its small picture", () => first!.querySelector("img")!.naturalWidth > 0);
    await change(part, () => click(first!));
    const now = await open();
    return allTrue(
      {
        unused_first: !used[0] && used.lastIndexOf(false) < used.indexOf(true),
        was_new: !(wanted in book.photos),
        there: now.parts[part]!.photos[slot]?.photo === wanted && spot(before) === null,
        follows: chosen() === `photo:${wanted}`,
        told: rows().join() === t("books.change.replaced", { what: placeName(now, { key: "", what: "photo", photo: wanted }) }),
        quiet: said() === "",
      },
      { rows: rows(), said: said() },
    );
  });

  await run("photos_swapped", async () => {
    const mine = chosen()!.slice("photo:".length);
    const placeIn = ({ parts }: OpenBook, photo: string) => {
      const where = parts.findIndex(({ photos }) => photos.some((slot) => slot.photo === photo));
      return `${where}/${parts[where]?.photos.findIndex((slot) => slot.photo === photo)}`;
    };
    const before = await open();
    await until("the photos again", () => tiles().some(isUsed) && tiles().every((tile) => tile.dataset.photo !== mine));
    // One of the same shape: another one may not fit there.
    const shape = (photo: string) => before.photos[photo]!.width > before.photos[photo]!.height;
    const other = tiles().find((tile) => isUsed(tile) && shape(tile.dataset.photo!) === shape(mine))!.dataset.photo!;
    await change(part, () => click(tiles().find((tile) => tile.dataset.photo === other)!));
    const now = await open();
    const right = placeIn(now, mine) === placeIn(before, other) && placeIn(now, other) === placeIn(before, mine);
    return allTrue({ right, said: said() === "", follows: chosen() === `photo:${other}` });
  });

  await run("crop_dragged", async () => {
    let found: HTMLElement | null = null;
    let where = part;
    for (const place of [part, 0]) {
      pressKey("Escape");
      await turnTo(place);
      await drawn(id, place);
      for (const one of [...spotsOf("photo:"), ...spotsOf("cover")]) {
        click(one);
        if (button("book-photo-crop").disabled) continue;
        [found, where] = [one, place];
        break;
      }
      if (found) break;
    }
    if (!found) return "no photo is cut off";
    const key = found.dataset.place!;
    const now = async () => {
      const { photos, cover } = await open();
      return photos[key === "cover" ? cover.photo! : key.slice("photo:".length)]!.crop;
    };
    const differ = (a: { x: number; y: number }, b: { x: number; y: number }) => Math.hypot(a.x - b.x, a.y - b.y) > 1e-3;
    const before = await now();
    click($("book-photo-crop"));
    const shot = found.querySelector("img")!;
    await until("the photo to move", () => shot.naturalWidth > 0);
    const box = found.getBoundingClientRect();
    const [x, y] = [box.left + box.width / 2, box.top + box.height / 2];
    const positions = [shot.style.objectPosition];
    // Towards the side where more of the photo is left.
    const step = [before.x < 0.5 ? -4 : 4, before.y < 0.5 ? -4 : 4] as const;
    mouse("mousedown", x, y);
    for (let i = 1; i <= 5; i++) {
      mouse("mousemove", x + step[0] * i, y + step[1] * i);
      positions.push(shot.style.objectPosition);
    }
    // Time enough for one that is told too early to be stored.
    await sleep(700);
    const untold = !differ(await now(), before);
    mouse("mouseup", x + step[0] * 5, y + step[1] * 5, 0);
    mouse("click", x + step[0] * 5, y + step[1] * 5, 0);
    const kept = chosen() === key;
    await untilCore("the crop stored", async () => differ(await now(), before), SHOWN_MS);
    const dragged = await now();
    // The arrow keys go to what was dragged. Without this the report would only say that they did nothing.
    const focused = document.activeElement === found;
    found.focus();
    pressKey(step[0] < 0 ? "ArrowRight" : "ArrowLeft");
    pressKey(step[1] < 0 ? "ArrowDown" : "ArrowUp");
    document.activeElement!.dispatchEvent(new KeyboardEvent("keyup", { key: "ArrowLeft", bubbles: true }));
    await untilCore("the crop of the keys", async () => differ(await now(), dragged), SHOWN_MS);
    click($("book-photo-crop"));
    await drawn(id, where);
    await until("the page alone", () => document.querySelector(".book-spot img") === null, SHOWN_MS);
    const line = t("books.change.crop", { what: text("book-edit-title") });
    const told = rows().includes(line);
    // Taken back, and moved again before the answer: from the suggested crop, not from the old one.
    const row = all("#book-changes li").find((one) => one.querySelector("span")!.textContent === line);
    click(row!.querySelector("button")!);
    click($("book-photo-crop"));
    await until("the photo to move again", () => found!.classList.contains("moving"), SHOWN_MS);
    const from = found.querySelector("img")!.style.objectPosition;
    const back = from === positions[0] && !differ(await now(), before) && document.activeElement === found;
    pressKey(step[0] < 0 ? "ArrowRight" : "ArrowLeft");
    pressKey(step[1] < 0 ? "ArrowDown" : "ArrowUp");
    document.activeElement!.dispatchEvent(new KeyboardEvent("keyup", { key: "ArrowLeft", bubbles: true }));
    click($("book-photo-crop"));
    await untilCore("the crop after the undo", async () => differ(await now(), before), SHOWN_MS);
    await drawn(id, where);
    pressKey("Escape");
    return allTrue({ follows: new Set(positions).size >= 3, untold, kept, focused, told, back }, { positions, from, rows: rows() });
  });

  await turnTo(part);
  await drawn(id, part);
  const caption = spotsOf("caption:")[0]!.dataset.place!;
  const ofCaption = { Caption: caption.slice("caption:".length) };
  const captionNow = async () => shown(textOf(await open(), ofCaption));
  const day = Number(spotsOf("day:")[0]?.dataset.place?.slice("day:".length) ?? NaN);
  const dayTextNow = async () => shown((await open()).days[day]!.text);

  await run("text_typed_and_stored", async () => {
    click(spot(caption)!);
    const focused = document.activeElement === field();
    typeText("Am Steg");
    pressEnter(field());
    await untilCore("the text stored", async () => (await captionNow()) === "Am Steg", SHOWN_MS);
    await drawn(id, part);
    // Too long: it stays in the field, the PDF waits for it and leads to it.
    typeText(TOO_LONG);
    click(spotsOf("photo:")[0]!);
    await until("why it is not stored", () => said() !== "", SHOWN_MS);
    const why = said().includes(t("books.edit.error.too_long", { most: book.most.caption }));
    const closing = (await view.flush(3000)) === "failed";
    pressKey("Escape");
    click($("book-pdf"));
    await until("menu of the PDF", () => menuItem("screen") !== null);
    click(menuItem("screen")!);
    await until("why there is no PDF", () => document.getElementById("book-unstored-show") !== null, SHOWN_MS);
    click($("book-unstored-show"));
    const led = chosen() === caption && field().value === TOO_LONG;
    // Turning the page stores it.
    typeText(CAPTION);
    click($("book-next"));
    await until("the next page", () => at() === part + 1, SHOWN_MS);
    await untilCore("the text stored", async () => (await captionNow()) === CAPTION, SHOWN_MS);
    await turnTo(part);
    await drawn(id, part);
    return allTrue({ focused, why, closing, led });
  });

  await run("text_typed_while_the_file_is_chosen", async () => {
    const file = view.autoSave!;
    click(spot(caption)!);
    view.autoSave = (name) => {
      typeText(TOO_LONG);
      return file(name);
    };
    try {
      click($("book-pdf"));
      await until("menu of the PDF", () => menuItem("screen") !== null);
      click(menuItem("screen")!);
      await until("an end", () => $("book-saved").childElementCount > 0 && !button("book-pdf").disabled, SHOWN_MS);
    } finally {
      view.autoSave = file;
    }
    const why = document.getElementById("book-unstored-show") !== null;
    const no_file = await act({ op: "pdf" }).then(
      () => false,
      () => true,
    );
    typeText(CAPTION);
    pressEnter(field());
    await until("no word of it", () => $("book-saved").childElementCount === 0, SHOWN_MS);
    const stored = (await captionNow()) === CAPTION;
    pressKey("Escape");
    return allTrue({ why, no_file, stored });
  });

  await run("rewrite_kept_what_was_typed", async () => {
    click(spot(`day:${day}`)!);
    await until("a model", () => !button("book-text-write").disabled);
    const proposal = "Es ging gemütlich los. Am Ende blieb Zeit für eine Pause.";
    await act({ op: "say", words: proposal });
    await act({ op: "hold", on: true });
    click($("book-text-write"));
    const says = text("book-text-status") === t("books.write.running") && button("book-text-write").disabled;
    typeText("Selbst getippt, während das Modell schreibt.");
    // Off to another text: there it is locked, and typing goes on.
    click(spot(caption)!);
    const locked = button("book-text-write").disabled && text("book-text-status") === t("books.write.other");
    field().setSelectionRange(2, 2);
    await act({ op: "hold", on: false });
    await until("word of the text", () => text("book-edit-news") !== "", SHOWN_MS);
    const cursor = document.activeElement === field() && field().selectionStart === 2;
    click($("book-news-show"));
    const kept = field().value === "Selbst getippt, während das Modell schreibt.";
    const proposed = seen("book-text-proposed") && text("book-text-proposed") === proposal;
    // "Behalten": the own one stays.
    click($("book-text-keep"));
    const gone = !seen("book-text-proposed");
    const stored = (await dayTextNow()) === "Selbst getippt, während das Modell schreibt.";
    return allTrue({ says, locked, cursor, kept, proposed, gone, stored });
  });

  await run("taken_text_failed_and_kept_what_was_typed", async () => {
    const proposal = "Früh war es still am Weg. Später kam die Sonne heraus.";
    await act({ op: "say", words: proposal });
    click($("book-text-write"));
    await until("the proposal", () => seen("book-text-proposed"), SHOWN_MS);
    const typed = "Noch nicht gespeichert.";
    typeText(typed);
    let stays = false;
    await act({ op: "refuse", book: id, on: true });
    try {
      click($("book-text-take"));
      await until("why it failed", () => said() !== "", SHOWN_MS);
      stays = field().value === typed && seen("book-text-proposed") && (await dayTextNow()) !== proposal;
    } finally {
      await act({ op: "refuse", book: id, on: false });
    }
    // Now it works, and the text is that of the model.
    click($("book-text-take"));
    await until("the text taken", () => field().value === proposal, SHOWN_MS);
    const { edited, by_model } = (await open()).days[day]!.text;
    return allTrue({ stays, taken: edited === proposal && by_model });
  });

  await run("rewrite_gave_nothing", async () => {
    // Nobody on the photos is known: such a caption is refused, twice.
    await act({ op: "say", words: "Ein Wanderer am Weg" });
    click(spot(caption)!);
    click($("book-text-write"));
    await until("word of it", () => text("book-text-status") === t("books.write.nothing"), SHOWN_MS);
    await act({ op: "say", words: null });
    const stays = field().value === CAPTION && (await captionNow()) === CAPTION;
    const again = !button("book-text-write").disabled && !seen("book-text-proposed");
    click(spot(`day:${day}`)!);
    typeText(DAY_TEXT);
    pressKey("Escape");
    await untilCore("the own text", async () => (await dayTextNow()) === DAY_TEXT, SHOWN_MS);
    await drawn(id, part);
    return allTrue({ stays, again });
  });

  await wishSteps(run, id, caption, `day:${day}`);

  await run("layout_changed", async () => {
    const before = (await open()).parts[part]!;
    await change(part, () => click($("book-layout-next")));
    const now = (await open()).parts[part]!;
    const listed = rows().includes(t("books.change.layout"));
    const row = all("#book-changes li").find((one) => one.querySelector("span")!.textContent === t("books.change.layout"))!;
    const moved = placesOf(now) !== placesOf(before);
    await change(part, () => click(row.querySelector("button")!));
    const back = placesOf((await open()).parts[part]!) === placesOf(before) && !rows().includes(t("books.change.layout"));
    const texts = (await captionNow()) === CAPTION && (await dayTextNow()) === DAY_TEXT;
    return allTrue({ listed, moved, back, texts });
  });

  await turnTo(part);
  await drawn(id, part);

  await run("photo_left_out_and_back", async () => {
    const photo = spotsOf("photo:").at(-1)!.dataset.place!;
    const changed = rows().length;
    const { spots } = (await open()).parts[part]!;
    click(spot(photo)!);
    await change(part, () => click($("book-photo-out")));
    const gone = spot(photo) === null && chosen() === null;
    const what = placeName(await open(), { key: "", what: "photo", photo: photo.slice("photo:".length) });
    const line = t("books.change.left_out", { what });
    const row = all("#book-changes li").find((one) => one.querySelector("span")!.textContent === line);
    if (!row) return { gone, rows: rows() };
    await change(part, () => click(row.querySelector("button")!));
    return allTrue({ gone, back: JSON.stringify((await open()).parts[part]!.spots) === JSON.stringify(spots), rows: rows().length === changed });
  });

  await run("text_without_a_place", async () => {
    const photo = spotsOf("photo:").at(-1)!.dataset.place!;
    const words = photo.replace("photo:", "caption:");
    const which = { Caption: photo.slice("photo:".length) };
    const { suggested } = textOf(await open(), which)!;
    const changed = rows().length;
    click(spot(words)!);
    const told = () => field().getAttribute("aria-describedby")!.split(" ").includes("book-text-emoji");
    const no_emoji = !seen("book-text-emoji") && !told();
    const long = `${"Sehr lang ".repeat(14)}🌧`;
    typeText(long);
    const emoji = seen("book-text-emoji") && told();
    pressKey("Escape");
    await until("why it is not stored", () => said() !== "", SHOWN_MS);
    click($("book-pdf"));
    await until("menu of the PDF", () => menuItem("screen") !== null);
    click(menuItem("screen")!);
    await until("why there is no PDF", () => document.getElementById("book-unstored-show") !== null, SHOWN_MS);
    // Without its photo it would not be printed: nothing leads to it, and nothing waits for it.
    click(spot(photo)!);
    await change(part, () => click($("book-photo-out")));
    const quiet = document.getElementById("book-unstored-show") === null;
    const { pages } = (await open()).entry;
    const saved = (await tools.save("screen")) === pages;
    const what = placeName(await open(), { key: "", what: "photo", photo: which.Caption });
    const line = t("books.change.left_out", { what });
    const row = all("#book-changes li").find((one) => one.querySelector("span")!.textContent === line);
    await change(part, () => click(row!.querySelector("button")!));
    click(spot(words)!);
    const back = field().value === long;
    pressKey("Escape");
    await until("why it is not stored", () => said() !== "", SHOWN_MS);
    click(spot(words)!);
    typeText("Kurz");
    pressEnter(field());
    await untilCore("the short text", async () => shown(textOf(await open(), which)) === "Kurz", SHOWN_MS);
    await until("no word of the long one", () => said() === "", SHOWN_MS);
    await until("its change", () => rows().length === 1, SHOWN_MS);
    await change(part, undoFirst);
    pressKey("Escape");
    const as_before = shown(textOf(await open(), which)) === suggested && rows().length === changed;
    return allTrue({ no_emoji, emoji, quiet, saved, back, as_before }, { rows: rows() });
  });

  await findSteps(run, id, part);

  await run("photo_gone", async () => {
    const photo = spotsOf("photo:")[0]!;
    const place = photo.dataset.place;
    click(photo);
    await candidates();
    const { photos } = await open();
    const wanted = tiles().find((tile) => !isUsed(tile) && !(tile.dataset.photo! in photos))!.dataset.photo!;
    await act({ op: "lose_photo", photo: wanted });
    click(tiles().find((tile) => tile.dataset.photo === wanted)!);
    await until("why it failed", () => said() !== "", SHOWN_MS);
    const stays = chosen() === place && (await open()).parts[part]!.photos.every((slot) => slot.photo !== wanted);
    // Looked for again, it is not offered any more.
    click($("book-photo-other"));
    await candidates();
    const line = all("#book-edit p").some((p) => p.textContent === t("books.photo.gone.one") && p.offsetParent !== null);
    const offered = tiles().some((tile) => tile.dataset.photo === wanted);
    pressKey("Escape");
    return allTrue({ stays, line, not_offered: !offered });
  });

  await run("cover_and_title", async () => {
    await turnTo(0);
    await drawn(id, 0);
    click(spot("title")!);
    click($("book-text-clear"));
    await until("the stand-in", () => text("book-title") === t("books.no_title"), SHOWN_MS);
    pressKey("Escape");
    await drawn(id, 0);
    click(spot("cover")!);
    await candidates();
    const [first] = tiles();
    const wanted = first!.dataset.photo!;
    await change(0, () => click(first!));
    const cover = (await open()).cover.photo === wanted && chosen() === "cover";
    click(spot("title")!);
    typeText(BOOK_TITLE);
    pressEnter(field());
    await until("the title", () => text("book-title") === BOOK_TITLE, SHOWN_MS);
    pressKey("Escape");
    await drawn(id, 0);
    return allTrue({ cover, stored: shown((await open()).title) === BOOK_TITLE });
  });

  let whole = { pages: 0, words: "" };
  await run("spread_left_out_and_back", async () => {
    whole = await pdfWords(tools);
    await turnTo(part);
    await drawn(id, part);
    const { pages } = (await open()).entry;
    click($("book-spread-out"));
    await until("the pale page", () => document.querySelector(".book-page.left-out") !== null, SHOWN_MS);
    const label = text("book-at") === t("books.page.left_out") && all(".book-spot").length === 0;
    const fewer = (await open()).entry.pages === pages - 2;
    const without = await pdfWords(tools);
    const printed = without.pages === whole.pages - 2 && !without.words.includes(CAPTION) && !without.words.includes(DAY_TEXT);
    const said = $("book-saved").childElementCount > 0;
    click($("book-spread-out"));
    await until("the page again", () => document.querySelector(".book-page.left-out") === null && all(".book-spot").length > 0, SHOWN_MS);
    // That PDF is not the one of this book any more.
    const outdated = said && $("book-saved").childElementCount === 0;
    const back = (await open()).entry.pages === pages && (await captionNow()) === CAPTION;
    return allTrue({ label, fewer, printed, outdated, back });
  });

  await run("pdf_has_the_changes", async () => {
    // The table goes for good: the book after the restart still knows that.
    const table = last - 1;
    await turnTo(table);
    await drawn(id, table);
    click($("book-spread-out"));
    await until("the pale page", () => document.querySelector(".book-page.left-out") !== null, SHOWN_MS);
    const { pages, words } = await pdfWords(tools);
    const suggested = book.photos[ofCaption.Caption]?.caption.suggested;
    return allTrue(
      {
        typed: [BOOK_TITLE, CAPTION, DAY_TEXT].every((one) => words.includes(one)),
        no_title_of_the_model: !words.includes(shown(book.title)),
        suggested: suggested === undefined || suggested === "" || !words.includes(suggested),
        table: whole.words.includes(way) && !words.includes(way),
        pages: pages === whole.pages - 2 && pages === (await open()).entry.pages,
      },
      { pages, whole: whole.pages },
    );
  });

  await run("locked_while_a_book_is_made", async () => {
    await act({ op: "hold", on: true });
    const other = await tools.order();
    await until("the other book", () => seen("book-progress") && view.shownId() === other, SHOWN_MS);
    await tools.openBook(id);
    await turnTo(part);
    await drawn(id, part);
    click(spot(caption)!);
    const locked = button("book-text-write").disabled && text("book-text-status") === t("books.write.making");
    // Everything else goes on.
    typeText(`${CAPTION} am See`);
    pressEnter(field());
    await untilCore("the text stored", async () => (await captionNow()) === `${CAPTION} am See`, SHOWN_MS);
    typeText(CAPTION);
    pressEnter(field());
    await untilCore("the text stored", async () => (await captionNow()) === CAPTION, SHOWN_MS);
    await openView("creative");
    click($("books-cancel"));
    await act({ op: "hold", on: false });
    await until("the end of the other book", () => !button("books-new").disabled, 60_000);
    await tools.openBook(id);
    await turnTo(part);
    await drawn(id, part);
    click(spot(caption)!);
    await until("the lock gone", () => !button("book-text-write").disabled, SHOWN_MS);
    pressKey("Escape");
    return allTrue({ locked });
  });

  await run("page_never_empty", async () => {
    pageWatch.disconnect();
    return empty === 0 || { empty };
  });

  const { words } = await pdfWords(tools);
  await act({ op: "keep", what: { id, caption, book: JSON.stringify(await open()), pdf: words } });
}

export async function restartSteps(tools: BookTools, kept: Kept): Promise<void> {
  const { run, layout } = tools;
  const { id, caption } = kept;
  const before = JSON.parse(kept.book) as OpenBook;
  const which = { Caption: caption.slice("caption:".length) };
  const part = before.parts.findIndex(({ spots }) => spots.some((one) => placeOf(one).key === caption));
  const look = async () => {
    await tools.openBook(id);
    await turnTo(part);
    await drawn(id, part);
    click(spot(caption)!);
  };

  await run("text_changed_survives_restart", async () => {
    await look();
    const field_has = field().value === CAPTION;
    const undo = rows().length === 1;
    const listed = text("book-title") === BOOK_TITLE;
    const same = JSON.stringify(await books.open(id)) === kept.book;
    pressKey("Escape");
    const { words } = await pdfWords(tools);
    layoutProblems().forEach((problem) => layout.add(problem));
    return allTrue({ field_has, undo, listed, same, pdf: words === kept.pdf });
  });

  await run("typed_text_stored_at_sign_out", async () => {
    const password = await tools.signUp();
    await look();
    const typed = "Beim Abmelden getippt";
    typeText(typed);
    // As a person does: straight from the field to "Konto" and "Abmelden".
    click($("rail-account"));
    click($("account-lock"));
    await until("the closed account", () => !$("account-gate").hidden, SHOWN_MS);
    const closed = await books.open(id).then(
      () => false,
      () => true,
    );
    typeInto($<HTMLInputElement>("account-password"), password);
    pressEnter($("account-password"));
    await until("signed in again", () => !seen("account-gate"), SHOWN_MS);
    await look();
    const stored = shown(textOf(await books.open(id), which)) === typed;
    return allTrue({ closed, stored, shown: field().value === typed });
  });

  await run("suggestion_back", async () => {
    undoFirst();
    await untilCore("the suggested text", async () => textOf(await books.open(id), which)?.edited === null, SHOWN_MS);
    await until("the field", () => field().value === before.photos[which.Caption]!.caption.suggested, SHOWN_MS);
    pressKey("Escape");
    return true;
  });

  const undo = async (at: number, line: string) => {
    const row = all("#book-changes li").find((one) => one.querySelector("span")!.textContent === line)!;
    await changeOf(id, at, () => click(row.querySelector("button")!));
  };

  await run("crop_back", async () => {
    const photo = Object.keys(before.photos).find((one) => before.photos[one]!.crop_edited)!;
    const place = { key: "", what: "photo", photo } as const;
    const { cover } = before;
    const on = before.parts.findIndex(({ spots }) => spots.some((one) => one.kind === "photo" && one.photo === photo));
    const where = on < 0 ? 0 : on;
    if (on < 0 && cover.photo !== photo) return "the photo that was moved is not seen";
    const key = on < 0 ? "cover" : `photo:${photo}`;
    await turnTo(where);
    await drawn(id, where);
    const line = t("books.change.crop", { what: placeName(before, on < 0 ? { ...place, what: "cover" } : place) });
    click(spot(key)!);
    const found = spot(key)!;
    // To be moved again as soon as it is back; meanwhile the user goes on to something else.
    await changeOf(id, where, () => {
      click(all("#book-changes li").find((one) => one.querySelector("span")!.textContent === line)!.querySelector("button")!);
      click($("book-photo-crop"));
      $("book-pdf").focus();
    });
    await until("the photo to move", () => found.classList.contains("moving"), SHOWN_MS);
    const stays = document.activeElement?.id === "book-pdf";
    click($("book-photo-crop"));
    pressKey("Escape");
    const now = (await books.open(id)).photos[photo]!;
    return allTrue({ stays, back: !now.crop_edited, differs: JSON.stringify(now.crop) !== JSON.stringify(before.photos[photo]!.crop), told: !rows().includes(line) });
  });

  await run("photos_back", async () => {
    const replaced = (book: OpenBook, at: number) => book.parts[at]!.photos.filter(({ photo, suggested }) => photo !== suggested);
    let count = 0;
    for (let i = 1; i < before.parts.length; i++) {
      await turnTo(i);
      for (let book = await books.open(id); replaced(book, i).length > 0; book = await books.open(id)) {
        await drawn(id, i);
        const { photo } = replaced(book, i)[0]!;
        await undo(i, t("books.change.replaced", { what: placeName(book, { key: "", what: "photo", photo }) }));
        // A swap has two of them, and one may take back both.
        if (++count > 10) return "it does not end";
      }
    }
    const now = await books.open(id);
    const all_back = now.parts.every((_, i) => replaced(now, i).length === 0);
    return allTrue({ some: count > 0, all_back }, { count });
  });

  await run("cover_back", async () => {
    const { photo, suggested } = before.cover;
    await turnTo(0);
    await drawn(id, 0);
    await undo(0, t("books.change.replaced", { what: t("books.place.cover") }));
    const { cover } = await books.open(id);
    return allTrue({ was_another: photo !== suggested, back: cover.photo === suggested && cover.suggested === suggested });
  });
}
