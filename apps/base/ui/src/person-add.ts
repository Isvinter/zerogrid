/**
 * "Person hinzufügen": a name, and photos from anywhere on this computer. Base
 * looks for the faces on each; with several the user says which one is meant.
 * The photos are only read, and of the other faces nothing is kept.
 */
import { open } from "@tauri-apps/plugin-dialog";
import { isCommandError, people, type FacesState } from "./api";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import { PHOTO_ICONS, PHOTO_MISSING } from "./icons";
import { NameField } from "./name-field";
import { pressOnce, say } from "./people-cards";
import { countedLine, nameProblem, peopleProblem, personNamed, type Known } from "./people-logic";
import { AddDraft, MOST_PHOTOS, whyNot, type AddPhoto } from "./person-add-logic";
import { PHOTO_EXTENSIONS } from "./tours";

export interface PersonAddHost {
  persons(): readonly Known[];
  /** Stores the person, after all that was said before; fails as it does. `said`: what `added` tells of it. */
  store(run: () => Promise<void>, said: string): Promise<void>;
  /** It is done, and the dialog closed. */
  added(text: string): void;
  showError(e: unknown): void;
  /** The button had the focus and cannot be used any more. */
  focusLost(): void;
}

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

interface Row {
  el: HTMLElement;
  faces: HTMLElement;
  text: HTMLElement;
}

export class PersonAdd {
  private readonly opener = button("people-add-open", t("people.add"));
  private readonly why = make("p", "people-add-why");
  private readonly dialog = $<HTMLDialogElement>("people-add");
  private readonly known = $("people-add-known");
  private readonly chooser = $<HTMLButtonElement>("people-add-choose");
  private readonly list = $("people-add-photos");
  private readonly line = $("people-add-line");
  private readonly error = $("people-add-error");
  private readonly go = $<HTMLButtonElement>("people-add-go");
  private readonly name: NameField;
  private readonly rows = new Map<AddPhoto, Row>();
  private draft = new AddDraft();
  /** Counts how often it was opened or closed: what comes late for the last time is dropped. */
  private round = 0;
  /** Counts the accounts. */
  private account = 0;
  /** What was looked at the last time is forgotten: before that nothing new is looked at. */
  private ended: Promise<void> = Promise.resolve();
  /** The core may know what is on photos. */
  private looked = false;
  private choosing = false;
  private adding = false;
  /** More photos were chosen than go at once. */
  private tooMany = false;
  /** The files the user chooses; `null`: none. For the self-test it can be another one. */
  choose: () => Promise<string[] | null> = () => open({ multiple: true, filters: [{ name: t("dialog.images"), extensions: PHOTO_EXTENSIONS }] });

  constructor(
    actions: HTMLElement,
    private readonly host: PersonAddHost,
  ) {
    this.why.id = "people-add-why";
    this.opener.setAttribute("aria-describedby", this.why.id);
    this.opener.addEventListener("click", () => this.open());
    actions.append(this.opener, this.why);
    this.name = new NameField({
      persons: () => host.persons(),
      confirm: () => {
        this.render();
        // On to what is missing.
        (this.go.disabled ? this.chooser : this.go).focus();
      },
      changed: () => this.render(),
    });
    // "Hinzufügen" does it.
    this.name.go.hidden = true;
    $("people-add-name").append(this.name.el);
    this.list.setAttribute("aria-label", t("people.add.photos"));
    this.chooser.addEventListener("click", () => void this.pick());
    $("people-add-cancel").addEventListener("click", () => this.adding || this.dialog.close());
    this.go.addEventListener("click", () => void this.add());
    this.dialog.addEventListener("close", () => this.clear());
    // Held down, it closes only the list of names.
    this.dialog.addEventListener("keydown", (e) => e.key === "Escape" && e.repeat && e.preventDefault());
    // What is being stored cannot be cancelled any more.
    this.dialog.addEventListener("cancel", (e) => this.adding && e.preventDefault());
    pressOnce(this.dialog);
    this.draw(null);
  }

  /** What the search for faces is like: without it and its model nobody can be added. */
  draw(state: FacesState | null): void {
    const { can, why } = whyNot(state);
    const focused = document.activeElement === this.opener;
    this.opener.disabled = !can;
    say(this.why, why === null ? "" : t(why));
    if (focused && !can) this.host.focusLost();
  }

  /** Another account is open, or none: nothing of the last one stays. */
  reset(): void {
    this.account++;
    this.dialog.close();
    // "close" is told later.
    this.clear();
  }

  private open(): void {
    this.clear();
    this.dialog.showModal();
    this.name.focus();
  }

  private clear(): void {
    this.round++;
    // The faces are private: they stay nowhere for longer than they are needed.
    if (this.looked) this.ended = people.addEnd().catch(() => undefined);
    this.draft = new AddDraft();
    this.looked = this.choosing = this.adding = this.tooMany = false;
    this.name.value = "";
    say(this.error, "");
    this.render();
  }

  // --- photos -------------------------------------------------------------------

  private async pick(): Promise<void> {
    if (this.choosing || this.adding) return;
    this.choosing = true;
    const { round } = this;
    try {
      const paths = await this.choose();
      if (round !== this.round || paths === null) return;
      this.tooMany = !this.draft.add(paths);
      say(this.error, "");
      this.look();
    } catch (e) {
      if (round === this.round) this.fail(e);
    } finally {
      if (round === this.round) this.choosing = false;
    }
  }

  /** All together, as they share the model then; the core takes one after the other. */
  private look(): void {
    const { round, draft } = this;
    this.looked = true;
    for (const photo of draft.toLook()) {
      void this.ended
        .then(() => (round === this.round ? people.addLook(photo.path) : []))
        .then(
          (faces) => draft.found(photo, faces),
          (e) => draft.failed(photo, codeOf(e)),
        )
        .then(() => round === this.round && this.render());
    }
    this.render();
  }

  private async add(): Promise<void> {
    if (this.adding || !this.draft.isReady()) return;
    const typed = this.name.value.trim();
    const problem = nameProblem(typed);
    if (problem !== null) {
      this.name.tell(t(problem));
      this.name.focus();
      return;
    }
    this.adding = true;
    const { round, account } = this;
    const chosen = this.draft.chosen();
    let isDone = false;
    const name = personNamed(this.host.persons(), typed)?.name ?? typed;
    const said = countedLine("people.add.done", chosen.length, { name });
    say(this.error, "");
    try {
      await this.host.store(async () => {
        await people.add(typed, chosen);
        isDone = true;
      }, said);
      if (!isDone || account !== this.account) return;
      if (round === this.round) this.dialog.close();
      // Also if somebody closed it meanwhile.
      this.host.added(said);
    } catch (e) {
      if (round !== this.round) {
        // It was closed meanwhile.
        if (account === this.account) this.host.showError(e);
        return;
      }
      this.fail(e);
      if (codeOf(e) === "look_again") {
        this.draft.again();
        this.look();
      }
    } finally {
      if (round === this.round) this.adding = false;
    }
  }

  private fail(e: unknown): void {
    say(this.error, t("people.said.failed", { problem: peopleProblem(codeOf(e), "error.unknown") }));
  }

  // --- drawing --------------------------------------------------------------------

  private render(): void {
    const { draft } = this;
    const typed = this.name.value;
    const hasName = nameProblem(typed) === null;
    const other = hasName ? personNamed(this.host.persons(), typed) : null;
    say(this.known, other === null ? "" : t("people.add.known", { name: other.name }));
    this.list.hidden = draft.photos.length === 0;
    const there = new Set(draft.photos);
    for (const [photo, { el }] of this.rows) {
      if (there.has(photo)) continue;
      el.remove();
      this.rows.delete(photo);
    }
    // They come at the end, and never change their order.
    for (const photo of draft.photos) this.drawRow(photo, hasName ? (other?.name ?? typed.trim()) : "");
    this.go.disabled = !hasName || !draft.isReady();
    const texts = [this.tooMany ? t("people.add.too_many", { n: MOST_PHOTOS }) : "", this.missing(hasName)];
    say(this.line, texts.filter((text) => text !== "").join(" "));
  }

  /** What is missing before the person can be added. */
  private missing(hasName: boolean): string {
    const { draft } = this;
    // Each photo that is looked at says so.
    if (draft.photos.length === 0 || draft.looking()) return "";
    if (draft.toChoose() > 0) return countedLine("people.add.open", draft.toChoose());
    if (draft.chosen().length === 0) return t("people.chosen.none");
    return hasName ? "" : t("people.add.no_name");
  }

  private drawRow(photo: AddPhoto, name: string): void {
    const row = this.rows.get(photo) ?? this.newRow(photo);
    const { state, faces, chosen } = photo;
    row.el.dataset.state = state;
    const asks = faces.length > 1 || (state === "found" && chosen === null);
    const which = name === "" ? t("people.add.which.unnamed") : t("people.add.which", { name });
    const texts: Record<AddPhoto["state"], string> = {
      waits: t("people.add.looks"),
      looks: t("people.add.looks"),
      found: asks ? which : "",
      none: t("people.add.none"),
      failed: peopleProblem(photo.problem ?? "", "error.unknown"),
    };
    say(row.text, texts[state]);
    row.faces.setAttribute("aria-label", asks ? which : photo.name);
    const wanted = faces.map(({ index }) => String(index));
    const drawn = [...row.faces.children] as HTMLElement[];
    for (const face of drawn) if (!wanted.includes(face.dataset.index!)) face.remove();
    if (drawn.length === 0) row.faces.append(...faces.map((face, i) => this.newFace(photo, face, i, faces.length)));
    for (const face of row.faces.children) face.setAttribute("aria-pressed", String((face as HTMLElement).dataset.index === String(chosen)));
    row.faces.hidden = faces.length === 0;
  }

  private newRow(photo: AddPhoto): Row {
    const row: Row = { el: make("li", "people-add-photo"), faces: make("div", "people-add-faces"), text: make("p", "zg-dialog-note") };
    const out = button("", "");
    out.removeAttribute("id");
    out.className = "icon";
    out.innerHTML = PHOTO_ICONS.close;
    out.title = t("people.add.take_out", { file: photo.name });
    out.setAttribute("aria-label", out.title);
    out.addEventListener("click", () => {
      if (this.adding) return;
      this.draft.remove(photo);
      this.tooMany = false;
      this.render();
      this.chooser.focus({ preventScroll: true });
    });
    const file = make("span", "people-add-file", photo.name);
    file.title = photo.name;
    const head = make("header");
    head.append(file, out);
    row.text.setAttribute("role", "status");
    row.faces.setAttribute("role", "group");
    row.el.append(head, row.text, row.faces);
    this.list.append(row.el);
    this.rows.set(photo, row);
    return row;
  }

  private newFace(photo: AddPhoto, { index, picture }: AddPhoto["faces"][number], at: number, all: number): HTMLButtonElement {
    const face = button("", "");
    face.removeAttribute("id");
    face.className = "people-add-face";
    face.dataset.index = String(index);
    face.setAttribute("aria-label", t("people.face", { n: at + 1, all }));
    const image = make("img");
    image.alt = "";
    image.draggable = false;
    image.addEventListener("error", () => {
      face.innerHTML = PHOTO_MISSING;
      this.draft.unseen(photo, index);
      this.render();
    });
    image.src = picture;
    face.append(image);
    face.addEventListener("click", () => {
      if (this.adding) return;
      this.draft.choose(photo, index);
      this.render();
    });
    return face;
  }
}

const codeOf = (e: unknown): string => (isCommandError(e) ? e.code : "");
