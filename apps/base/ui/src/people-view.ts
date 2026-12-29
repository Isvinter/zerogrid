/**
 * "Fotos › Personen": who is known, then the groups with "Wer ist das?" and
 * the faces with "Ist das Emma?". `PeopleBoard` knows which cards there are;
 * here they are drawn, answered, and stay where they are under the user's hands.
 */
import { faces, people, type FacesState, type LibraryHit, type Person } from "./api";
import { problemLine } from "./folders-logic";
import { button, make } from "./gear-form";
import { currentLocale, t } from "./i18n";
import { Soon } from "./library-logic";
import { held, PeopleBoard, type AnySlot } from "./people-board";
import { GroupCard, QuestionCard, say, type CardHost } from "./people-cards";
import { FacesWatch, ignoredLine, introOf, peopleProblem, personNamed, saidIgnored, saidNamed, speakWith, type Act } from "./people-logic";
import { PersonList, RenameDialog } from "./people-persons";
import { Section, type AnyCard, type Kind } from "./people-section";
import { PeopleSide } from "./people-side";

speakWith(t, currentLocale);

/** While faces are searched, the persons are asked for again so often at most. */
const AGAIN_MS = 4000;
/** So many cards of a kind are there at first: the questions are not to be far below the groups. */
const FEW = { group: 3, question: 6 };

export interface PeopleHost {
  /** Shows the photos of a person under "Alle Fotos". */
  show(person: Person): void;
  /** A person has another name now, or became another one; `null`: they are gone. */
  personChanged(person: string, now: { id: string; name: string } | null): void;
  /** Shows a photo in large; `back` takes the focus once it is closed. */
  openPhoto(hit: LibraryHit, back: () => void): void;
  confirm(text: string): Promise<boolean>;
  clearMessage(): void;
  showError(e: unknown): void;
}

export class PeopleView {
  private readonly scroll = make("div");
  private readonly failed = make("p", "zg-status");
  private readonly intro = make("div");
  private readonly introText = make("p");
  private readonly introAct = button("people-intro-act", "", "primary");
  private readonly persons: PersonList;
  private readonly groups = new Section("group", t("people.groups"));
  private readonly questions = new Section("question", t("people.questions"));
  private readonly ignored = make("p");
  private readonly ignoredText = make("span");
  private readonly unignore = button("people-unignore", t("people.unignore"));
  private readonly told = make("div");
  private readonly toldText = make("span");
  private readonly undo = button("people-undo", t("people.undo"));
  private readonly live = make("p", "unseen");
  private readonly side: PeopleSide;
  private readonly rename: RenameDialog;
  private readonly cards = new Map<AnySlot, AnyCard>();
  private readonly board: PeopleBoard;
  private readonly watch = new FacesWatch(faces.state, () => this.drawSearch());
  private readonly again = new Soon(AGAIN_MS, () => this.board.ask());
  private act: Act | null = null;
  /** One thing at a time: a second click does nothing. */
  private acting = false;
  private releasing: ReturnType<typeof setTimeout> | undefined;
  private active = false;
  /** The focus is on its way to the next card. */
  private moving = false;
  /** Counts the accounts. */
  private account = 0;
  /** For the self-test only: answers questions instead of the dialog. */
  autoConfirm: ((question: string) => boolean) | null = null;

  constructor(
    private readonly pane: HTMLElement,
    side: HTMLElement,
    private readonly host: PeopleHost,
  ) {
    const ids: [HTMLElement, string][] = [
      [this.scroll, "scroll"], [this.failed, "failed"], [this.intro, "intro"], [this.ignored, "ignored"], [this.told, "told"], [this.live, "live"],
    ];
    for (const [el, id] of ids) el.id = `people-${id}`;
    this.board = new PeopleBoard(people, {
      changed: () => this.render(),
      isHeld: (slot) => this.cards.get(slot)?.isHeld() === true,
      // The line belongs to the newest answer, which can be taken back.
      told: (text) => (this.board.last === null || this.board.last.said === text ? this.tell(text) : this.speak(text)),
      failed: (slot, code) => {
        this.tell(t("people.said.failed", { problem: peopleProblem(code, "error.unknown") }));
        if (this.active && document.activeElement === document.body) this.focusCard(slot);
      },
      back: (slot) => this.focusCard(slot),
    });
    this.side = new PeopleSide(side, {
      act: (act) => void this.doAct(act),
      setOn: (on) => void this.run(() => faces.setOn(on)),
      focusLost: () => this.focusTop(),
    });
    this.persons = new PersonList({
      show: (person) => host.show(person),
      rename: (person) => this.rename.open(person),
      remove: (person) => void this.remove(person),
    });
    this.rename = new RenameDialog(
      (person, name) => this.renamed(person, name),
      (person) => this.persons.focus(person.id) || this.focusTop(),
    );
    this.failed.dataset.state = "error";
    this.failed.setAttribute("role", "status");
    this.live.setAttribute("role", "status");
    this.intro.append(this.introText, this.introAct);
    this.introAct.addEventListener("click", () => this.act !== null && void this.doAct(this.act));
    for (const section of [this.groups, this.questions]) section.more.addEventListener("click", () => this.showMore(section));
    this.unignore.className = "link";
    this.unignore.addEventListener("click", () => void this.askAgain());
    this.ignored.append(this.ignoredText, " · ", this.unignore);
    this.undo.addEventListener("click", () => void this.takeBack());
    this.told.append(this.toldText, this.undo);
    this.scroll.append(this.failed, this.intro, this.persons.el, this.groups.el, this.questions.el, this.ignored);
    pane.append(this.scroll, this.told, this.live);
    this.render();
  }

  /** The tab came into sight, or went. Cards, and what is typed there, stay. */
  setActive(active: boolean): void {
    this.pane.hidden = !active;
    if (active === this.active) return;
    this.active = active;
    this.again.drop();
    // What went on out of sight is not said.
    this.live.textContent = "";
    this.board.setActive(active);
    if (active) void this.watch.refresh();
  }

  /** `faces:run`. */
  facesTold(state: FacesState): void {
    this.watch.told(state);
    // While the model is loaded, nobody new is found.
    if (this.active && state.model !== "loading") this.again.soon();
  }

  /** Another account is open, or none: nothing of the last one stays. */
  reset(): void {
    this.account++;
    this.again.drop();
    clearTimeout(this.releasing);
    this.acting = false;
    this.rename.reset();
    this.cards.clear();
    this.groups.all = this.questions.all = false;
    this.toldText.textContent = this.live.textContent = "";
    this.watch.reset();
    this.board.reset();
    if (this.active) void this.watch.refresh();
  }

  // --- answers ------------------------------------------------------------------

  private readonly cardHost: CardHost = {
    persons: () => this.board.persons,
    name: (slot, chosen, name) =>
      this.answer(slot, async () => void (await people.name(chosen, name)), chosen, saidNamed(this.shownName(name), chosen.length)),
    ignore: (slot, chosen) => this.answer(slot, () => people.ignore(chosen), chosen, saidIgnored(chosen.length)),
    answer: (slot, yes) => {
      const { face, person } = slot.question;
      const name = this.board.persons.find(({ id }) => id === person)?.name ?? "";
      this.answer(slot, () => people.answer(face, person, yes), [face], yes ? saidNamed(name, 1) : t("people.said.no", { name }));
    },
    other: (slot, name) => {
      const { face, person } = slot.question;
      const here = this.here();
      const run = async () => {
        await people.answer(face, person, false);
        // Else the name would go to another account.
        if (here()) await people.name([face], name);
      };
      this.answer(slot, run, [face], saidNamed(this.shownName(name), 1));
    },
    openPhoto: (hit, back) => this.host.openPhoto(hit, back),
    letGo: () => {
      // The focus may be on its way to another card.
      clearTimeout(this.releasing);
      this.releasing = setTimeout(() => this.board.release());
    },
  };

  /** As the person is called already, however it was typed. */
  private shownName(name: string): string {
    return personNamed(this.board.persons, name)?.name ?? name;
  }

  private answer(slot: AnySlot, run: () => Promise<void>, chosen: string[], said: string): void {
    const at = this.slotsOf(slot.kind).indexOf(slot);
    if (at < 0) return;
    this.host.clearMessage();
    this.toldText.textContent = "";
    this.moving = true;
    void this.board.answer(slot, { run, faces: chosen, said });
    this.moving = false;
    // The next one of its kind has its place now.
    const same = this.slotsOf(slot.kind);
    const next = same[Math.min(at, same.length - 1)] ?? this.board.groups[0] ?? this.board.questions[0];
    if (next) this.focusCard(next);
    else this.focusTop();
  }

  private async takeBack(): Promise<void> {
    const said = this.board.last?.said ?? "";
    this.host.clearMessage();
    this.toldText.textContent = "";
    const here = this.here();
    try {
      await this.board.undo(t("people.undone"));
    } catch (e) {
      if (!here()) return;
      this.toldText.textContent = said;
      this.render();
      this.host.showError(e);
    }
  }

  private async askAgain(): Promise<void> {
    if (await this.change(() => people.unignore())) this.tell(t("people.unignored"));
  }

  /** `false`: the user thought better of it. Fails as `people_rename` does. */
  private async renamed(person: Person, name: string): Promise<boolean> {
    const here = this.here();
    const other = personNamed(this.board.persons, name, person.id);
    if (other !== null && !(await this.confirm(t("people.rename.merge", { name: other.name })))) return false;
    if (!here()) return false;
    let id = person.id;
    this.toldText.textContent = "";
    await this.board.change(async () => void (id = await people.rename(person.id, name)));
    if (!here()) return false;
    if (id !== person.id) this.board.became(person.id, id);
    this.host.personChanged(person.id, { id, name });
    this.tell(t(id === person.id ? "people.renamed" : "people.merged", { name: person.name, now: name }));
    return true;
  }

  private async remove(person: Person): Promise<void> {
    const here = this.here();
    const { name } = person;
    if (!(await this.confirm(`${t("people.remove.question", { name })} ${t("account.photos_stay")}`)) || !here()) return;
    if (!(await this.change(() => people.remove(person.id)))) return;
    this.board.became(person.id, null);
    this.host.personChanged(person.id, null);
    this.tell(t("people.removed", { name }));
  }

  /** `false`: it failed, which is said, or another account is open by now. */
  private async change(run: () => Promise<void>): Promise<boolean> {
    const here = this.here();
    this.host.clearMessage();
    this.toldText.textContent = "";
    try {
      await this.board.change(run);
    } catch (e) {
      this.host.showError(e);
      return false;
    }
    return here();
  }

  // --- the search -----------------------------------------------------------------

  private doAct(act: Act): Promise<void> {
    return this.run(async () => {
      if (act === "load") {
        // Whoever loads the model wants the search.
        if (this.watch.state?.on !== true) await faces.setOn(true);
        await faces.loadModel();
      } else if (act === "on") await faces.setOn(true);
      else if (act === "cancel") await faces.cancelModel();
      else await (act === "stop" ? faces.stop() : faces.start());
    });
  }

  private async run(what: () => Promise<void>): Promise<void> {
    if (this.acting) {
      // The switch shows what is so.
      this.render();
      return;
    }
    this.acting = true;
    this.host.clearMessage();
    const here = this.here();
    try {
      await what();
    } catch (e) {
      if (here()) this.host.showError(e);
    }
    if (!here()) return;
    this.acting = false;
    await this.watch.refresh();
  }

  // --- drawing ----------------------------------------------------------------------

  private render(): void {
    const { board } = this;
    this.keepFocus(() =>
      this.keepPlace(() => {
        this.drawSearch();
        // Without an account the sign-in page covers this one.
        say(this.failed, board.failed === null || board.failed === "not_signed_in" ? "" : problemLine(board.failed, "people.problem.overview"));
        this.persons.el.hidden = board.persons.length === 0;
        this.persons.draw(board.persons);
        this.drawSection(this.groups, board.groupsLeft);
        this.drawSection(this.questions, board.questionsLeft);
        this.ignored.hidden = board.ignored === 0;
        say(this.ignoredText, ignoredLine(board.ignored));
        this.told.hidden = !this.any() && this.toldText.textContent === "";
        this.undo.hidden = board.last === null || board.last.said !== this.toldText.textContent;
      }),
    );
  }

  /** Persons are known, or there is something to ask. */
  private any(): boolean {
    const { persons, groupsLeft, questionsLeft, ignored } = this.board;
    return persons.length + groupsLeft + questionsLeft + ignored > 0;
  }

  /** What depends on the search alone: it changes twice a second. */
  private drawSearch(): void {
    const { known, failed } = this.board;
    this.keepFocus(() => {
      const intro = known ? introOf(this.watch.state, this.any()) : null;
      this.act = intro?.act ?? null;
      this.intro.hidden = intro === null;
      say(this.introText, intro?.text ?? "");
      say(this.introAct, this.act === null ? "" : t(`people.act.${this.act}`));
      this.side.draw(known || failed !== null ? this.watch.state : null, !known || this.any());
    });
  }

  /** If what had the focus goes, something else gets it. */
  private keepFocus(change: () => void): void {
    const focused = document.activeElement;
    const inside = focused !== null && this.pane.contains(focused);
    change();
    if (inside && this.active && !this.moving && focused.getClientRects().length === 0) this.focusTop();
  }

  private drawSection(section: Section, left: number): void {
    const slots = this.slotsOf(section.kind);
    // One that is worked on stays, also if others came before it.
    const stay = held(slots, (slot) => this.cards.get(slot)?.isHeld() === true);
    const shown = section.all ? slots : slots.slice(0, Math.max(FEW[section.kind], stay));
    const cards = shown.map((slot) => {
      const card = this.cardOf(slot);
      card.draw();
      return card;
    });
    section.draw(cards, slots.length, left);
    // Those that are answered may come back; of others nothing is left to know.
    const open = new Set<AnySlot>([...this.board.groups, ...this.board.questions]);
    for (const slot of this.cards.keys()) if (!open.has(slot) && this.board.isOver(slot)) this.cards.delete(slot);
  }

  private cardOf(slot: AnySlot): AnyCard {
    let card = this.cards.get(slot);
    if (card === undefined) {
      card = slot.kind === "group" ? new GroupCard(slot, this.cardHost) : new QuestionCard(slot, this.cardHost);
      this.cards.set(slot, card);
    }
    return card;
  }

  private slotsOf(kind: Kind): readonly AnySlot[] {
    return kind === "group" ? this.board.groups : this.board.questions;
  }

  private showMore(section: Section): void {
    const next = this.slotsOf(section.kind)[section.cards.children.length];
    section.all = true;
    this.render();
    if (next) this.focusCard(next);
  }

  /** What comes or goes above the card somebody works on does not move it. */
  private keepPlace(change: () => void): void {
    const cards = [...this.cards.values()].filter((card) => card.el.isConnected && card.isHeld());
    const { el } = cards.find((card) => card.el.contains(document.activeElement)) ?? cards[0] ?? {};
    const before = el?.getBoundingClientRect().top ?? 0;
    change();
    if (el?.isConnected && el.getClientRects().length > 0) this.scroll.scrollTop += el.getBoundingClientRect().top - before;
  }

  /** Says it once, and shows it until the next answer. */
  private tell(text: string): void {
    this.toldText.textContent = text;
    this.render();
    this.speak(text);
  }

  private speak(text: string): void {
    // The same words again are said only if something is new.
    if (this.active) this.live.textContent = text === this.live.textContent ? `${text}\u00a0` : text;
  }

  private focusCard(slot: AnySlot): void {
    this.render();
    if (this.active) this.cards.get(slot)?.focus();
  }

  /** Something that is there. */
  private focusTop(): void {
    if (!this.active || document.querySelector("dialog[open]")) return;
    const first = this.board.groups[0] ?? this.board.questions[0];
    const card = first && this.cards.get(first);
    if (card?.el.isConnected) card.focus();
    else if (!this.introAct.hidden && !this.intro.hidden) this.introAct.focus({ preventScroll: true });
    else if (!this.side.focus()) document.getElementById("library-tab-people")?.focus({ preventScroll: true });
  }

  private async confirm(question: string): Promise<boolean> {
    return this.autoConfirm ? this.autoConfirm(question) : this.host.confirm(question);
  }

  /** The account is still the one it began with. */
  private here(): () => boolean {
    const { account } = this;
    return () => account === this.account;
  }
}
