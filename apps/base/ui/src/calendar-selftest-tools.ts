/** What the parts of the calendar self-test share: the calendar in sight, the mouse and the keys. See `calendar-selftest.ts`. */
import { invoke } from "@tauri-apps/api/core";
import { calendars, type MadeCalendar, type OpenCalendar } from "./api";
import { click, menuItem } from "./books-selftest";
import { calendarKind } from "./calendar-edit-logic";
import type { CalendarView } from "./calendar-view";
import { pressKey, until } from "./diagnostics";
import { $, all } from "./messages-selftest-tools";
import { PagesInSight, shown, SHOWN_MS, sightOf } from "./pages-selftest";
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

export { shown, SHOWN_MS };
export const MAKING_MS = 300_000;
/** Time enough for what must not happen. */
export const NO_MS = 700;

export const button = (id: string) => $<HTMLButtonElement>(id);
export const input = (id: string) => $<HTMLInputElement>(id);
/** Something the user can see has the focus. */
export const hasFocus = () => document.activeElement !== null && document.activeElement !== document.body && shown(document.activeElement);

export const { at, spots, chosen, tiles, said, isTold } = sightOf("calendar");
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

/** Moves the photo that is held by an arrow key, which is let go again. */
export function arrow(key: string): void {
  pressKey(key);
  document.activeElement!.dispatchEvent(new KeyboardEvent("keyup", { key, bubbles: true }));
}

/** What the page hears when the user goes to another window, as with Alt-Tab: whatever has the focus keeps it. */
export function leaveWindow(): void {
  for (const one of [document.activeElement, window]) one?.dispatchEvent(new FocusEvent("blur"));
}

/** And when the user comes back. */
export function returnToWindow(): void {
  for (const one of [window, document.activeElement]) one?.dispatchEvent(new FocusEvent("focus"));
}

/** Pulls `el` with the mouse in small steps. `leaves`: the window is left with the button held, so the page never hears of its release. */
export function drag(el: HTMLElement, dx: number, dy: number, leaves = false): void {
  const { left, top, width, height } = el.getBoundingClientRect();
  const [x, y] = [left + width / 2, top + height / 2];
  const send = (target: EventTarget, type: string, part: number, buttons: number) =>
    target.dispatchEvent(new MouseEvent(type, { clientX: x + dx * part, clientY: y + dy * part, button: 0, buttons, bubbles: true, cancelable: true }));
  send(document.elementFromPoint(x, y)!, "mousedown", 0, 1);
  for (let i = 1; i <= 8; i++) send(document, "mousemove", i / 8, 1);
  if (!leaves) return void send(document, "mouseup", 1, 0);
  leaveWindow();
  send(document, "mousemove", 2, 1);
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
export class InSight extends PagesInSight<MadeCalendar, OpenCalendar> {
  constructor(id: string) {
    super(id, "calendar", calendarKind, (one) => calendars.open(one));
  }
}
