/**
 * The cards of "Personen": a group of faces with "Wer ist das?", and a single
 * face with "Ist das Emma?". A card belongs to one slot of the board; what the
 * user did on it stays while it is out of the page.
 */
import { faceUrl, type LibraryHit } from "./api";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import { PHOTO_MISSING } from "./icons";
import { NameField } from "./name-field";
import type { AnySlot, GroupSlot, QuestionSlot } from "./people-board";
import { groupLine, peopleProblem, personNamed, type Known } from "./people-logic";

/** With all faces open, so many come at a time. */
const STEP = 200;
/** So much of a picture has to be in sight to count as seen: half of it, but for rounding. */
const SEEN = 0.45;

/** What is told of a photo that is opened in large. */
export interface PhotoWatch {
  /** The user can see it. */
  seen(): void;
  /** In any case; `focus`: the focus is to go back. */
  closed(focus: boolean): void;
}

export interface CardHost {
  persons(): readonly Known[];
  /** `others` were seen and taken out. */
  name(slot: GroupSlot, faces: string[], others: string[], name: string): void;
  ignore(slot: GroupSlot, faces: string[], others: string[]): void;
  /** `name`: of the person that is asked about. */
  answer(slot: QuestionSlot, yes: boolean, name: string): void;
  other(slot: QuestionSlot, name: string): void;
  openPhoto(hit: LibraryHit, watch: PhotoWatch): void;
  /** What was to have the focus is gone. */
  focusLost(): void;
  /** The user may have let go of a card. */
  letGo(): void;
}

/** What is told of an element that comes into sight or goes; elements that went are forgotten by themselves. */
const watched = new WeakMap<Element, (inSight: boolean) => void>();
const sight = new IntersectionObserver(
  (entries) => {
    for (const { target, intersectionRatio } of entries) watched.get(target)?.(intersectionRatio >= SEEN);
  },
  { threshold: 0.5 },
);

/** Runs `seen` each time the picture in `el` is loaded and in sight; `moved` hears of each coming and going. */
function whenSeen(el: HTMLElement, face: string, seen: () => void, moved: (inSight: boolean) => void = () => {}): void {
  let [there, inSight] = [false, false];
  el.append(picture(face, () => {
    there = true;
    if (inSight) seen();
  }));
  watched.set(el, (now) => {
    inSight = now;
    if (there && now) seen();
    moved(now);
  });
  sight.observe(el);
}

/** A key that is held down presses only the button it was pressed on, not those the focus goes to meanwhile. */
export function pressOnce(el: HTMLElement): void {
  el.addEventListener("keydown", (e) => {
    if (e.repeat && (e.key === "Enter" || e.key === " ") && e.target instanceof HTMLButtonElement) e.preventDefault();
  });
}

abstract class Card<S extends AnySlot> {
  readonly el = make("div", "people-card");
  private readonly problem = make("p", "zg-status");

  constructor(
    readonly slot: S,
    protected readonly host: CardHost,
  ) {
    this.el.setAttribute("role", "group");
    this.problem.dataset.state = "error";
    this.el.addEventListener("mouseleave", () => host.letGo());
    this.el.addEventListener("focusout", () => host.letGo());
  }

  /** The user works on it, or is about to. */
  isHeld(): boolean {
    if (this.slot.typed.trim() !== "" || this.isTouched()) return true;
    return this.el.isConnected && (this.el.contains(document.activeElement) || this.el.matches(":hover"));
  }

  draw(): void {
    const { problem } = this.slot;
    say(this.problem, problem === null ? "" : t("people.said.failed", { problem: peopleProblem(problem, "error.unknown") }));
    if (this.problem.parentElement === null) this.el.append(this.problem);
  }

  focus(): void {
    this.el.scrollIntoView({ block: "nearest" });
    this.focusFirst();
  }

  protected abstract isTouched(): boolean;
  protected abstract focusFirst(): void;

  /** A field for a name, whose text the slot knows. */
  protected nameField(confirm: (name: string) => void): NameField {
    const field: NameField = new NameField({
      persons: () => this.host.persons(),
      confirm: (name) => {
        this.slot.typed = name;
        confirm(name);
      },
      changed: () => {
        this.slot.typed = field.value;
        this.host.letGo();
      },
    });
    field.value = this.slot.typed;
    return field;
  }
}

export class GroupCard extends Card<GroupSlot> {
  private readonly tiles = make("div", "face-tiles");
  private readonly known = new Map<string, HTMLButtonElement>();
  private readonly line = make("p", "people-card-line");
  private readonly all = button("", "");
  private readonly field: NameField;
  /** So many faces are in the page. */
  private limit = STEP;
  /** For Tab the faces are one stop. */
  private stop: string | null = null;

  constructor(slot: GroupSlot, host: CardHost) {
    super(slot, host);
    this.el.dataset.kind = "group";
    this.field = this.nameField((name) => this.confirm((faces, others) => host.name(slot, faces, others, name)));
    const ignore = button("", t("people.ignore"));
    ignore.dataset.act = "ignore";
    ignore.addEventListener("click", (e) => {
      // Not the second click of a double click: the next card has this place by then.
      if (e.detail <= 1) this.confirm((faces, others) => host.ignore(slot, faces, others));
    });
    this.all.dataset.act = "all";
    this.all.addEventListener("click", () => {
      slot.draft.all = !slot.draft.all;
      this.limit = STEP;
      this.tiles.scrollTop = 0;
      this.draw();
      host.letGo();
    });
    for (const made of [ignore, this.all]) made.removeAttribute("id");
    this.tiles.setAttribute("role", "group");
    this.tiles.setAttribute("aria-label", t("people.faces"));
    this.tiles.addEventListener("keydown", (e) => this.key(e));
    this.tiles.addEventListener("focusin", (e) => this.markStop((e.target as HTMLElement).dataset.face ?? null));
    const actions = make("div", "people-card-actions");
    actions.append(this.field.el, ignore, this.all);
    this.el.append(this.tiles, this.line, actions);
    this.draw();
  }

  override draw(): void {
    super.draw();
    const { group, all } = this.slot.draft;
    this.el.setAttribute("aria-label", t("people.group", { n: group.size }));
    const shown = this.slot.draft.shown();
    const wanted = new Set(shown.slice(0, this.limit));
    for (const [face, tile] of this.known) {
      if (wanted.has(face)) continue;
      tile.remove();
      this.known.delete(face);
    }
    let before = this.tiles.firstElementChild;
    [...wanted].forEach((face, i) => {
      let tile = this.known.get(face);
      if (tile === undefined) {
        tile = this.newTile(face);
        this.known.set(face, tile);
      }
      tile.setAttribute("aria-label", t("people.face", { n: i + 1, all: shown.length }));
      if (tile === before) before = before.nextElementSibling;
      else this.tiles.insertBefore(tile, before);
    });
    this.tiles.classList.toggle("all", all);
    say(this.all, t(all ? "people.fewer" : "people.all"));
    // Afterwards: with a text `say` shows it.
    this.all.hidden = !all && group.faces.length <= group.examples.length;
    this.all.setAttribute("aria-expanded", String(all));
    this.markStop(this.stop);
    this.drawLine();
  }

  protected isTouched(): boolean {
    return this.slot.draft.touched;
  }

  protected focusFirst(): void {
    this.field.focus();
  }

  private confirm(run: (faces: string[], others: string[]) => void): void {
    const { draft } = this.slot;
    const faces = draft.chosen();
    if (faces.length > 0) run(faces, draft.others());
    else this.field.tell(t("people.chosen.none"));
  }

  private drawLine(): void {
    const { draft } = this.slot;
    say(this.line, groupLine(draft.chosen().length, draft.rest()));
  }

  private newTile(face: string): HTMLButtonElement {
    const { draft } = this.slot;
    const tile = button("", "");
    tile.removeAttribute("id");
    tile.className = "face-tile";
    tile.dataset.face = face;
    tile.tabIndex = -1;
    const mark = () => tile.setAttribute("aria-pressed", String(draft.isOn(face)));
    mark();
    tile.addEventListener("click", () => {
      draft.toggle(face);
      mark();
      this.field.tell("");
      this.drawLine();
      this.host.letGo();
    });
    const seen = () => {
      draft.see(face);
      this.drawLine();
    };
    whenSeen(tile, face, seen, (inSight) => {
      // The end of those in the page: more come.
      if (inSight && tile === this.tiles.lastElementChild && this.limit < draft.shown().length) {
        this.limit += STEP;
        this.draw();
      }
    });
    return tile;
  }

  private key(e: KeyboardEvent): void {
    if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const tiles = [...this.tiles.children] as HTMLElement[];
    const at = tiles.indexOf(document.activeElement as HTMLElement);
    if (at < 0) return;
    const second = tiles.findIndex((tile) => tile.offsetTop > tiles[0]!.offsetTop);
    const columns = second < 0 ? tiles.length : second;
    const by: Record<string, number> = {
      ArrowLeft: at - 1, ArrowRight: at + 1, ArrowUp: at - columns, ArrowDown: at + columns, Home: 0, End: tiles.length - 1,
    };
    const next = by[e.key];
    if (next === undefined) return;
    e.preventDefault();
    tiles[next]?.focus();
  }

  private markStop(face: string | null): void {
    this.stop = face !== null && this.known.has(face) ? face : (this.tiles.firstElementChild as HTMLElement | null)?.dataset.face ?? null;
    for (const [own, tile] of this.known) tile.tabIndex = own === this.stop ? 0 : -1;
  }
}

export class QuestionCard extends Card<QuestionSlot> {
  private readonly text = make("p", "people-question-text");
  private readonly yes = button("", t("people.yes"), "primary");
  private readonly no = button("", t("people.no"));
  /** Why it cannot be answered yet. */
  private readonly unseen = make("p", "zg-status");
  private readonly toOther = button("", t("people.other"));
  private readonly field: NameField;
  private readonly photo = button("", "");
  /** The whole photo is open: the user comes back to this card. */
  private isOpen = false;
  /** The name of the person, as long as it is known. */
  private name = "";

  constructor(slot: QuestionSlot, host: CardHost) {
    super(slot, host);
    this.el.dataset.kind = "question";
    this.photo.className = "face-photo";
    this.photo.dataset.act = "photo";
    this.photo.dataset.face = slot.question.face;
    whenSeen(this.photo, slot.question.face, () => this.see());
    this.photo.addEventListener("click", () => this.openPhoto());
    const { yes, no, unseen } = this;
    unseen.hidden = true;
    unseen.dataset.state = "partial";
    unseen.setAttribute("role", "status");
    // Not the second click of a double click: the next card has this place by then.
    yes.addEventListener("click", (e) => e.detail <= 1 && this.answer(() => host.answer(slot, true, this.name)));
    no.addEventListener("click", (e) => e.detail <= 1 && this.answer(() => host.answer(slot, false, this.name)));
    this.toOther.addEventListener("click", () => this.openField(this.toOther.getAttribute("aria-expanded") !== "true"));
    this.field = this.nameField((name) => {
      const isThem = personNamed([{ id: "", name: this.name }], name) !== null;
      this.answer(() => (isThem ? host.answer(slot, true, this.name) : host.other(slot, name)));
    });
    this.field.el.addEventListener("keydown", (e) => {
      if (e.key !== "Escape" || e.isComposing) return;
      e.preventDefault();
      this.openField(false);
    });
    yes.dataset.act = "yes";
    no.dataset.act = "no";
    this.toOther.dataset.act = "other";
    for (const made of [this.photo, yes, no, this.toOther]) made.removeAttribute("id");
    const actions = make("div", "people-card-actions");
    actions.append(yes, no, this.toOther, this.field.el);
    const beside = make("div", "people-question-beside");
    beside.append(this.text, actions, unseen);
    const line = make("div", "people-question");
    line.append(this.photo, beside);
    this.el.append(line);
    this.field.el.hidden = slot.typed === "";
    this.toOther.setAttribute("aria-expanded", String(!this.field.el.hidden));
    this.draw();
  }

  override draw(): void {
    super.draw();
    const { person } = this.slot.question;
    this.name = this.host.persons().find(({ id }) => id === person)?.name ?? this.name;
    const text = t("people.question", { name: this.name });
    say(this.text, text);
    this.el.setAttribute("aria-label", text);
    // The file may be gone: then there is nothing to open.
    const isGone = this.slot.question.photo === null;
    this.photo.disabled = isGone;
    this.photo.title = isGone ? "" : t("people.photo");
    this.photo.setAttribute("aria-label", isGone ? text : t("people.photo"));
    // Not `disabled`: they keep the focus, and say why.
    for (const act of [this.yes, this.no]) act.setAttribute("aria-disabled", String(!this.slot.seen));
    if (this.slot.seen) say(this.unseen, "");
  }

  protected isTouched(): boolean {
    return this.isOpen || !this.field.el.hidden;
  }

  private see(): void {
    if (this.slot.seen) return;
    this.slot.seen = true;
    this.draw();
  }

  /** Nobody can tell who it is without having seen them. */
  private answer(run: () => void): void {
    if (this.slot.seen) run();
    else say(this.unseen, t(this.slot.question.photo === null ? "people.unseen.gone" : "people.unseen"));
  }

  private openPhoto(): void {
    const { photo } = this.slot.question;
    if (photo === null) return;
    this.isOpen = true;
    this.host.openPhoto(photo, {
      seen: () => this.see(),
      closed: (focus) => {
        this.isOpen = false;
        if (focus) {
          this.photo.focus({ preventScroll: true });
          if (document.activeElement !== this.photo) this.host.focusLost();
        }
        this.host.letGo();
      },
    });
  }

  protected focusFirst(): void {
    if (this.field.el.hidden) this.yes.focus({ preventScroll: true });
    else this.field.focus();
  }

  private openField(open: boolean): void {
    this.field.el.hidden = !open;
    this.toOther.setAttribute("aria-expanded", String(open));
    if (open) {
      this.field.focus();
      return;
    }
    this.slot.typed = this.field.value = "";
    this.toOther.focus({ preventScroll: true });
  }
}

/** The small picture of a face, or a quiet sign if there is none. */
export function picture(face: string, there: () => void = () => {}): HTMLElement {
  const box = make("span", "face-picture");
  const image = make("img");
  image.alt = "";
  image.decoding = "async";
  image.draggable = false;
  image.addEventListener("load", there);
  image.addEventListener("error", () => {
    box.dataset.missing = "1";
    box.innerHTML = PHOTO_MISSING;
  });
  image.src = faceUrl(face);
  box.append(image);
  return box;
}

/** Sets a text only if it is another one; without any the line goes. */
export function say(el: HTMLElement, text: string): void {
  if (el.textContent !== text) el.textContent = text;
  el.hidden = text === "";
}
