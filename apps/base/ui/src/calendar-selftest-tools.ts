/** What the parts of the calendar self-test share: the calendar in sight, the mouse and the keys. See `calendar-selftest.ts`. */
import { invoke } from "@tauri-apps/api/core";
import { calendars, type CalendarPage, type MadeCalendar, type OpenCalendar } from "./api";
import { click, menuItem } from "./books-selftest";
import { calendarKind } from "./calendar-edit-logic";
import type { CalendarView } from "./calendar-view";
import { pressKey, until, untilCore } from "./diagnostics";
import { $, all } from "./messages-selftest-tools";
import { placesOn } from "./page-edit-logic";
import type { Run } from "./photo-selftest-tools";

/** What has to be there after a restart. */
export interface Kept {
  id: string;
  /** The calendar before its last change, and after it. */
  before: string;
  after: string;
  /** The list of birthdays, the persons, and the tour with its photos. */
  days: string;
  read_only: string;
}

export interface CalendarSelftestSetup {
  folder: string;
  /** How many photos are in it. */
  photos: number;
  /** How many of all photos show Emma, and how many Oma. */
  with: [number, number];
  /** `null` after a restart, as is `kept` before it. */
  tour: { id: string; photos: [number, string][] } | null;
  pdf: string;
  /** The address of the played Ollama. */
  ollama: string;
  kept: { book: string; tour: string; page: Kept } | null;
}

export interface Pdf {
  pages: number;
  /** In millimetres. */
  size: [number, number] | null;
  words: string;
}

type Request =
  | { op: "remember" | "unchanged"; book: string }
  | { op: "folders" | "pdf" }
  | { op: "keep"; what: CalendarSelftestSetup["kept"] };

export const act = <T = null>(request: Request) => invoke<T>("selftest_calendar_do", { request });

/** What the steps have in common. */
export interface CalendarTools {
  run: Run;
  view: CalendarView;
  setup: CalendarSelftestSetup;
}

/** Drawing a sheet takes a second or two in a debug build. */
export const SHOWN_MS = 30_000;
export const MAKING_MS = 300_000;
/** Time enough for what must not happen. */
export const NO_MS = 700;

export const button = (id: string) => $<HTMLButtonElement>(id);
export const input = (id: string) => $<HTMLInputElement>(id);
export const shown = (el: Element | null) => (el?.getClientRects().length ?? 0) > 0;
export const said = () => $("calendar-said").textContent!;
/** What came of a change is told as an error. */
export const isTold = (words: string) => said().includes(words) && $("calendar-said").className === "book-said";
/** Something the user can see has the focus. */
export const hasFocus = () => document.activeElement !== null && document.activeElement !== document.body && shown(document.activeElement);

const image = () => document.querySelector<HTMLImageElement>("#calendar-stage .book-page > img");
/** The page whose picture is in sight. */
export const at = () => Number(image()?.dataset.part ?? -1);
/** The places in sight, all or of one kind. */
export const spots = (kind = "") => all("#calendar-stage .book-spot").filter((one) => one.dataset.place!.startsWith(kind));
export const chosen = () => document.querySelector<HTMLElement>('#calendar-stage .book-spot[aria-pressed="true"]')?.dataset.place ?? null;
export const tiles = (list: "kept" | "month" | "found") => all(`#calendar-photos-${list} button[data-photo]`).filter(shown);
/** Where the photo of a tile stands, as the tile says; empty: nowhere. */
export const markOn = (tile: HTMLElement) => tile.querySelector(".book-tile-used")!.textContent;
export const ticks = () => all("#calendar-entries input").filter(shown) as HTMLInputElement[];

/** Chooses in a list as a person does; the list of the system cannot be driven. */
export function choose(id: string, value: string): void {
  const select = $<HTMLSelectElement>(id);
  if (select.disabled || !shown(select)) throw new Error(`${id} cannot be used`);
  select.focus();
  select.value = value;
  if (select.value !== value) throw new Error(`${id} has no ${value}`);
  select.dispatchEvent(new Event("change", { bubbles: true }));
}

/** Presses Strg+Z on what has the focus; whether the page took it. */
export function ctrlZ(): boolean {
  const target = document.activeElement ?? document.body;
  return !target.dispatchEvent(new KeyboardEvent("keydown", { key: "z", ctrlKey: true, bubbles: true, cancelable: true }));
}

/** Goes to a button with the keyboard and presses it. */
export function enterOn(el: HTMLElement): void {
  el.focus();
  if (document.activeElement !== el) throw new Error("it takes no focus");
  pressKey("Enter");
}

/** Clicks twice at the same place, on whatever lies there each time. */
export function clickTwice(el: HTMLElement): void {
  el.scrollIntoView({ block: "nearest" });
  const { left, top, width, height } = el.getBoundingClientRect();
  const [clientX, clientY] = [left + width / 2, top + height / 2];
  for (const detail of [1, 2]) {
    const target = document.elementFromPoint(clientX, clientY)!;
    for (const type of ["mousedown", "mouseup", "click"]) {
      target.dispatchEvent(new MouseEvent(type, { clientX, clientY, detail, button: 0, buttons: type === "mousedown" ? 1 : 0, bubbles: true, cancelable: true }));
    }
  }
}

/** While `run` runs, `calls` answer in place of those of the core. */
export async function instead<C extends object, T>(core: C, calls: Partial<C>, run: () => Promise<T>): Promise<T> {
  const before = { ...core };
  Object.assign(core, calls);
  try {
    return await run();
  } finally {
    Object.assign(core, before);
  }
}

/** Presses "⋯" and something in its menu. */
export async function inMenu(action: string): Promise<void> {
  click($("calendar-more"));
  await until("the menu", () => menuItem(action) !== null);
  click(menuItem(action)!);
}

/** A finished calendar whose pages are in sight. */
export class InSight {
  constructor(readonly id: string) {}

  open(): Promise<OpenCalendar> {
    return calendars.open(this.id);
  }

  async made(): Promise<MadeCalendar> {
    return (await this.open()).made!;
  }

  async page(at_: number): Promise<CalendarPage> {
    return (await this.made()).pages[at_]!;
  }

  /** All of it, to be compared. */
  async state(): Promise<string> {
    return JSON.stringify(await this.made());
  }

  /** The page in sight is the one the core has, with its places. */
  async drawn(page: number = at()): Promise<void> {
    await untilCore(
      "the page as it is now",
      async () => {
        const made = await this.made();
        const keys = placesOn(calendarKind, made, page).map(({ key }) => key);
        const there = spots().map((one) => one.dataset.place!);
        const key = encodeURIComponent(made.pages[page]?.key ?? "none");
        return at() === page && image()!.src.includes(`k=${key}&`) && keys.join() === there.join();
      },
      SHOWN_MS,
    );
  }

  /** Leafs to a page with the arrows beside it. */
  async go(page: number): Promise<void> {
    if (chosen() !== null) pressKey("Escape");
    for (let now = at(); now !== page; now = at()) {
      const next = now < page ? now + 1 : now - 1;
      click($(now < page ? "calendar-next" : "calendar-prev"));
      await until("the next page", () => at() === next, SHOWN_MS);
    }
    await this.drawn(page);
  }

  /** Presses something that changes the calendar, and waits until the page in sight shows it. */
  async change(press: () => void): Promise<MadeCalendar> {
    const before = await this.state();
    press();
    await untilCore("the change", async () => (await this.state()) !== before, SHOWN_MS);
    await this.drawn();
    return this.made();
  }

  /** Takes so many changes back; whether the calendar is then as it was. */
  async back(state: string, steps: number): Promise<boolean> {
    for (let i = 0; i < steps; i++) await this.change(() => click($("calendar-undo")));
    return (await this.state()) === state;
  }

  /** Chooses the photo in a field with the mouse. */
  async choosePhoto(page: number, field: number): Promise<string> {
    const { photo } = (await this.page(page)).fields[field]!;
    const spot = spots(`photo:${photo}`)[0]!;
    if (chosen() !== spot.dataset.place) click(spot);
    await until("the chosen photo", () => chosen() === spot.dataset.place && shown($("calendar-photo-other")));
    return photo!;
  }

  /** Shows the photos to choose from. */
  async showPhotos(): Promise<void> {
    if ($("calendar-photo-other").getAttribute("aria-expanded") !== "true") click($("calendar-photo-other"));
    await until("photos to choose", () => tiles("kept").length > 0);
  }
}
