/** The known persons at the top of "Personen", each with a face, a number and a menu; and the dialog that renames one. */
import { isCommandError, type Person } from "./api";
import { closeMenu, openMenu } from "./action-bar";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import { icon } from "./icons";
import { photosText } from "./folders-logic";
import { picture, say } from "./people-cards";
import { MOST_NAME_CHARS, nameProblem, peopleProblem } from "./people-logic";

export interface PersonListHost {
  /** Shows the photos of a person. */
  show(person: Person): void;
  rename(person: Person): void;
  /** Whether there are confirmed faces of them on photos that are not shown; does not take long. */
  hasAdded(person: Person): Promise<boolean>;
  /** Shows those. */
  added(person: Person): void;
  remove(person: Person): void;
}

interface Row {
  el: HTMLElement;
  person: Person;
  open: HTMLButtonElement;
  face: HTMLElement;
  name: HTMLElement;
  photos: HTMLElement;
  more: HTMLButtonElement;
  /** The menu is about to open. */
  opening: boolean;
}

export class PersonList {
  readonly el = make("ul", "people-persons");
  private readonly rows = new Map<string, Row>();

  constructor(private readonly host: PersonListHost) {
    this.el.setAttribute("aria-label", t("people.persons"));
  }

  /** Rows that are there stay, so that the focus and an open menu do. */
  draw(persons: readonly Person[]): void {
    const focused = document.activeElement;
    const there = new Set(persons.map(({ id }) => id));
    for (const [id, { el, more }] of this.rows) {
      if (there.has(id)) continue;
      closeMenu(more);
      el.remove();
      this.rows.delete(id);
    }
    let before = this.el.firstElementChild;
    for (const person of persons) {
      const row = this.rows.get(person.id) ?? this.newRow(person);
      this.fill(row, person);
      if (row.el === before) before = before.nextElementSibling;
      else this.el.insertBefore(row.el, before);
    }
    // Its row moved.
    if (focused instanceof HTMLElement && document.activeElement !== focused && this.el.contains(focused)) focused.focus({ preventScroll: true });
  }

  /** The focus on a person, if they are still there. */
  focus(id: string): boolean {
    const row = this.rows.get(id);
    row?.more.focus({ preventScroll: true });
    return row !== undefined;
  }

  private newRow(person: Person): Row {
    const open = button("", "");
    open.className = "people-person-open";
    const more = button("", "");
    more.className = "icon";
    more.innerHTML = icon("more", 18);
    more.setAttribute("aria-haspopup", "menu");
    more.setAttribute("aria-expanded", "false");
    for (const made of [open, more]) made.removeAttribute("id");
    const row: Row = {
      el: make("li", "people-person"), person, open, more, opening: false, face: make("span"), name: make("strong"), photos: make("span", "people-person-photos"),
    };
    row.el.dataset.person = person.id;
    open.append(row.face, row.name, row.photos);
    open.addEventListener("click", () => this.host.show(row.person));
    more.addEventListener("click", () => void this.openMenu(row));
    row.el.append(open, more);
    this.rows.set(person.id, row);
    this.drawFace(row, person);
    return row;
  }

  private async openMenu(row: Row): Promise<void> {
    const { more } = row;
    if (row.opening || more.getAttribute("aria-expanded") === "true") return;
    row.opening = true;
    const hasAdded = await this.host.hasAdded(row.person);
    row.opening = false;
    // They are gone, or the tab is.
    if (more.getClientRects().length === 0) return;
    openMenu(more, [
      { id: "rename", label: t("people.rename"), run: () => this.host.rename(row.person) },
      ...(hasAdded ? [{ id: "added", label: t("people.added"), run: () => this.host.added(row.person) }] : []),
      { id: "remove", label: t("people.remove"), danger: true, run: () => this.host.remove(row.person) },
    ], undefined, { id: "people-menu" });
  }

  private fill(row: Row, person: Person): void {
    if (row.person.face !== person.face) this.drawFace(row, person);
    row.person = person;
    say(row.name, person.name);
    // A long one is cut off.
    row.name.title = person.name;
    say(row.photos, photosText(person.photos));
    row.open.setAttribute("aria-label", t("people.person.show", { name: person.name, photos: photosText(person.photos) }));
    row.more.setAttribute("aria-label", t("people.person.more", { name: person.name }));
    row.more.title = t("people.person.more", { name: person.name });
  }

  private drawFace(row: Row, { face }: Person): void {
    const now = face === null ? make("span", "face-picture") : picture(face);
    row.face.replaceWith(now);
    row.face = now;
  }
}

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

export interface RenameHost {
  /** `false` if the user thought better of it. */
  rename(person: Person, name: string): Promise<boolean>;
  closed(person: Person): void;
  /** It failed after the dialog was closed. */
  showError(e: unknown): void;
}

/** Asks for another name of a person; it closes once that is stored. */
export class RenameDialog {
  private readonly dialog = $<HTMLDialogElement>("people-rename");
  private readonly input = $<HTMLInputElement>("people-rename-name");
  private readonly error = $("people-rename-error");
  private person: Person | null = null;
  private busy = false;
  /** Counts the accounts. */
  private account = 0;

  constructor(private readonly host: RenameHost) {
    // Somewhat more than fits, so that it can say why a name does not.
    this.input.maxLength = 2 * MOST_NAME_CHARS;
    $("people-rename-cancel").addEventListener("click", () => this.dialog.close());
    $("people-rename-go").addEventListener("click", () => void this.go());
    this.input.addEventListener("input", () => this.tell(""));
    this.input.addEventListener("keydown", (e) => {
      if (e.key !== "Enter" || e.isComposing) return;
      e.preventDefault();
      if (!e.repeat) void this.go();
    });
    this.dialog.addEventListener("close", () => {
      const { person } = this;
      this.person = null;
      this.input.value = "";
      $("people-rename-title").textContent = "";
      if (person !== null) host.closed(person);
    });
  }

  open(person: Person): void {
    this.person = person;
    $("people-rename-title").textContent = t("people.rename.title", { name: person.name });
    this.input.value = person.name;
    this.tell("");
    this.dialog.showModal();
    this.input.select();
  }

  /** Another account is open, or none: nothing of the last one stays. */
  reset(): void {
    this.account++;
    this.person = null;
    this.dialog.close();
  }

  private async go(): Promise<void> {
    const { person, account } = this;
    if (person === null || this.busy) return;
    const name = this.input.value.trim();
    const problem = nameProblem(name);
    if (problem !== null) {
      this.tell(t(problem));
      this.input.focus();
      return;
    }
    this.busy = true;
    try {
      const done = name === person.name || (await this.host.rename(person, name));
      if (done && this.person === person) this.dialog.close();
    } catch (e) {
      if (this.person === person) this.tell(peopleProblem(isCommandError(e) ? e.code : "", "error.unknown"));
      else if (account === this.account) this.host.showError(e);
    } finally {
      this.busy = false;
    }
  }

  private tell(problem: string): void {
    say(this.error, problem);
  }
}
