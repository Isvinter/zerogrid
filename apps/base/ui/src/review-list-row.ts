/**
 * The rows of the list of a review: a chapter, or another group of days, and its days.
 * A row stays the same element as long as it is there, and only what is another is
 * written: so an answer of the core takes neither the focus nor what is being typed.
 */
import type { DayPhoto, ReviewDay } from "./api";
import { button, make, textInput } from "./gear-form";
import { t } from "./i18n";
import { FOLD, GRIP, icon } from "./icons";
import type { Unfolded } from "./review-day-photos";
import { chapterOf, MOST_OF_KEYWORDS, MOST_OF_TITLE, photosLabel, placeRows, rowPhotos, type DayView, type GroupView } from "./review-list-logic";
import { DayPictures } from "./review-pictures";

/** What the user does with a row, by its key. */
export interface RowHost {
  fold(key: string): void;
  tick(key: string, on: boolean): void;
  menu(key: string, anchor: HTMLButtonElement): void;
  takeBack(key: string): void;
  /** The photos of a day unfold, or fold. */
  photos(key: string): void;
  /** `null`: they are folded. */
  unfolded(key: string): Unfolded | null;
  /** Shows one of them large. */
  large(key: string, photo: DayPhoto): void;
  /** Whether one of them may be in the book from now on. */
  take(key: string, photo: DayPhoto, on: boolean): void;
  rename(key: string): void;
  /** The title is as it is to be, or, with Escape, as it was. */
  renamed(key: string, text: string | null): void;
  /** The keywords of a chapter that are not stored yet. */
  typed(key: string): string | null;
  /** Something was typed as keywords. */
  keywords(key: string, text: string): void;
  /** They are as they are to be. */
  left(): void;
}

/** How a group is shown beside what is in it. */
export interface Shape {
  open: boolean;
  /** What stands in the field for its title; `null`: the title itself does. */
  renaming: string | null;
  /** The core did not take the title in the field, or the keywords. */
  refused: { title: boolean; keywords: boolean };
  /** The next chapter is on its way into this one: then the keywords are those of both. */
  joining: boolean;
}

const write = (el: HTMLElement, text: string): void => {
  if (el.textContent !== text) el.textContent = text;
};
const attribute = (el: HTMLElement, name: string, value: string): void => {
  if (el.getAttribute(name) !== value) el.setAttribute(name, value);
};

function part<T extends HTMLElement>(el: T, name: string): T {
  el.dataset.part = name;
  return el;
}

/** A part of a row; of a group none of its days. */
export function partOf(row: HTMLElement, name: string): HTMLElement | null {
  const own = [...row.querySelectorAll<HTMLElement>(`[data-part="${name}"]`)];
  return own.find((one) => one.closest("[data-key]") === row) ?? null;
}

/** The line of a row: of a group without what is in it. */
export const lineOf = (row: HTMLElement): HTMLElement => row.querySelector<HTMLElement>(":scope > .review-head") ?? row;

/** From where to where the line of a row goes: of a day without its pictures, which can be higher than the window. */
export function lineSpan(row: HTMLElement): { top: number; bottom: number } {
  const { top, bottom } = lineOf(row).getBoundingClientRect();
  const pictures = row.querySelector(":scope > .review-pictures");
  return { top, bottom: pictures?.getBoundingClientRect().top ?? bottom };
}

function plainButton(name: string, className = ""): HTMLButtonElement {
  const el = part(button("", "", ""), name);
  el.removeAttribute("id");
  el.className = className;
  return el;
}

function moreButton(open: (anchor: HTMLButtonElement) => void): HTMLButtonElement {
  const more = plainButton("more", "icon");
  more.innerHTML = icon("more", 18);
  more.setAttribute("aria-haspopup", "menu");
  more.setAttribute("aria-expanded", "false");
  more.addEventListener("click", () => open(more));
  return more;
}

function tickBox(tick: (on: boolean) => void): HTMLInputElement {
  const box = part(make("input"), "tick");
  box.type = "checkbox";
  box.addEventListener("change", () => tick(box.checked));
  return box;
}

/** Shows a tick, if there is one. */
function showTick(box: HTMLInputElement, on: boolean | null, label: string): void {
  box.hidden = on === null;
  if (box.checked !== (on === true)) box.checked = on === true;
  attribute(box, "aria-label", label);
}

export class DayRow {
  readonly el = make("li", "review-day");
  private readonly grip = part(make("span", "review-grip"), "grip");
  private readonly box: HTMLInputElement;
  private readonly when = make("span", "review-when");
  private readonly name = make("span", "review-name");
  private readonly values = make("span", "review-values");
  private readonly photos = plainButton("photos", "review-fold");
  private readonly count = make("span");
  private pictures: DayPictures | null = null;
  private readonly more: HTMLButtonElement;
  private readonly back = plainButton("back");

  constructor(
    private readonly key: string,
    private readonly host: RowHost,
  ) {
    this.el.dataset.key = key;
    this.grip.innerHTML = GRIP;
    this.grip.title = t("reviews.list.grip");
    this.box = tickBox((on) => host.tick(key, on));
    this.more = moreButton((anchor) => host.menu(key, anchor));
    this.back.textContent = t("reviews.list.take_back");
    this.back.addEventListener("click", () => host.takeBack(key));
    this.photos.innerHTML = FOLD;
    this.photos.append(this.count);
    this.photos.addEventListener("click", () => host.photos(key));
    const photos = make("span", "review-photos");
    photos.append(this.photos);
    const isLeftOut = key.startsWith("left ");
    this.grip.hidden = this.more.hidden = isLeftOut;
    this.back.hidden = !isLeftOut;
    this.el.append(this.grip, this.box, this.when, this.name, this.values, photos, isLeftOut ? this.back : this.more);
  }

  update({ day, lasts, ticked }: DayView, movable: boolean): void {
    const named = { day: day.when, name: day.name };
    showTick(this.box, ticked, t("reviews.list.tick.day", named));
    this.el.toggleAttribute("data-dimmed", ticked === false);
    this.grip.classList.toggle("off", !movable);
    write(this.when, day.when);
    write(this.name, lasts === "" ? day.name : `${day.name}, ${lasts}`);
    write(this.values, day.values);
    this.showPhotos(day);
    attribute(this.more, "aria-label", t("reviews.list.more", { title: `${day.when}, ${day.name}` }));
    attribute(this.back, "aria-label", t("reviews.list.take_back.named", named));
  }

  private showPhotos(day: ReviewDay): void {
    const unfolded = day.photos === 0 ? null : this.host.unfolded(this.key);
    const label = photosLabel(day);
    write(this.count, rowPhotos(day));
    this.photos.hidden = day.photos === 0;
    attribute(this.photos, "aria-expanded", String(unfolded !== null));
    attribute(this.photos, "aria-label", label);
    if (unfolded === null) {
      this.pictures?.el.remove();
      this.pictures = null;
      return;
    }
    if (this.pictures === null) {
      this.pictures = new DayPictures({
        open: (photo) => this.host.large(this.key, photo),
        take: (photo, on) => this.host.take(this.key, photo, on),
      });
      this.el.append(this.pictures.el);
    }
    this.pictures.show(unfolded, day, label);
  }
}

export class GroupRow {
  readonly el = make("li", "zg-list-row review-group");
  private readonly fold = plainButton("fold", "review-fold");
  private readonly box: HTMLInputElement;
  /** Of a chapter a button that renames it. */
  private readonly title: HTMLElement;
  private readonly field = textInput("", "review-title-field");
  private readonly facts = make("span", "zg-list-facts");
  private readonly more: HTMLButtonElement;
  private readonly body = make("div", "review-body");
  private readonly note = make("p", "gear-note");
  private readonly words = part(textInput(""), "keywords");
  private readonly wordsLine = this.keywordsLine();
  private readonly list = make("ul", "review-days");
  private readonly days = new Map<string, DayRow>();
  private readonly isChapter: boolean;

  constructor(
    private readonly key: string,
    private readonly host: RowHost,
  ) {
    this.isChapter = chapterOf(key) !== null;
    this.el.dataset.key = key;
    if (this.isChapter) this.el.dataset.chapter = chapterOf(key)!;
    this.fold.innerHTML = FOLD;
    this.fold.addEventListener("click", () => host.fold(key));
    this.box = tickBox((on) => host.tick(key, on));
    this.title = this.isChapter ? plainButton("title") : make("span");
    this.title.className = "zg-list-title review-title";
    if (this.isChapter) {
      this.title.title = t("reviews.list.rename");
      this.title.addEventListener("click", () => host.rename(key));
    }
    this.more = moreButton((anchor) => host.menu(key, anchor));
    this.more.hidden = !this.isChapter;
    const text = make("div", "zg-list-text");
    text.append(this.title, this.field, this.facts);
    const head = make("div", "review-head");
    head.append(this.fold, this.box, text, this.more);
    this.body.append(this.note);
    if (this.isChapter) this.body.append(this.wordsLine);
    this.body.append(this.list);
    this.el.append(head, this.body);
    this.titleKeys();
  }

  /** `movable`: whether a day can go elsewhere. */
  update(view: GroupView, { open, renaming, refused, joining }: Shape, movable: (day: string) => boolean): void {
    this.el.toggleAttribute("data-dimmed", view.ticked === false);
    write(this.title, view.title);
    write(this.facts, view.facts);
    const label = this.isChapter ? t("reviews.list.tick", { title: view.title }) : t("reviews.list.tick.between");
    showTick(this.box, view.ticked, label);
    attribute(this.fold, "aria-label", t("reviews.list.fold", { title: view.title }));
    attribute(this.fold, "aria-expanded", String(open));
    attribute(this.more, "aria-label", t("reviews.list.more", { title: view.title }));
    this.showField(renaming);
    this.mark(this.field, refused.title);
    this.mark(this.words, refused.keywords);
    write(this.note, view.note);
    this.note.hidden = view.note === "";
    this.wordsLine.hidden = view.keywords === null;
    // What is being typed is newer than the list. Without that the field is as the list, also
    // while it has the focus: joining chapters gives it the words of both.
    const words = (this.isChapter ? this.host.typed(this.key) : null) ?? view.keywords ?? "";
    if (this.words.value !== words) this.words.value = words;
    this.words.inert = joining;
    this.body.hidden = !open;
    // What is closed is drawn when it is opened: it takes time.
    if (open) this.showDays(view.days, movable);
  }

  /** The element of a day, or of the group itself. */
  row(key: string): HTMLElement | null {
    return key === this.key ? this.el : (this.days.get(key)?.el ?? null);
  }

  /** What stands in the field for the title; `null`: nobody renames it. */
  typedTitle(): string | null {
    return this.field.hidden ? null : this.field.value;
  }

  focusField(): void {
    this.field.focus({ preventScroll: true });
    this.field.select();
  }

  private showDays(views: readonly DayView[], movable: (day: string) => boolean): void {
    const there = new Set(views.map(({ key }) => key));
    for (const key of this.days.keys()) if (!there.has(key)) this.days.delete(key);
    const rows = views.map((view) => {
      const row = this.days.get(view.key) ?? new DayRow(view.key, this.host);
      this.days.set(view.key, row);
      row.update(view, movable(view.key));
      return row.el;
    });
    placeRows(this.list, rows, document.activeElement);
  }

  private keywordsLine(): HTMLElement {
    const line = make("label", "review-keywords");
    this.words.maxLength = MOST_OF_KEYWORDS;
    this.words.placeholder = t("reviews.list.keywords.hint");
    this.words.spellcheck = true;
    this.words.addEventListener("input", () => this.host.keywords(this.key, this.words.value));
    this.words.addEventListener("blur", () => this.host.left());
    this.words.addEventListener("keydown", (e) => {
      if (e.key === "Enter" && !e.isComposing && !e.repeat) this.host.left();
    });
    line.append(make("span", "gear-field-label", t("reviews.list.keywords")), this.words);
    return line;
  }

  private showField(renaming: string | null): void {
    if (this.field.hidden === (renaming === null)) return;
    if (renaming !== null) this.field.value = renaming;
    this.field.hidden = renaming === null;
    this.title.hidden = renaming !== null;
  }

  private mark(field: HTMLInputElement, refused: boolean): void {
    if (refused) attribute(field, "aria-invalid", "true");
    else field.removeAttribute("aria-invalid");
  }

  private titleKeys(): void {
    const { field, key, host } = this;
    field.hidden = true;
    field.maxLength = MOST_OF_TITLE;
    field.placeholder = t("reviews.list.title.hint");
    field.dataset.part = "field";
    field.setAttribute("aria-label", t("reviews.new.title"));
    field.addEventListener("blur", () => host.renamed(key, field.value));
    field.addEventListener("keydown", (e) => {
      if (e.isComposing || e.repeat) return;
      if (e.key !== "Enter" && e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      host.renamed(key, e.key === "Enter" ? field.value : null);
    });
  }
}
