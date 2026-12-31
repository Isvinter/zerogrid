/** The row of a photo book, a photo calendar or a review in the list of "Kreativ", and its progress. */
import { closeMenu, openMenu, type BarAction } from "./action-bar";
import type { BookKind, RunningWork } from "./books-logic";
import type { Many, One } from "./creative-list";
import type { WorkEntry } from "./creative-work";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import { icon, ICONS } from "./icons";

/** Bar, words and "Abbrechen"; updated in place, so that the button keeps the focus. */
export class ProgressBox {
  readonly el = make("div", "book-progress");
  private readonly bar = make("progress");
  private readonly text = make("span");
  private readonly cancel: HTMLButtonElement;

  constructor(id: string, cancel: () => void) {
    this.bar.setAttribute("aria-label", t("books.progress"));
    this.cancel = button(id, t("books.cancel"));
    this.cancel.addEventListener("click", cancel);
    this.el.append(this.bar, this.text, this.cancel);
  }

  update({ done, total }: RunningWork, text: string, stopping: boolean): void {
    if (total > 0) {
      this.bar.max = total;
      this.bar.value = done;
    } else {
      this.bar.removeAttribute("value");
    }
    this.text.textContent = stopping ? t("books.stopping") : text;
    this.cancel.disabled = stopping;
  }
}

/** Makes `more` a "⋯" button; no `items`: it does nothing. */
export function menuOf(more: HTMLElement, items: () => BarAction[], label = t("action.more")): void {
  more.innerHTML = icon("more", 18);
  more.title = label;
  more.setAttribute("aria-label", label);
  more.addEventListener("click", () => {
    if (more.getAttribute("aria-expanded") === "true") {
      closeMenu(more);
      return;
    }
    const offered = items();
    if (offered.length > 0) openMenu(more, offered);
  });
}

export interface WorkRow {
  one: One;
  many: Many;
  entry: WorkEntry;
  kind: BookKind;
  title: string;
  facts: string;
  /** The address of its cover; `null`: a sign in its place. */
  cover: string | null;
  /** Why it waits. */
  reason: string;
  /** Its progress, if it is the one being made. */
  progress: HTMLElement;
  open(): void;
  /** `plain`: without asking a model. */
  resume(plain: boolean): void;
  deletion: BarAction;
}

export function workRow({ one, many, entry, kind, title, facts, cover, reason, progress, open, resume, deletion }: WorkRow): HTMLLIElement {
  const item = make("li", "zg-list-row");
  item.dataset[one] = entry.id;
  item.dataset.kind = kind;
  // One that cannot be read cannot be opened.
  const closed = kind === "unreadable" || kind === "newer";
  const head = closed ? make("div", "zg-list-head book-row") : make("button", "zg-list-head book-row");
  if (head instanceof HTMLButtonElement) {
    head.type = "button";
    head.id = `${one}-row-${entry.id}`;
    head.addEventListener("click", open);
  }
  const picture = make("span", "book-cover");
  if (cover !== null && !closed) {
    const image = make("img");
    image.src = cover;
    image.alt = "";
    picture.append(image);
  } else {
    picture.innerHTML = ICONS.creative;
  }
  const text = make("span", "zg-list-text");
  text.append(make("span", "zg-list-title", title));
  text.append(make("span", "zg-list-facts", [t(`${many}.kind`), facts].filter((fact) => fact !== "").join(" · ")));
  head.append(picture, text);
  item.append(head);
  const body = (...content: HTMLElement[]) => {
    const box = make("div", "zg-list-body book-body");
    box.append(...content);
    item.append(box);
  };
  const act = (does: string, label: string, run: () => void) => {
    const action = button(`${one}-${does}-${entry.id}`, label);
    action.addEventListener("click", run);
    return action;
  };
  if (kind === "running") body(progress);
  if (kind === "halted") {
    const actions = make("div", "gear-actions");
    actions.append(act("resume", t("books.resume"), () => resume(false)));
    if (entry.stage === "model_gone") actions.append(act("plain", t("books.resume.plain"), () => resume(true)));
    body(make("p", "", reason), actions);
  }
  if (kind === "newer") {
    // It has no page with a "⋯" of its own.
    const more = button(`${one}-more-${entry.id}`, "");
    more.className = "icon";
    more.setAttribute("aria-haspopup", "menu");
    more.setAttribute("aria-expanded", "false");
    menuOf(more, () => [deletion]);
    head.append(more);
    body(make("p", "", t(`error.${one}_newer`)));
  }
  if (kind === "unreadable") {
    const remove = act("delete", t("books.delete"), deletion.run);
    remove.className = "danger";
    body(make("p", "", t(`${many}.unreadable`)), remove);
  }
  return item;
}
