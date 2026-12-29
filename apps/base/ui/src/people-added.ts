/**
 * "Hinzugefügte Fotos …": the confirmed faces of a person on photos that Base
 * shows nowhere: they came with "Person hinzufügen", or their photo is in no
 * folder any more. Only here one that is wrong can be taken out again.
 */
import { isCommandError, people, type Person } from "./api";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import { picture, pressOnce, say } from "./people-cards";
import { peopleProblem } from "./people-logic";

/** The menu of a person does not wait longer to know whether there are any. */
const MENU_MS = 300;

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

export interface AddedPhotosHost {
  /** Runs it after all that was said before; fails as it does. */
  store(run: () => Promise<void>): Promise<void>;
  closed(person: Person): void;
  showError(e: unknown): void;
}

export class AddedPhotos {
  private readonly dialog = $<HTMLDialogElement>("people-added");
  private readonly about = $("people-added-about");
  private readonly list = $("people-added-faces");
  private readonly line = $("people-added-line");
  private readonly error = $("people-added-error");
  private readonly done = $<HTMLButtonElement>("people-added-close");
  private readonly rows = new Map<string, { el: HTMLElement; out: HTMLButtonElement }>();
  private person: Person | null = null;
  /** `null`: not known yet. */
  private faces: string[] | null = null;
  /** Only the newest answer counts, and none after it was closed. */
  private asked = 0;
  private removing = false;
  /** Counts the accounts. */
  private account = 0;

  constructor(private readonly host: AddedPhotosHost) {
    this.done.addEventListener("click", () => this.dialog.close());
    this.dialog.addEventListener("close", () => {
      const { person } = this;
      this.clear();
      if (person !== null) host.closed(person);
    });
    pressOnce(this.dialog);
  }

  /** Whether there are any; also `true` if that is not known in time: the dialog tells it then. */
  any(person: Person): Promise<boolean> {
    const known = people.added(person.id).then((faces) => faces.length > 0, () => true);
    return Promise.race([known, new Promise<boolean>((resolve) => setTimeout(() => resolve(true), MENU_MS))]);
  }

  open(person: Person): void {
    this.clear();
    this.person = person;
    $("people-added-title").textContent = t("people.added.title", { name: person.name });
    this.dialog.showModal();
    this.done.focus();
    void this.ask();
  }

  /** Another account is open, or none: nothing of the last one stays. */
  reset(): void {
    this.account++;
    this.clear();
    this.dialog.close();
  }

  private clear(): void {
    this.asked++;
    this.person = this.faces = null;
    this.removing = false;
    $("people-added-title").textContent = this.line.textContent = "";
    say(this.error, "");
    this.draw();
  }

  private async ask(): Promise<void> {
    const { person } = this;
    if (person === null) return;
    const asked = ++this.asked;
    try {
      const faces = await people.added(person.id);
      if (asked !== this.asked) return;
      this.faces = faces;
    } catch (e) {
      if (asked !== this.asked) return;
      // The person went with the last face.
      if (codeOf(e) === "not_found") this.faces = [];
      else say(this.error, peopleProblem(codeOf(e), "error.unknown"));
    }
    this.draw();
  }

  private async remove(face: string): Promise<void> {
    const { person, account } = this;
    if (person === null || this.removing) return;
    this.removing = true;
    this.line.textContent = "";
    say(this.error, "");
    try {
      await this.host.store(() => people.undo(face));
    } catch (e) {
      if (person !== this.person) {
        // It was closed meanwhile.
        if (account === this.account) this.host.showError(e);
        return;
      }
      this.removing = false;
      say(this.error, t("people.said.failed", { problem: peopleProblem(codeOf(e), "error.unknown") }));
      // It may be gone already.
      void this.ask();
      return;
    }
    if (person !== this.person) return;
    this.removing = false;
    this.faces = this.faces?.filter((own) => own !== face) ?? null;
    this.line.textContent = t("people.added.removed");
    this.draw();
    void this.ask();
  }

  /** Rows that are there stay, so that the focus does. */
  private draw(): void {
    const faces = this.faces ?? [];
    say(this.about, this.faces === null ? "" : t(faces.length === 0 ? "people.added.none" : "people.added.about"));
    const focused = [...this.rows.values()].findIndex(({ out }) => out === document.activeElement);
    for (const [face, { el }] of this.rows) {
      if (faces.includes(face)) continue;
      el.remove();
      this.rows.delete(face);
    }
    faces.forEach((face, i) => {
      const { out } = this.rows.get(face) ?? this.newRow(face);
      out.setAttribute("aria-label", t("people.added.remove.which", { n: i + 1, all: faces.length }));
    });
    this.list.hidden = faces.length === 0;
    if (focused < 0 || !this.dialog.open || this.dialog.contains(document.activeElement)) return;
    // The next one has its place now.
    ([...this.rows.values()][Math.min(focused, this.rows.size - 1)]?.out ?? this.done).focus();
  }

  private newRow(face: string): { el: HTMLElement; out: HTMLButtonElement } {
    const out = button("", t("people.added.remove"));
    out.removeAttribute("id");
    // The second click of a double click would remove the next one.
    out.addEventListener("click", (e) => e.detail <= 1 && void this.remove(face));
    const row = { el: make("li", "people-added-face"), out };
    row.el.append(picture(face), out);
    this.list.append(row.el);
    this.rows.set(face, row);
    return row;
  }
}

const codeOf = (e: unknown): string => (isCommandError(e) ? e.code : "");
