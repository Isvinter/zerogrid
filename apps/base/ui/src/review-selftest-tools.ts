/** What the parts of the review self-test share: the list in sight, its menus and the mouse that holds a day. See `review-selftest.ts`. */
import { invoke } from "@tauri-apps/api/core";
import { reviews, type OpenReview, type ReviewDay, type ReviewList } from "./api";
import { click, menuItem, seen } from "./books-selftest";
import { leaveWindow, MAKING_MS, shown, SHOWN_MS } from "./calendar-selftest-tools";
import { openView, text, until, untilCore } from "./diagnostics";
import { t } from "./i18n";
import { $, all } from "./messages-selftest-tools";
import { act as ollama, told, type Run } from "./photo-selftest-tools";
import { chapterKey, dayKey } from "./review-list-logic";
import { partOf } from "./review-list-row";
import { listFacts } from "./review-logic";
import type { ReviewView } from "./review-view";
import type { ToursPanel } from "./tours";

/** What has to be there after a restart. */
export interface Kept {
  /** The finished one, and a draft with its list. */
  made: string;
  draft: string;
  /** What the core told of them. */
  book: string;
  list: string;
  /** The tours with their photos, the persons and the folders. */
  read_only: string;
}

export interface ReviewSelftestSetup {
  /** "Berge" with photos of days outdoors, "Familie" with Emma and Oma. */
  folders: [string, string];
  /** How many photos are in them. */
  photos: number;
  /** How many photos show Emma, and how many Oma. */
  with: [number, number];
  /** Empty after a restart, and `kept` is `null` before it. */
  tours: { id: string; name: string; photos: number }[];
  year: number;
  /** A word for the keywords of a chapter, and what the played model writes then. */
  texts: [[string, string], [string, string]];
  pdf: string;
  /** The address of the played Ollama. */
  ollama: string;
  kept: Kept | null;
}

export interface Pdf {
  pages: number;
  /** In millimetres. */
  size: [number, number] | null;
  words: string;
}

type Request = { op: "remember" | "unchanged" | "folders" | "pdf" } | { op: "keep"; what: Kept };

export const act = <T = null>(request: Request) => invoke<T>("selftest_review_do", { request });

/** What the steps have in common. */
export interface ReviewTools {
  run: Run;
  view: ReviewView;
  tours: ToursPanel;
  setup: ReviewSelftestSetup;
  /** What was asked before something is deleted or a tour is changed, and the answer from now on. */
  questions: string[];
  answer(yes: boolean): void;
}

/**
 * Lets the played model wait as long as `check` takes, however fast Base is: a book that
 * is begun there stands still at its first question, see `atTheModel`.
 */
export async function modelHeld<T>(check: () => Promise<T>): Promise<T> {
  await ollama({ op: "hold_books", on: true });
  try {
    return await check();
  } finally {
    await ollama({ op: "hold_books", on: false });
  }
}

/** The book that is being made waits for the held model: it goes no further. */
export const atTheModel = () => untilCore("the question for the model", async () => (await told()).book_waits, MAKING_MS);

/**
 * Presses the corner button of a small picture, which comes into sight with the focus.
 * WebKit knows no `:focus` in a window that is not active, as with two tests at a time
 * or while somebody works in another one: there it is brought into sight by hand.
 */
export function pressCorner(picture: HTMLElement): void {
  const corner = picture.nextElementSibling as HTMLElement;
  picture.focus();
  if (!document.hasFocus()) corner.style.visibility = "visible";
  click(corner);
  corner.style.removeProperty("visibility");
}

// --- the list of "Kreativ" ------------------------------------------------------------

export const rows = () => all("#books-list > li");
export const rowOf = (id: string) => document.querySelector<HTMLElement>(`#books-list > li[data-review="${id}"]`);

/** Opens "Kreativ" and waits for the row of the review. */
export async function toRow(id: string): Promise<HTMLElement> {
  await openView("creative");
  await until("the row of the review", () => rowOf(id) !== null);
  return rowOf(id)!.querySelector<HTMLElement>(".zg-list-head")!;
}

/** What the message at the foot of the sidebar says. */
export const message = () => text("message");

// --- the list of a review ---------------------------------------------------------------

export const row = (key: string) => document.querySelector<HTMLElement>(`#review-list-body [data-key="${key}"]`);

/** While the list is put together anew, or its book begins, the rows take nothing. */
export const rests = () => document.querySelector<HTMLElement>("#review-list-body .review-chapters")!.inert;

/** A part of a row; of a chapter none of its days. */
export function part<T extends HTMLElement>(key: string, name: string): T {
  const there = row(key);
  const el = there && partOf(there, name);
  if (!el) throw new Error(`no ${name} in this row`);
  return el as T;
}

/** Where the focus is: the row and the part of it. */
export const focused = (): string => {
  const active = document.activeElement as HTMLElement | null;
  return `${active?.closest<HTMLElement>("[data-key]")?.dataset.key ?? ""} ${active?.dataset.part ?? ""}`.trim();
};

/** What was said of a change, and whether as an error. */
export const isSaid = (words: string, isError = true) => text("review-list-said") === words && ($("review-list-said").className === "book-said") === isError;

const words = (el: HTMLElement, name: string) => el.querySelector(`.review-${name}`)!.textContent!;
const isOpen = (key: string) => part(key, "fold").getAttribute("aria-expanded") === "true";
const ticked = (key: string) => part<HTMLInputElement>(key, "tick").checked;

/** The list as it is seen: each chapter, and the days of those that are open. */
function seenList(): string {
  const chapters = all("#review-list-body [data-chapter]").map((group) => {
    const key = group.dataset.key!;
    const days = [...group.querySelectorAll<HTMLElement>(".review-day")].map((day) => [
      day.dataset.key,
      ticked(day.dataset.key!),
      ...["when", "name", "values", "photos"].map((name) => words(day, name)),
    ]);
    return [key, part(key, "title").textContent, ticked(key), part<HTMLInputElement>(key, "keywords").value, isOpen(key) ? days : null];
  });
  const others = all("#review-list-body .review-group:not([data-chapter])").map((group) => {
    const key = group.dataset.key!;
    return [key, isOpen(key) ? [...group.querySelectorAll<HTMLElement>(".review-day")].map((day) => words(day, "when")) : null];
  });
  return JSON.stringify([chapters, others, text("review-list-count")]);
}

/** The same as the core has it. Which groups are open only the page knows. */
function storedList(list: ReviewList): string {
  const photos = ({ photos: all, photos_without: { length: out } }: ReviewDay) => {
    const one = all === 1 ? "one" : "many";
    if (out > 0) return t(`reviews.list.photos.some.${one}`, { n: all - out, all });
    return all === 0 ? "" : t(`reviews.list.photos.${one}`, { n: all });
  };
  const open = (key: string, days: unknown[]) => (row(key) !== null && isOpen(key) ? days : null);
  const chapters = list.chapters.map(({ id, title, ticked: on, keywords, days }) => {
    const rowsOf = days.map((day) => [dayKey(id, day.date), day.ticked, day.when, day.name, day.values, photos(day)]);
    return [chapterKey(id), title, on, keywords, open(chapterKey(id), rowsOf)];
  });
  const group = (key: string, days: ReviewDay[]) => (days.length === 0 ? [] : [[key, open(key, days.map(({ when }) => when))]]);
  const others = [...group("between", list.between?.recordings ?? []), ...group("loose", list.loose), ...group("left", list.left_out)];
  return JSON.stringify([chapters, others, listFacts(list)]);
}

/** Chooses in the menus of a row, one after the other, with the mouse. */
export async function inMenu(key: string, ...actions: string[]): Promise<void> {
  click(part(key, "more"));
  for (const action of actions) {
    await until("the menu", () => menuItem(action) !== null);
    click(menuItem(action)!);
  }
}

/** A review whose list is in sight. */
export class ListInSight {
  constructor(readonly id: string) {}

  open(): Promise<OpenReview> {
    return reviews.open(this.id);
  }

  async list(): Promise<ReviewList> {
    return (await this.open()).list!;
  }

  /** The list in sight is the one the core has, and can be changed. */
  async drawn(): Promise<ReviewList> {
    let list = await this.list();
    let [there, wanted] = ["", ""];
    const same = async () => {
      list = await this.list();
      [there, wanted] = [seenList(), storedList(list)];
      return there === wanted && !rests();
    };
    await untilCore("the list as the core has it", same).catch((e: unknown) => {
      // Invented, as all there is here.
      throw there === wanted ? e : new Error(`the page shows ${there}, the core has ${wanted}`);
    });
    return list;
  }

  /** Does something that changes the list, and waits until the page shows what the core has then. */
  async change(press: () => unknown): Promise<ReviewList> {
    const before = JSON.stringify(await this.list());
    await press();
    await untilCore("the change", async () => JSON.stringify(await this.list()) !== before);
    return this.drawn();
  }
}

/** Opens the list of a review with its row. */
export async function openList(view: ReviewView, id: string): Promise<ListInSight> {
  click(await toRow(id));
  await until("the list", () => view.shownId() === id && seen("review-list") && all("#review-list-body [data-chapter]").length > 0, SHOWN_MS);
  const there = new ListInSight(id);
  await there.drawn();
  return there;
}

// --- the mouse ---------------------------------------------------------------------------

const middle = (el: Element): [number, number] => {
  const { left, top, width, height } = el.getBoundingClientRect();
  return [left + width / 2, top + height / 2];
};

/** The mouse with its button held on the handle of a day. */
export class Held {
  private x: number;
  private y: number;

  constructor(key: string) {
    const grip = part(key, "grip");
    grip.scrollIntoView({ block: "nearest" });
    [this.x, this.y] = middle(grip);
    if (!grip.contains(document.elementFromPoint(this.x, this.y))) throw new Error("the handle is covered");
    this.send("pointerdown", 1);
  }

  private send(type: string, buttons: number): void {
    const target = document.elementFromPoint(this.x, this.y) ?? window;
    const init = { pointerId: 7, pointerType: "mouse", clientX: this.x, clientY: this.y, button: type === "pointermove" ? -1 : 0, buttons };
    target.dispatchEvent(new PointerEvent(type, { ...init, isPrimary: true, bubbles: true, cancelable: true }));
  }

  /** In small steps, as a hand does. */
  to(x: number, y: number): void {
    const [fromX, fromY] = [this.x, this.y];
    for (let i = 1; i <= 8; i++) {
      [this.x, this.y] = [fromX + ((x - fromX) * i) / 8, fromY + ((y - fromY) * i) / 8];
      this.send("pointermove", 1);
    }
  }

  over(el: Element): void {
    this.to(...middle(el));
  }

  release(): void {
    this.send("pointerup", 0);
  }

  /** Off to another window with the button held: the page never hears of its release. */
  leave(): void {
    leaveWindow();
  }
}

/** The chapter that would take the day, and whether one is on its way. */
export const target = () => document.querySelector<HTMLElement>("#review-list-body [data-drop]")?.dataset.chapter ?? null;
export const isDragging = () => shown(document.querySelector(".review-ghost")) && document.querySelector("[data-dragged]") !== null;
