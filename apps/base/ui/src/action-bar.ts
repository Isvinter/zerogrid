/**
 * "Erst auswählen, dann handeln": the bar at the foot of the sidebar that shows
 * the actions of the selected row of a list, its "⋯" menu, and the row itself.
 * The lists decide what a row offers; this only draws it and runs the choice.
 */
import { icon } from "./icons";
import { t } from "./i18n";

export interface BarAction {
  id: string;
  label: string;
  run: () => void;
  /** Why the action cannot be used now, shown as its `title`; set: greyed out. */
  disabled?: string;
  danger?: boolean;
  /** A sign (an SVG of `icons.ts`) before the label; only in a menu. */
  icon?: string;
}

export interface BarContent {
  /** The list the bar belongs to; `hide(owner)` of another list leaves it alone. */
  owner: string;
  /** The selected row of that list. */
  key: string;
  title: string;
  note?: string;
  error?: string;
  /** Output of a failed run, folded away. */
  log?: string;
  primary?: BarAction;
  actions: BarAction[];
  menu: BarAction[];
}

/** What a button shows; the same shape keeps the buttons that are under the pointer. */
const shape = (actions: BarAction[]) =>
  JSON.stringify(actions.map((a) => [a.id, a.label, a.disabled ?? null, a.danger === true]));

// --- the menu ------------------------------------------------------------------

interface OpenMenu {
  element: HTMLElement;
  anchor: HTMLElement;
  items: BarAction[];
  /** Where the focus goes when it leaves the menu and the anchor is gone. */
  fallback?: () => HTMLElement | null;
  /** The menu begins where the anchor begins, instead of ending where it ends. */
  fromStart: boolean;
  /** The menu stands at this place of the window; the anchor only holds the focus. */
  point?: { x: number; y: number };
  /** The menu stands centred below all of these, which belong to the anchor. */
  around?: HTMLElement[];
  /** Where the anchor was when the menu was placed. */
  at?: { top: number; left: number };
}

/** One menu at a time. */
let menu: OpenMenu | null = null;

/** Puts the menu above its anchor (the bar is at the foot of the window), else below. */
function placeMenu(open: OpenMenu): void {
  const anchor = open.anchor.getBoundingClientRect();
  const box = open.element.getBoundingClientRect();
  if (open.point) {
    const { x, y } = open.point;
    open.at = { top: anchor.top, left: anchor.left };
    // Beside the pointer; where there is no room, on its other side.
    const beside = (at: number, size: number, room: number) => Math.max(4, at + size + 4 <= room ? at : at - size);
    open.element.style.left = `${beside(x, box.width, innerWidth)}px`;
    open.element.style.top = `${beside(y, box.height, innerHeight)}px`;
    return;
  }
  open.at = { top: anchor.top, left: anchor.left };
  if (open.around) {
    const boxes = open.around.map((one) => one.getBoundingClientRect());
    const below = Math.max(...boxes.map((one) => one.bottom)) + 6;
    const over = Math.min(...boxes.map((one) => one.top)) - 6 - box.height;
    const within = (at: number, size: number, room: number) => Math.max(4, Math.min(at, room - size - 4));
    open.element.style.top = `${within(below + box.height + 4 <= innerHeight ? below : over, box.height, innerHeight)}px`;
    open.element.style.left = `${within(anchor.left + anchor.width / 2 - box.width / 2, box.width, innerWidth)}px`;
    return;
  }
  const above = anchor.top - box.height - 4;
  // A long one may have room on neither side: then it covers the anchor rather than leave the window.
  const below = Math.max(4, Math.min(anchor.bottom + 4, innerHeight - box.height - 4));
  open.element.style.top = `${above >= 0 ? above : below}px`;
  const left = open.fromStart ? anchor.left : anchor.right - box.width;
  open.element.style.left = `${Math.max(4, Math.min(left, innerWidth - box.width - 4))}px`;
}

/** Whether `el` is in the page and drawn (not in a hidden part of it). */
export const visible = (el: HTMLElement | null): el is HTMLElement => el !== null && el.isConnected && el.getClientRects().length > 0;

/** The entries of the menu that can be chosen now. */
const entries = (open: OpenMenu) => [...open.element.querySelectorAll<HTMLButtonElement>(".zg-menu-item:not(:disabled)")];

/** The focus back on the anchor, or where `fallback` says if the anchor is gone. */
function giveBack(open: OpenMenu): void {
  const target = visible(open.anchor) ? open.anchor : (open.fallback?.() ?? null);
  if (visible(target)) target.focus({ preventScroll: true });
}

/** Runs entry `index` of the open menu `open`; the focus goes back first, where the entry may move it on. */
function choose(open: OpenMenu, index: number): void {
  // The newest `run` of this entry: the list may have been drawn again meanwhile.
  const run = open.items[index]?.run;
  closeMenu();
  giveBack(open);
  run?.();
}

/** The arrows, Home and End move among the entries that can be chosen; Enter and Space choose. */
function menuKey(open: OpenMenu, e: KeyboardEvent): void {
  const list = entries(open);
  const at = list.indexOf(document.activeElement as HTMLButtonElement);
  let next: number;
  if (e.key === "ArrowDown") next = at < 0 ? 0 : (at + 1) % list.length;
  else if (e.key === "ArrowUp") next = at < 0 ? list.length - 1 : (at - 1 + list.length) % list.length;
  else if (e.key === "Home") next = 0;
  else if (e.key === "End") next = list.length - 1;
  else if (e.key === "Enter" || e.key === " ") {
    // Not left to the button: that would run the entry a second time.
    e.preventDefault();
    if (at >= 0) choose(open, Number(list[at].dataset.index));
    return;
  } else if (e.key === "Tab") {
    // The menu sits at the end of the page: closing gives the focus back to the anchor,
    // and Tab goes on from there, as if the menu were there.
    closeMenu();
    return;
  } else return;
  e.preventDefault();
  list[next]?.focus({ preventScroll: true });
  // A long menu scrolls in itself.
  list[next]?.scrollIntoView({ block: "nearest" });
}

/**
 * Opens a menu of `items` at `anchor` with the focus on its first entry that
 * can be chosen; it closes on a click beside it, `Escape`, `Tab`, a choice, a
 * scroll of what holds the anchor or a resized window. `fallback` takes the
 * focus when the menu closes and the anchor has gone meanwhile. `look.id` is
 * the id of the menu, `look.fromStart` aligns it with the left edge of the anchor,
 * `look.point` puts it at a place of the window (then a click on the anchor closes it too),
 * `look.around` centred below these parts of the anchor. `look.head` stands above the entries.
 */
export function openMenu(
  anchor: HTMLElement,
  items: BarAction[],
  fallback?: () => HTMLElement | null,
  look: {
    id?: string;
    fromStart?: boolean;
    point?: { x: number; y: number };
    around?: HTMLElement[];
    head?: HTMLElement;
  } = {},
): void {
  closeMenu();
  const element = document.createElement("div");
  element.className = "zg-menu";
  if (look.id !== undefined) element.id = look.id;
  element.setAttribute("role", "menu");
  const { fromStart = false, point, around, head } = look;
  const open: OpenMenu = { element, anchor, items, fallback, fromStart, point, around };
  if (head) element.append(head);
  items.forEach((item, index) => {
    const button = document.createElement("button");
    button.type = "button";
    button.className = item.danger ? "zg-menu-item danger" : "zg-menu-item";
    button.setAttribute("role", "menuitem");
    // Only the entry with the focus is reached by Tab; the arrows lead to the others.
    button.tabIndex = -1;
    button.dataset.action = item.id;
    button.dataset.index = String(index);
    if (item.icon !== undefined) button.innerHTML = item.icon;
    button.append(item.label);
    button.disabled = item.disabled !== undefined;
    if (item.disabled !== undefined) button.title = item.disabled;
    button.addEventListener("click", () => choose(open, index));
    element.append(button);
  });
  element.addEventListener("keydown", (e) => menuKey(open, e));
  document.body.append(element);
  if (!open.point) anchor.setAttribute("aria-expanded", "true");
  menu = open;
  placeMenu(open);
  entries(open)[0]?.focus({ preventScroll: true });
}

/** Whether the open menu was opened at `anchor`. */
export const menuAt = (anchor: HTMLElement): boolean => menu?.anchor === anchor;

/** The anchor of the open menu moved, or the menu has another size: it is placed again. */
export function placeMenuAgain(anchor: HTMLElement): void {
  if (menu?.anchor === anchor) placeMenu(menu);
}

/**
 * Closes the open menu; with `anchor` only the one opened there. A menu that
 * had the focus gives it back, so that it is not lost with the menu.
 */
export function closeMenu(anchor?: HTMLElement): void {
  if (!menu || (anchor !== undefined && menu.anchor !== anchor)) return;
  const open = menu;
  const focused = open.element.contains(document.activeElement);
  menu = null;
  open.element.remove();
  if (!open.point) open.anchor.setAttribute("aria-expanded", "false");
  if (focused) giveBack(open);
}

document.addEventListener(
  "mousedown",
  (e) => {
    const target = e.target as Node;
    // The anchor toggles the menu itself, unless the menu stands at a place of its own.
    if (menu && !menu.element.contains(target) && (menu.point || !menu.anchor.contains(target))) closeMenu();
  },
  true,
);
// Before anything else hears it: one `Escape` closes one thing, and an open menu is on top.
document.addEventListener(
  "keydown",
  (e) => {
    if (e.key !== "Escape" || !menu) return;
    e.preventDefault();
    e.stopPropagation();
    const open = menu;
    closeMenu();
    giveBack(open);
  },
  true,
);
// The menu is placed once and does not follow its anchor: a scroll that moves the anchor
// (not the bar, which stays at the foot of the sidebar) closes it.
document.addEventListener(
  "scroll",
  () => {
    if (!menu?.at) return;
    const now = menu.anchor.getBoundingClientRect();
    if (Math.abs(now.top - menu.at.top) > 1 || Math.abs(now.left - menu.at.left) > 1) closeMenu();
  },
  true,
);
window.addEventListener("resize", () => closeMenu());

// --- the bar -------------------------------------------------------------------

export class ActionBar {
  private content: BarContent | null = null;
  private readonly title: HTMLElement;
  private readonly note: HTMLElement;
  private readonly error: HTMLElement;
  private readonly log: HTMLDetailsElement;
  private readonly logText: HTMLElement;
  private readonly buttons: HTMLElement;
  private readonly more: HTMLButtonElement;

  /**
   * `dismiss(owner)`: `Escape` takes back the selection of that list.
   * `listOf(owner)`: the list the focus goes to when the bar goes away with it.
   */
  constructor(
    private readonly element: HTMLElement,
    dismiss: (owner: string) => void,
    private readonly listOf: (owner: string) => HTMLElement | null,
  ) {
    element.classList.add("zg-action-bar");
    element.hidden = true;
    const part = <K extends keyof HTMLElementTagNameMap>(tag: K, className: string) => {
      const el = document.createElement(tag);
      el.className = className;
      return el;
    };
    this.title = part("div", "zg-action-bar-title");
    this.note = part("p", "zg-action-bar-note");
    this.error = part("p", "zg-action-bar-error");
    this.log = part("details", "zg-action-bar-log");
    const summary = document.createElement("summary");
    summary.textContent = t("maps.build.log");
    this.logText = document.createElement("pre");
    this.log.append(summary, this.logText);
    this.buttons = part("div", "zg-action-bar-buttons");
    this.more = part("button", "zg-action-more");
    this.more.id = "action-more";
    this.more.type = "button";
    this.more.innerHTML = icon("more", 18);
    this.more.title = t("action.more");
    this.more.setAttribute("aria-label", t("action.more"));
    this.more.setAttribute("aria-haspopup", "menu");
    this.more.setAttribute("aria-expanded", "false");
    this.more.addEventListener("click", () => {
      if (menu?.anchor === this.more) closeMenu();
      else if (this.content) {
        const { owner, key } = this.content;
        openMenu(this.more, this.content.menu, () => rowToFocus(this.listOf(owner), key));
      }
    });
    element.replaceChildren(this.title, this.note, this.error, this.log, this.buttons);

    document.addEventListener("keydown", (e) => {
      // An open menu took it already (see above).
      if (e.key !== "Escape" || e.defaultPrevented) return;
      // `Escape` in a field belongs to the field (a search, a name being typed).
      if ((e.target as HTMLElement | null)?.closest?.("input, select, textarea")) return;
      if (this.content) dismiss(this.content.owner);
    });
  }

  /**
   * Shows `content`. For the same row the buttons stay where they are as long
   * as they look the same, and an open menu stays open while its entries do;
   * only what they run is replaced.
   */
  show(content: BarContent): void {
    const previous = this.content;
    const sameRow = previous !== null && previous.owner === content.owner && previous.key === content.key;
    const buttons = (c: BarContent) => shape(c.primary ? [c.primary, ...c.actions] : c.actions) + (c.menu.length > 0);
    if (menu?.anchor === this.more) {
      if (sameRow && shape(menu.items) === shape(content.menu)) menu.items = content.menu;
      else closeMenu();
    }
    this.content = content;
    this.title.textContent = content.title;
    this.title.title = content.title;
    this.text(this.note, content.note);
    this.text(this.error, content.error);
    this.log.hidden = !content.log;
    this.logText.textContent = content.log ?? "";
    if (!sameRow || buttons(previous!) !== buttons(content)) this.drawButtons(content);
    this.element.hidden = false;
    if (menu) placeMenu(menu);
  }

  /** Hides the bar; with `owner` only if it shows a row of that list. */
  hide(owner?: string): void {
    if (owner !== undefined && this.content?.owner !== owner) return;
    if (menu?.anchor === this.more) closeMenu();
    const focused = this.element.contains(document.activeElement);
    const list = this.content ? this.listOf(this.content.owner) : null;
    const key = this.content?.key;
    this.content = null;
    this.element.hidden = true;
    // The bar went with the focus in it (after "Löschen", or `Escape` on "⋯"): the list takes it.
    const row = focused ? rowToFocus(list, key) : null;
    if (visible(row)) row.focus({ preventScroll: true });
  }

  shown(): { owner: string; key: string } | null {
    return this.content ? { owner: this.content.owner, key: this.content.key } : null;
  }

  private text(element: HTMLElement, value: string | undefined): void {
    element.textContent = value ?? "";
    element.hidden = !value;
  }

  private drawButtons(content: BarContent): void {
    // Drawn again under the focus: the button it was on keeps it.
    const active = document.activeElement as HTMLElement | null;
    const focused = active && this.buttons.contains(active) ? (active === this.more ? "" : (active.dataset.action ?? null)) : null;
    const button = (action: BarAction, primary: boolean) => {
      const el = document.createElement("button");
      el.type = "button";
      el.className = primary ? "primary" : action.danger ? "danger" : "";
      el.dataset.action = action.id;
      el.textContent = action.label;
      el.disabled = action.disabled !== undefined;
      if (action.disabled !== undefined) el.title = action.disabled;
      // The newest `run` of the action with this id: the row may have been drawn again.
      el.addEventListener("click", () => {
        const c = this.content;
        const current = c && [c.primary, ...c.actions].find((a) => a?.id === action.id);
        current?.run();
      });
      return el;
    };
    this.buttons.replaceChildren(
      ...(content.primary ? [button(content.primary, true)] : []),
      ...content.actions.map((action) => button(action, false)),
      ...(content.menu.length > 0 ? [this.more] : []),
    );
    if (focused === null) return;
    const again = focused === "" ? this.more : this.buttons.querySelector<HTMLElement>(`[data-action="${focused}"]`);
    const target = visible(again) ? again : rowToFocus(this.listOf(content.owner), content.key);
    if (visible(target)) target.focus({ preventScroll: true });
  }
}

// --- a row of a list -----------------------------------------------------------

/**
 * What of `list` takes the focus: the row of `key` if it is listed, else the
 * selected one, else the first; without rows the list itself.
 */
export function rowToFocus(list: HTMLElement | null, key?: string): HTMLElement | null {
  if (!list) return null;
  const rows = [...list.querySelectorAll<HTMLElement>(".zg-list-row")];
  return rows.find((row) => row.dataset.id === key) ?? rows.find((row) => row.hasAttribute("data-selected")) ?? rows[0] ?? list;
}

/** Puts `items` into `list`; the focus on a row (or the list) stays there, on the row of the same key if it is still listed. */
export function fillList(list: HTMLElement, items: HTMLElement[]): void {
  const active = document.activeElement;
  const focused =
    active === list ? "" : active instanceof HTMLElement && active.parentElement === list ? (active.dataset.id ?? "") : null;
  list.replaceChildren(...items);
  if (focused === null || list.contains(document.activeElement)) return;
  rowToFocus(list, focused)?.focus({ preventScroll: true });
}

export interface ListRow {
  key: string;
  title: string;
  facts: string;
  mark?: string;
  /** The mark in the colour of danger, as "Fehler". */
  markDanger?: boolean;
  /** A sign drawn as it is in place of `mark`, as that of the sync state; with a sign, `mark` is ignored. */
  sign?: HTMLElement;
  /** Something in front of the text that is no button, as the tick of the tour list. */
  lead?: HTMLElement;
  dimmed?: boolean;
  selected: boolean;
  /** Shown also without selection: progress and "Abbrechen" of something under way. */
  progress?: HTMLElement[];
  /** A click on the row (not on a button in it). */
  onClick: () => void;
}

/** A row of a list in which a click selects (`.zg-list-row`); no buttons but those of `progress`. */
export function listRow(row: ListRow): HTMLLIElement {
  const item = document.createElement("li");
  item.className = "zg-list-row";
  item.dataset.id = row.key;
  item.setAttribute("role", "option");
  item.tabIndex = 0;
  setSelected(item, row.selected);
  if (row.dimmed) item.dataset.dimmed = "";
  const head = document.createElement("div");
  head.className = "zg-list-head";
  const text = document.createElement("span");
  text.className = "zg-list-text";
  const title = document.createElement("span");
  title.className = "zg-list-title";
  title.textContent = row.title;
  const facts = document.createElement("span");
  facts.className = "zg-list-facts";
  facts.textContent = row.facts;
  text.append(title, facts);
  if (row.lead) head.append(row.lead);
  head.append(text);
  if (row.sign) head.append(row.sign);
  else if (row.mark) {
    const mark = document.createElement("span");
    mark.className = row.markDanger ? "zg-list-mark danger" : "zg-list-mark";
    mark.textContent = row.mark;
    head.append(mark);
  }
  item.append(head);
  if (row.progress && row.progress.length > 0) {
    const box = document.createElement("div");
    box.className = "zg-list-progress";
    box.append(...row.progress);
    item.append(box);
  }
  item.addEventListener("click", (e) => {
    if ((e.target as HTMLElement).closest("button")) return;
    row.onClick();
  });
  item.addEventListener("keydown", (e) => {
    if (e.target !== item || (e.key !== "Enter" && e.key !== " ")) return;
    e.preventDefault();
    row.onClick();
  });
  return item;
}

/** Marks the row `item` as selected or not, without drawing it again. */
export function setSelected(item: HTMLElement, selected: boolean): void {
  item.toggleAttribute("data-selected", selected);
  item.setAttribute("aria-selected", String(selected));
}
