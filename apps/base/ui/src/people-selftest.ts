/**
 * The self-test of the persons (`OUTDOOR_SELFTEST_PEOPLE=1`): a folder and a
 * tour with drawn photos, on which coloured fields are the faces, and a finder
 * in place of the model, see `people_selftest.rs`. Every click lands on
 * whatever lies on top at that place, every key on what has the focus; what is
 * seen is compared with the core. The dialog for files and the questions of the
 * system are answered here.
 *
 * With `OUTDOOR_SELFTEST_PEOPLE_PART=restart` it looks at the same persons
 * after another start of the program, and forgets them.
 */
import { invoke } from "@tauri-apps/api/core";
import { api, books, faces, library, people, photoFolders, photoSearch, type FaceOnPhoto, type LibraryHit, type PeopleOverview } from "./api";
import { click, menuItem, seen } from "./books-selftest";
import { errorCode, layoutProblems, openSection, openTour, openView, pressKey, sleep, text, until, untilCore } from "./diagnostics";
import type { FoldersPage } from "./folders-view";
import { t } from "./i18n";
import type { LibraryView } from "./library-view";
import { $, all, typeInto } from "./messages-selftest-tools";
import type { PeopleSettings } from "./people-settings";
import type { ToursPanel } from "./tours";
import { allTrue, field as wordsInTour, isSeen, large, same, type Run } from "./photo-selftest-tools";

interface MadePhoto {
  number: number;
  path: string | null;
  /** From left to right, `area` as in `FaceOnPhoto`. */
  faces: { who: number; which: number; area: [number, number, number, number] }[];
}

export interface PeopleSelftestSetup {
  folder: string;
  /** It is in no folder of Base. */
  outside: MadePhoto;
  photos: MadePhoto[];
  /** `null` after a restart, as is `kept` before it. */
  tour: { id: string; name: string; photos: [number, string][] } | null;
  ollama: string;
  kept: Kept | null;
}

/** What has to be there after a restart. */
interface Kept {
  persons: [string, number][];
  ignored: number;
  questions: string[];
  added: number;
  photos: [number, SaidOf[]][];
}

type SaidOf = [name: string | null, standing: string | null, ignored: boolean];

type Request =
  | { op: "search"; left: number | null }
  | { op: "searched" | "unchanged" }
  | { op: "away" | "back"; number: number }
  | { op: "forgotten"; names: string[] }
  | { op: "keep"; what: Kept };

/** What the test needs of the page. */
export interface PeoplePages {
  folders: FoldersPage;
  library: LibraryView;
  settings: PeopleSettings;
  tours: ToursPanel;
}

const act = <T = null>(request: Request) => invoke<T>("selftest_people_do", { request });

const UNCHANGED = "photos_unchanged";
const LONG_MS = 60_000;
/** After an answer the next card takes none for a moment, and neither does a field that has just opened. */
const QUIET_MS = 350;
/** Time enough for what must not happen. */
const NO_MS = 700;
/** So often a key that is held down is told again, for a second: longer than the next card takes no answer. */
const [REPEATS, REPEAT_MS] = [30, 33];
/** Who is drawn, as in `people_selftest.rs`. */
const [EMMA, OMA, STRANGER, OPA] = [0, 1, 2, 3];
/** Photos: one that only looks like Emma, one turned by its EXIF data with somebody unknown and Emma, and the one of the tour with her. */
const [ALIKE, TURNED, OF_TOUR, TWO] = [5, 26, 6, 2];
/** Those nobody can be sure of. */
const UNSURE = [22, 23, 24, 25];
/** What Emma, the one like her, Oma, and the stranger are on. */
const SIZES = [8, 4, 3];

const cards = (kind: "group" | "question") => all(`#people-${kind}s .people-card`).filter((card) => card.getClientRects().length > 0);
const within = <T extends HTMLElement = HTMLElement>(el: HTMLElement, selector: string): T => {
  const found = el.querySelector<T>(selector);
  if (found === null) throw new Error(`no ${selector}`);
  return found;
};
const lineOf = (card: HTMLElement) => within(card, ".people-card-line").textContent;
const nameIn = (el: HTMLElement) => within<HTMLInputElement>(el, ".name-field input");
const listIn = (el: HTMLElement) => within(el, ".name-field-list");
const shown = (el: Element | null) => (el?.getClientRects().length ?? 0) > 0;
const told = () => $("people-told").firstElementChild!.textContent;
const idIn = (tile: HTMLElement) => tile.querySelector("img")?.getAttribute("src")?.match(/[0-9a-f]{8}-[0-9a-f-]{27}/)?.[0] ?? "";
const personRows = () => all("[data-person]");
const rowOf = (id: string) => document.querySelector<HTMLElement>(`[data-person="${id}"]`)!;
const field = () => $("photo-face-field");
const large_ = () => document.querySelector<HTMLElement>(".library-photo")!;

/** Presses a key and holds it down: whatever has the focus meanwhile hears of it again and again. */
async function hold(key: string): Promise<void> {
  pressKey(key);
  for (let i = 0; i < REPEATS; i++) {
    await sleep(REPEAT_MS);
    const target = (document.activeElement as HTMLElement | null) ?? document.body;
    const taken = !target.dispatchEvent(new KeyboardEvent("keydown", { key, repeat: true, bubbles: true, cancelable: true }));
    if (!taken && target instanceof HTMLButtonElement) target.click();
  }
  document.activeElement?.dispatchEvent(new KeyboardEvent("keyup", { key, bubbles: true }));
}

export async function peopleSelfTest(pages: PeoplePages, setup: PeopleSelftestSetup): Promise<void> {
  const report: Record<string, unknown> = {};
  const layout = new Set<string>();
  let failed = false;
  const run: Run = async (name, check) => {
    // Each step begins where the one before ended; whether Base changed a photo is asked in any case.
    if (failed && name !== UNCHANGED) {
      report[name] = "skipped";
      return;
    }
    try {
      report[name] = await check();
    } catch (e) {
      // Of others only the code, as they can name files.
      report[name] = e instanceof Error ? e.message : errorCode(e);
    }
    failed ||= report[name] !== true;
    layoutProblems().forEach((problem) => layout.add(`${name}: ${problem}`));
  };
  try {
    // Before anything is asked: only the played one is known.
    const { address, problem } = await books.models();
    if (address !== setup.ollama || problem !== null) throw new Error("the played Ollama does not answer");
    if (setup.kept === null) await firstSteps(run, pages, setup, setup.tour!);
    else await restartSteps(run, pages, setup, setup.kept);
    report.layout = layout.size === 0 || [...layout];
    report.ok = Object.values(report).every((value) => value === true);
  } catch (e) {
    report.ok = false;
    report.error = e instanceof Error ? e.message : errorCode(e);
  }
  await api.probeReport(report);
}

/** The photos by their numbers, as the core knows them. */
class Photos {
  private readonly hits = new Map<number, LibraryHit>();

  constructor(private readonly setup: PeopleSelftestSetup) {}

  async read(): Promise<number> {
    const { months } = await library.find({ text: "", shows: null, source: "all", years: null, month: null, person: null });
    for (const hit of months.flatMap(({ photos }) => photos)) {
      const { path } = await library.photo(hit);
      const number = hit.tour ? this.setup.tour?.photos.find(([, id]) => id === hit.id)?.[0] : this.setup.photos.find((photo) => photo.path === path)?.number;
      if (number !== undefined) this.hits.set(number, hit);
    }
    return this.hits.size;
  }

  hit(number: number): LibraryHit {
    return this.hits.get(number)!;
  }

  /** It was deleted. */
  forget(number: number): void {
    this.hits.delete(number);
  }

  numberOf(id: string): number {
    return [...this.hits].find(([, hit]) => hit.id === id)?.[0] ?? -1;
  }

  numbers(): number[] {
    return [...this.hits.keys()].sort((a, b) => a - b);
  }

  made(number: number): MadePhoto {
    return this.setup.photos.find((photo) => photo.number === number)!;
  }

  /** The faces on a photo, from left to right. */
  on(number: number): Promise<FaceOnPhoto[]> {
    return people.onPhoto(this.hit(number));
  }

  /** The one drawn face of `who` on it. */
  async face(number: number, who: number): Promise<FaceOnPhoto> {
    return (await this.on(number))[this.made(number).faces.findIndex((face) => face.who === who)]!;
  }

  /** On how many photos it is clear that they are on, as it was drawn. */
  clear(who: number): number[] {
    return this.numbers().filter((number) => this.made(number).faces.some((face) => face.who === who && face.which < 7));
  }

  /** Who is said to be on each photo, so that it can be compared. */
  async said(): Promise<Kept["photos"]> {
    const said: Kept["photos"] = [];
    for (const number of this.numbers()) {
      const on = await this.on(number);
      said.push([number, on.map(({ person, standing, ignored }): SaidOf => [person?.name ?? null, standing, ignored])]);
    }
    return said;
  }
}

const personNow = async (name: string) => (await people.overview()).persons.find((person) => person.name === name);
const personsOf = ({ persons }: PeopleOverview) => persons.map(({ name, photos }): [string, number] => [name, photos]).sort(([a], [b]) => (a < b ? -1 : 1));

async function toPeople(): Promise<void> {
  await openView("photos");
  if ($("library-tab-people").getAttribute("aria-selected") !== "true") click($("library-tab-people"));
  await until("the persons", () => seen("people-pane"));
}

async function toAll(): Promise<void> {
  await openView("photos");
  if ($("library-tab-all").getAttribute("aria-selected") !== "true") click($("library-tab-all"));
  await until("all photos", () => seen("library-scroll"));
}

/** Whether nobody said anything of the face on this photo that Base has to ask about. */
const isOpen = ({ photos }: Kept, number: number) => photos.some(([one, faces]) => one === number && faces.some(([, standing]) => standing === "unsure"));

/** Waits until the core and the page both have so many questions. */
async function questionsAre(n: number): Promise<HTMLElement[]> {
  await untilCore(`${n} questions`, async () => (await people.overview()).questions.length === n);
  await until(`${n} cards`, () => cards("question").length === n);
  await until("the first question to be seen", () => n === 0 || within(cards("question")[0]!, '[data-act="yes"]').getAttribute("aria-disabled") === "false");
  await sleep(QUIET_MS);
  return cards("question");
}

/** Whether the frames in `layer` are around the faces as they were drawn, on the picture as it is seen. */
async function framed(layer: string, image: () => HTMLImageElement | null, made: MadePhoto): Promise<true | object> {
  const frames = () => all(`${layer} .photo-face`).filter(shown);
  await until("the frames", () => frames().length === made.faces.length && (image()?.naturalWidth ?? 0) > 0);
  const off = () => {
    const [box, { naturalWidth, naturalHeight }] = [image()!.getBoundingClientRect(), image()!];
    const scale = Math.min(box.width / naturalWidth, box.height / naturalHeight);
    const [width, height] = [naturalWidth * scale, naturalHeight * scale];
    const [left, top] = [box.left + (box.width - width) / 2, box.top + (box.height - height) / 2];
    const places = frames().map((frame) => frame.getBoundingClientRect()).sort((a, b) => a.left - b.left);
    return made.faces.map(({ area: [x, y, w, h] }, i) => {
      const at = places[i]!;
      const wanted = [left + x * width, top + y * height, left + (x + w) * width, top + (y + h) * height];
      return Math.max(...[at.left, at.top, at.right, at.bottom].map((side, j) => Math.abs(side - wanted[j]!)));
    });
  };
  // The full picture may still take the place of the small one.
  await until("the frames at rest", () => off().every((px) => px < 3)).catch(() => undefined);
  const found = off();
  return found.every((px) => px < 3) || { number: made.number, off: found.map(Math.round), natural: [image()!.naturalWidth, image()!.naturalHeight] };
}

const libraryImage = () => large_().querySelector<HTMLImageElement>(".library-photo-picture img");
const frameOf = (layer: string, face: FaceOnPhoto) => document.querySelector<HTMLElement>(`${layer} .photo-face[data-face="${face.face}"]`)!;
const LIBRARY_FACES = ".library-photo .photo-faces";
const TOUR_FACES = "#photo-viewer .photo-faces";

/** Opens the photo in large with a click on its tile. */
async function openLarge(id: string): Promise<void> {
  const tile = () => all("#library-scroll .library-tile").find((one) => one.querySelector("img")?.getAttribute("src")?.includes(id));
  await until("the photo in the grid", () => tile() !== undefined);
  click(tile()!);
  await until("the photo in large", () => shown(large_()) && libraryImage()?.getAttribute("src")?.includes(id) === true);
}

/** Opens the field of a face with a click on its frame. */
async function openField(layer: string, face: FaceOnPhoto): Promise<HTMLElement> {
  click(frameOf(layer, face));
  await until("the field of the face", () => shown(field()));
  await sleep(QUIET_MS);
  return field();
}

async function firstSteps(run: Run, { folders, library: view, settings, tours }: PeoplePages, setup: PeopleSelftestSetup, tour: NonNullable<PeopleSelftestSetup["tour"]>): Promise<void> {
  const photos = new Photos(setup);
  const count = setup.photos.length;
  const asked: string[] = [];
  let yes = true;
  view.people.autoConfirm = settings.autoConfirm = tours.autoConfirm = (question) => (asked.push(question), yes);

  await run("nothing_before_it_is_on", async () => {
    await openSection("folders");
    folders.autoFolder = () => setup.folder;
    click($("folders-add"));
    await untilCore("the photos", async () => {
      const [folder] = await photoFolders.list();
      return folder !== undefined && folder.reading === null && folder.read_at_ms !== null;
    }, LONG_MS);
    await toPeople();
    await until("the button to begin", () => seen("people-intro-act") && text("people-intro-act") === t("people.act.on"));
    const state = await faces.state();
    const why = seen("people-add-why") && text("people-add-why") === t("people.add.off") && $<HTMLButtonElement>("people-add-open").disabled;
    return allTrue({
      photos: (await photos.read()) === count,
      about: text("people-intro").includes(t("people.intro.about")),
      core: state.model === "ready" && !state.on && state.running === null,
      searched: (await act<number>({ op: "searched" })) === 0,
      nobody: same(await people.overview(), { persons: [], ignored: 0, groups: [], more_groups: 0, questions: [], more_questions: 0 }),
      why,
    });
  });

  await run("searched_stopped_and_went_on", async () => {
    await act({ op: "search", left: 5 });
    click($("people-intro-act"));
    await untilCore("five photos", async () => (await faces.state()).running?.done === 5);
    await until("how far it is", () => /: \d+ von \d+ Fotos$/.test($("people-run").querySelector("span")!.textContent!));
    const { running } = await faces.state();
    const during = running?.total === count && seen("people-run-act") && text("people-run-act") === t("people.act.stop") && $<HTMLInputElement>("people-on").checked;
    click($("people-run-act"));
    await until("the button to go on", () => text("people-run-act") === t("people.act.go_on"));
    const stopped = (await faces.state()).running === null && (await faces.state()).paused;
    await act({ op: "search", left: null });
    await sleep(QUIET_MS);
    click($("people-run-act"));
    await untilCore("the end of the search", async () => {
      const { running: now, open } = await faces.state();
      return now === null && open === SIZES.length;
    }, LONG_MS);
    await until("the groups", () => cards("group").length === SIZES.length, LONG_MS);
    await until("that nothing is left to do", () => $("people-run").textContent!.includes(t("people.run.idle")));
    const { groups, questions, persons } = await people.overview();
    const found: number[] = [];
    for (const number of photos.numbers()) if ((await photos.on(number)).length === photos.made(number).faces.length) found.push(number);
    return allTrue(
      { during, stopped, faces: found.length === count, groups: same(groups.map(({ size }) => size), SIZES), nobody: questions.length + persons.length === 0 },
      { running, groups: groups.map(({ size }) => size) },
    );
  });

  await run("group_named_without_one", async () => {
    const card = cards("group")[0]!;
    const alike = await photos.face(ALIKE, EMMA);
    await until("all faces to be seen", () => lineOf(card) === t("people.chosen.many", { n: 8 }));
    // All of them are there already.
    const no_more = !shown(within(card, '[data-act="all"]'));
    click(within(card, `.face-tile[data-face="${alike.face}"]`));
    const line = lineOf(card) === t("people.chosen.many", { n: 7 });
    // Nothing is no name.
    nameIn(card).focus();
    pressKey("Enter");
    const empty = within(card, ".zg-form-error").textContent === t("people.name.empty");
    typeInto(nameIn(card), "Emma");
    pressKey("Enter");
    await until("what was stored", () => told() === t("people.said.named.many", { name: "Emma", n: 7 }));
    await until("Emma among the persons", () => personRows().length === 1 && personRows()[0]!.textContent!.includes(t("folders.photos.many", { n: 7 })));
    // What follows from it: those nobody can be sure of are asked about, the one taken out is not.
    const questions = await questionsAre(UNSURE.length);
    const about = questions.map((one) => within(one, ".face-photo").dataset.face);
    const unsure = await Promise.all(UNSURE.map(async (number) => (await photos.face(number, EMMA)).face));
    const { person, said } = await photos.face(ALIKE, EMMA);
    const { groups } = await people.overview();
    return allTrue({
      no_more, line, empty,
      confirmed: (await Promise.all(photos.clear(EMMA).map((number) => photos.face(number, EMMA)))).every((face) => face.person?.name === "Emma" && face.standing === "confirmed"),
      not_her: person === null && said && !about.includes(alike.face),
      questions: same([...about].sort(), [...unsure].sort()),
      groups: same(groups.map(({ size }) => size), SIZES.slice(1)),
    }, { said, about: about.length });
  });

  await run("held_enter_names_one_group", async () => {
    await sleep(QUIET_MS);
    const [card, next] = cards("group") as [HTMLElement, HTMLElement];
    await until("all faces to be seen", () => lineOf(card) === t("people.chosen.many", { n: 4 }));
    typeInto(nameIn(card), "Oma");
    await hold("Enter");
    await until("what was stored", () => told() === t("people.said.named.many", { name: "Oma", n: 4 }));
    await sleep(NO_MS);
    const { persons, groups, ignored } = await people.overview();
    const quiet = within(next, ".zg-form-error").textContent === "" && next.contains(document.activeElement);
    return allTrue({ one: persons.length === 2 && same(groups.map(({ size }) => size), [3]) && ignored === 0, photos: (await personNow("Oma"))?.photos === photos.clear(OMA).length, quiet });
  });

  await run("not_important_and_shown_again", async () => {
    const ignore = async () => {
      await until("the group", () => cards("group").length === 1 && lineOf(cards("group")[0]!) === t("people.chosen.many", { n: 3 }));
      await sleep(QUIET_MS);
      click(within(cards("group")[0]!, '[data-act="ignore"]'));
      await until("no group", () => cards("group").length === 0 && text("people-ignored").startsWith(t("people.ignored.many", { n: 3 })));
    };
    await ignore();
    const once = told() === t("people.said.ignored.many", { n: 3 });
    // It cannot be taken back, so it is asked for.
    yes = false;
    click($("people-unignore"));
    await sleep(NO_MS);
    const still = (await people.overview()).ignored === 3;
    yes = true;
    click($("people-unignore"));
    await until("nobody that does not matter", () => !seen("people-ignored"));
    await ignore();
    const { ignored, groups } = await people.overview();
    const question = t("people.unignore.question.many", { n: 3 });
    return allTrue({ once, still, asked: same(asked, [question, question]), core: ignored === 3 && groups.length === 0, face: (await photos.face(13, STRANGER)).ignored });
  });

  await run("no_and_undo", async () => {
    const [card] = await questionsAre(4);
    const { face } = within(card!, ".face-photo").dataset;
    click(within(card!, '[data-act="no"]'));
    await until("what was stored", () => told() === t("people.said.no", { name: "Emma" }));
    const three = !(await questionsAre(3)).some((one) => within(one, ".face-photo").dataset.face === face);
    click($("people-undo"));
    await until("that it was taken back", () => told() === t("people.undone"));
    const back = (await questionsAre(4)).some((one) => within(one, ".face-photo").dataset.face === face);
    return allTrue({ three, back, no_more: !shown($("people-undo")) });
  });

  await run("held_enter_answers_one_question", async () => {
    const [card] = await questionsAre(4);
    const { face } = within(card!, ".face-photo").dataset;
    within(card!, '[data-act="yes"]').focus();
    await hold("Enter");
    await until("what was stored", () => told() === t("people.said.named.one", { name: "Emma", n: 1 }));
    await sleep(NO_MS);
    await questionsAre(3);
    const said = (await Promise.all(UNSURE.map((number) => photos.face(number, EMMA)))).filter((one) => one.said);
    const on_next = cards("question")[0]!.contains(document.activeElement);
    return allTrue({ one: said.length === 1 && said[0]!.face === face && said[0]!.standing === "confirmed", on_next, photos: (await personNow("Emma"))?.photos === 8 });
  });

  await run("photo_of_a_question_opened", async () => {
    const [card] = await questionsAre(3);
    const photo = within(card!, ".face-photo");
    photo.focus();
    pressKey("Enter");
    await until("the whole photo", () => shown(large_()) && (libraryImage()?.naturalWidth ?? 0) > 0);
    const held = !cards("question").some((one) => one.contains(document.activeElement));
    pressKey("Escape");
    await until("the card", () => !shown(large_()) && document.activeElement === photo);
    return held;
  });

  await run("somebody_else", async () => {
    const [card] = await questionsAre(3);
    const { face } = within(card!, ".face-photo").dataset;
    click(within(card!, '[data-act="other"]'));
    await until("the field", () => shown(nameIn(card!)));
    typeInto(nameIn(card!), "o");
    const suggested = shown(listIn(card!)) && same([...listIn(card!).children].map((one) => one.textContent), ["Oma"]);
    // The first one closes the list alone.
    pressKey("Escape");
    const list_only = !shown(listIn(card!)) && shown(nameIn(card!)) && nameIn(card!).value === "o";
    typeInto(nameIn(card!), "om");
    pressKey("ArrowDown");
    pressKey("Enter");
    await until("what was stored", () => told() === t("people.said.named.one", { name: "Oma", n: 1 }));
    await questionsAre(2);
    const now = (await Promise.all(UNSURE.map((number) => photos.face(number, EMMA)))).find((one) => one.face === face);
    return allTrue({ suggested, list_only, core: now?.person?.name === "Oma" && now.standing === "confirmed" });
  });

  await run("no_once_more", async () => {
    const [card] = await questionsAre(2);
    const { face } = within(card!, ".face-photo").dataset;
    click(within(card!, '[data-act="no"]'));
    await until("what was stored", () => told() === t("people.said.no", { name: "Emma" }));
    const [left] = await questionsAre(1);
    return within(left!, ".face-photo").dataset.face !== face;
  });

  await run("faces_framed_and_named_in_large", async () => {
    await toAll();
    await openLarge(photos.hit(TWO).id);
    await until("who is on it", () => same(all("#library-people .photo-people-name").map((name) => name.textContent), ["Emma", "Oma"]));
    const no_frames = all(`${LIBRARY_FACES} .photo-face`).length === 0;
    click($("library-faces"));
    const wide = await framed(LIBRARY_FACES, libraryImage, photos.made(TWO));
    pressKey("Escape");
    await until("the grid", () => !shown(large_()));
    // This one lies on its side in the file. The frames stay switched on.
    await openLarge(photos.hit(TURNED).id);
    const turned = await framed(LIBRARY_FACES, libraryImage, photos.made(TURNED));
    const [unknown] = await photos.on(TURNED);
    const said = frameOf(LIBRARY_FACES, unknown!).dataset.state === "unknown" && frameOf(LIBRARY_FACES, unknown!).getAttribute("aria-label") === t("people.face.unknown");
    const open = await openField(LIBRARY_FACES, unknown!);
    typeInto(nameIn(open), "E");
    await until("the names", () => shown(listIn(open)));
    // First the list, then the field, then the photo.
    pressKey("Escape");
    const list_only = !shown(listIn(open)) && shown(field());
    pressKey("Escape");
    const field_only = !shown(field()) && shown(large_()) && document.activeElement === frameOf(LIBRARY_FACES, unknown!);
    pressKey("Enter");
    await until("the field again", () => shown(field()));
    typeInto(nameIn(field()), "Tante");
    await hold("Enter");
    await until("her name", () => frameOf(LIBRARY_FACES, unknown!).dataset.state === "named" && !shown(field()));
    await until("both names", () => same(all("#library-people .photo-people-name").map((name) => name.textContent), ["Tante", "Emma"]));
    pressKey("Escape");
    await until("the grid", () => !shown(large_()));
    return allTrue({ no_frames, wide: wide === true, turned: turned === true, said, list_only, field_only, core: (await personNow("Tante"))?.photos === 1 }, { wide, turned });
  });

  await run("corrected_in_large_in_the_tour", async () => {
    await openView("tours");
    await openTour(tour.id);
    const { id } = photos.hit(OF_TOUR);
    const tile = () => document.querySelector<HTMLElement>(`#tab-photos button[data-id="${id}"]`);
    await until("the photo of the tour", () => shown(tile()));
    click(tile()!);
    await until("the photo in large", () => large(id));
    const right = await framed(TOUR_FACES, () => $<HTMLImageElement>("photo-image"), photos.made(OF_TOUR));
    const face = await photos.face(OF_TOUR, EMMA);
    const named = same(all("#photo-people .photo-people-name").map((name) => name.textContent), ["Emma"]);
    click(within(await openField(TOUR_FACES, face), '[data-says="no"]'));
    await until("that it is not her", () => frameOf(TOUR_FACES, face).dataset.state !== "named" && all("#photo-people .photo-people-name").length === 0);
    const not_her = (await photos.face(OF_TOUR, EMMA)).person === null;
    click(within(await openField(TOUR_FACES, face), '[data-says="undo"]'));
    // Base knows her by herself.
    await until("her name again", () => frameOf(TOUR_FACES, face).dataset.state === "named");
    const { person, standing } = await photos.face(OF_TOUR, EMMA);
    pressKey("Escape");
    await until("the tour", () => !seen("photo-viewer"));
    return allTrue({ right: right === true, named, not_her, by_itself: person?.name === "Emma" && standing === "sure" }, { right });
  });

  await run("person_added_and_taken_back", async () => {
    await toPeople();
    view.people.add.choose = async () => [setup.outside.path!];
    const dialog = $<HTMLDialogElement>("people-add");
    /** `which`: the face to choose, from the left. */
    const add = async (which: number) => {
      click($("people-add-open"));
      await until("the dialog", () => dialog.open);
      const name = nameIn($("people-add-name"));
      typeInto(name, "O");
      const listed = shown(listIn(dialog));
      pressKey("Escape");
      const list_only = !shown(listIn(dialog)) && dialog.open;
      typeInto(name, "Opa");
      click($("people-add-choose"));
      const faces_ = () => all(".people-add-photo[data-state='found'] .people-add-face");
      await until("both faces", () => faces_().length === 2);
      const asks = $<HTMLButtonElement>("people-add-go").disabled && text("people-add-line") === t("people.add.open.one", { n: 1 });
      // The core gives them from left to right here.
      click(faces_()[which]!);
      const chosen = same(faces_().map((face) => face.getAttribute("aria-pressed")), [0, 1].map((at) => String(at === which)));
      click($("people-add-go"));
      await until("what was stored", () => !dialog.open && told() === t("people.add.done.one", { n: 1, name: "Opa" }));
      return listed && list_only && asks && chosen;
    };
    const first = await add(1);
    await untilCore("the photos with him", async () => (await personNow("Opa"))?.photos === 2);
    click($("people-undo"));
    await until("that it was taken back", () => told() === t("people.undone"));
    const gone = (await personNow("Opa")) === undefined;
    const again = await add(1);
    await untilCore("the photos with him again", async () => (await personNow("Opa"))?.photos === 2);
    // By mistake the other face of the same photo too.
    const other = await add(0);
    const { id } = (await personNow("Opa"))!;
    return allTrue({ first, gone, again, other, two: (await people.added(id)).length === 2, sure: (await photos.face(27, OPA)).standing === "sure" });
  });

  await run("added_photo_taken_out", async () => {
    const { id } = (await personNow("Opa"))!;
    await until("Opa among the persons", () => rowOf(id) !== null);
    click(within(rowOf(id), ".icon"));
    await until("the menu", () => menuItem("added") !== null);
    click(menuItem("added")!);
    const buttons = () => all(".people-added-face button");
    await until("both faces", () => seen("people-added") && buttons().length === 2);
    // The last one kept comes first: that is the wrong one.
    click(buttons()[0]!);
    await until("one face", () => buttons().length === 1 && $("people-added-line").textContent === t("people.added.removed"));
    click($("people-added-close"));
    await until("the persons", () => !seen("people-added"));
    await untilCore("the photos with him", async () => (await personNow("Opa"))?.photos === 2);
    return allTrue({ one: (await people.added(id)).length === 1, sure: (await photos.face(27, OPA)).person?.name === "Opa" });
  });

  await run("renamed_and_merged", async () => {
    const rename = async (from: string, to: string) => {
      const { id } = (await personNow(from))!;
      click(within(rowOf(id), ".icon"));
      await until("the menu", () => menuItem("rename") !== null);
      click(menuItem("rename")!);
      await until("the dialog", () => seen("people-rename"));
      typeInto($<HTMLInputElement>("people-rename-name"), to);
      await hold("Enter");
      await until("another name", () => !seen("people-rename"));
    };
    asked.length = 0;
    await rename("Tante", "Omi");
    const renamed = told() === t("people.renamed", { name: "Tante", now: "Omi" }) && (await personNow("Omi"))?.photos === 1 && asked.length === 0;
    // However it is written.
    await rename("Omi", "oma");
    const merged = told() === t("people.merged", { name: "Omi", now: "oma" }) && same(asked, [t("people.rename.merge", { name: "Oma" })]);
    const names = personsOf(await people.overview()).map(([name]) => name.toLowerCase()).sort();
    const [first] = await photos.on(TURNED);
    return allTrue({ renamed, merged, names: same(names, ["emma", "oma", "opa"]), face: first!.person?.name.toLowerCase() === "oma" }, { names, asked: asked.length, told: told() });
  });

  /** On which photos somebody is said to be for sure, as the frames tell. */
  const photosWith = async (name: string) =>
    (await photos.said()).filter(([, faces]) => faces.some(([person, standing]) => person?.toLowerCase() === name && standing !== "unsure")).map(([number]) => number);
  const shownNow = () => all("#library-scroll .library-tile").map((tile) => photos.numberOf(idIn(tile))).sort((a, b) => a - b);
  const search = () => document.querySelector<HTMLInputElement>('#library .photo-search input[type="text"]')!;
  /** Looks in "Alle Fotos" until exactly those `wanted` are seen. */
  const find = async (words: string, wanted: number[]) => {
    typeInto(search(), words);
    await until(`photos ${wanted.join()} to be found`, () => same(shownNow(), wanted));
    return true;
  };

  await run("photos_of_a_person", async () => {
    await toPeople();
    const { id } = (await personNow("Emma"))!;
    const emma = await photosWith("emma");
    await until("Emma among the persons", () => rowOf(id) !== null);
    click(within(rowOf(id), ".people-person-open"));
    await until("her photos", () => seen("library-person") && same(shownNow(), emma));
    const chip = text("library-person").includes(t("library.person", { name: "Emma" })) && document.activeElement === $("library-person");
    // All that are clear, and none that still is a question.
    const { questions } = await people.overview();
    const open = UNSURE.filter((number) => !emma.includes(number));
    const right = photos.clear(EMMA).every((number) => emma.includes(number)) && !emma.includes(ALIKE) && questions.length === 1 && open.length === 3;
    click($("library-person"));
    await until("all photos", () => !seen("library-person") && shownNow().length === count);
    return allTrue({ chip, right }, { emma, questions: questions.length });
  });

  await run("found_by_name", async () => {
    const [emma, oma, opa] = [await photosWith("emma"), await photosWith("oma"), await photosWith("opa")];
    // Nobody has told yet what the photos show.
    const names = (await find("emma", emma)) && (await find("OMA", oma)) && (await find("emma oma", emma.filter((number) => oma.includes(number))));
    // She has another name by now.
    const gone = (await find("tante", [])) && (await find("omi", []));
    typeInto(search(), "");
    await until("the button", () => seen("library-labels-start"));
    click($("library-labels-start"));
    await untilCore("all labels", async () => {
      const { labelled, running } = await photoSearch.library();
      return labelled === count && running === null;
    }, LONG_MS);
    const words = (await find("emma wanderer", [2, 4])) && (await find("emma wald", emma.filter((number) => number >= 21))) && (await find("opa muschel", opa.filter((number) => number < 21)));
    typeInto(search(), "");
    await until("all photos", () => shownNow().length === count);
    return allTrue({ names, gone, words });
  });

  await run("found_by_name_in_the_tour", async () => {
    await openView("tours");
    await openTour(tour.id);
    const tiles = () => all("#tab-photos button[data-id]").filter(shown).map((tile) => photos.numberOf(tile.dataset.id!)).sort((a, b) => a - b);
    const of_tour = tour.photos.map(([number]) => number);
    await until("the search", () => isSeen("#photo-finder .photo-search") && same(tiles(), of_tour));
    const look = async (words: string, wanted: number[]) => {
      typeInto(wordsInTour(), words);
      await until(`photos ${wanted.join()} of the tour to be found`, () => same(tiles(), wanted));
    };
    await look("emma", [OF_TOUR]);
    await look("emma ufer", [OF_TOUR]);
    await look("opa", [7]);
    await look("oma", []);
    await look("", of_tour);
    return true;
  });

  await run("deleted_photo_of_the_tour_takes_its_faces", async () => {
    const seventh = photos.hit(7);
    const tile = () => document.querySelector<HTMLElement>(`#tab-photos button[data-id="${seventh.id}"]`);
    await until("the photo of the tour", () => shown(tile()));
    click(tile()!);
    await until("the photo in large", () => large(seventh.id));
    const face = await photos.face(7, OPA);
    await until("his frame", () => shown(frameOf(TOUR_FACES, face)));
    // Confirmed: only this keeps a face whose photo is not there any more.
    typeInto(nameIn(await openField(TOUR_FACES, face)), "Opa");
    await hold("Enter");
    await untilCore("that it is confirmed", async () => (await photos.face(7, OPA)).standing === "confirmed");
    const { id } = (await personNow("Opa"))!;
    const before = (await people.added(id)).length;
    click($("photo-delete"));
    await until("the photo gone", () => tile() === null);
    photos.forget(7);
    await toPeople();
    await untilCore("his face gone", async () => (await people.added(id)).length === 1 && (await personNow("Opa"))?.photos === 1);
    await until("one photo of him", () => rowOf(id).textContent!.includes(t("folders.photos.one", { n: 1 })));
    return before === 1;
  });

  await run(UNCHANGED, async () => {
    // What still followed from the last answer.
    await sleep(NO_MS);
    const overview = await people.overview();
    const { id } = (await personNow("Opa"))!;
    await act({
      op: "keep",
      what: {
        persons: personsOf(overview),
        ignored: overview.ignored,
        questions: overview.questions.map(({ face }) => face),
        added: (await people.added(id)).length,
        photos: await photos.said(),
      },
    });
    return true;
  });
}

async function restartSteps(run: Run, { library: view, settings }: PeoplePages, setup: PeopleSelftestSetup, kept: Kept): Promise<void> {
  const photos = new Photos(setup);
  const asked: string[] = [];
  let yes = false;
  view.people.autoConfirm = settings.autoConfirm = (question) => (asked.push(question), yes);

  await run("all_there_after_a_restart", async () => {
    await untilCore("who is who", async () => (await people.overview()).persons.length === kept.persons.length);
    await toPeople();
    await until("the persons", () => personRows().length === kept.persons.length);
    await questionsAre(kept.questions.length);
    await untilCore("the end of the search", async () => (await faces.state()).running === null);
    // The photos of the tour have no number here.
    await photos.read();
    const now = await photos.said();
    const overview = await people.overview();
    const { id } = (await personNow("Opa"))!;
    return allTrue({
      persons: same(personsOf(overview), kept.persons),
      ignored: overview.ignored === kept.ignored && text("people-ignored").startsWith(t("people.ignored.many", { n: kept.ignored })),
      questions: same(overview.questions.map(({ face }) => face), kept.questions),
      added: (await people.added(id)).length === kept.added,
      photos: now.length > 0 && same(now, kept.photos.filter(([number]) => photos.numbers().includes(number))),
      searched_nothing: (await act<number>({ op: "searched" })) === 0,
    });
  });

  await run("question_about_a_photo_that_is_gone", async () => {
    const [face] = kept.questions;
    const number = kept.photos.map(([one]) => one).find((one) => UNSURE.includes(one) && photos.numbers().includes(one) && isOpen(kept, one))!;
    const right = (await photos.face(number, EMMA)).face === face;
    const read = async () => {
      await openSection("folders");
      const [before] = await photoFolders.list();
      const button = () => document.getElementById(`folder-${before!.id}-read`);
      await until("the button to read", () => shown(button()));
      click(button()!);
      await untilCore("the end of the reading", async () => {
        const [now] = await photoFolders.list();
        return now!.reading === null && now!.read_at_ms !== before!.read_at_ms;
      }, LONG_MS);
      await toPeople();
    };
    const photo = () => within<HTMLButtonElement>(cards("question")[0]!, ".face-photo");
    await act({ op: "away", number });
    await read();
    await until("that there is nothing to open", () => cards("question").length === 1 && photo().disabled);
    const [card] = await questionsAre(1);
    // The small picture is still there, so it can be answered.
    const gone = photo().title === "" && photo().getAttribute("aria-label") === t("people.question", { name: "Emma" });
    const answerable = within(card!, '[data-act="yes"]').getAttribute("aria-disabled") === "false";
    await act({ op: "back", number });
    await read();
    await until("the photo again", () => cards("question").length === 1 && !photo().disabled && photo().title === t("people.photo"));
    return allTrue({ right, gone, answerable });
  });

  await run("forgotten_after_question", async () => {
    await openSection("people");
    click($("people-forget"));
    await until("the question", () => asked.length === 1);
    await sleep(NO_MS);
    const kept_all = (await people.overview()).persons.length === kept.persons.length;
    yes = true;
    click($("people-forget"));
    await until("the message", () => text("message").includes(t("people.forgotten")));
    const { persons, ignored, groups, questions } = await people.overview();
    const nobody = persons.length + ignored + groups.length + questions.length === 0;
    const off = !(await faces.state()).on;
    await act({ op: "forgotten", names: ["Emma", "Oma", "Opa", "oma", "Omi", "Tante"] });
    await toPeople();
    await until("the button to begin", () => seen("people-intro-act") && personRows().length === 0 && cards("group").length === 0);
    return allTrue({ kept_all, nobody, off, asked: asked.length === 2 && asked[0] === asked[1] });
  });

  await run("begins_anew", async () => {
    click($("people-intro-act"));
    await until("the groups", () => cards("group").length === SIZES.length, LONG_MS);
    // Also the "Nein" are forgotten.
    const { groups, persons } = await people.overview();
    return same(groups.map(({ size }) => size), SIZES) && persons.length === 0;
  });

  await run(UNCHANGED, async () => {
    await act({ op: "unchanged" });
    return true;
  });
}
