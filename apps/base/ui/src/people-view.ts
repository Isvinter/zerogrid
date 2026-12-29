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
import { held, PeopleBoard, type Answer, type AnySlot } from "./people-board";
import { AddedPhotos } from "./people-added";
import { PeopleAnswers } from "./people-answers";
import { GroupCard, pressOnce, QuestionCard, say, type PhotoWatch } from "./people-cards";
import { countedLine, FacesWatch, ignoredLine, introOf, peopleProblem, personNamed, speakWith, type Act } from "./people-logic";
import { PersonList, RenameDialog } from "./people-persons";
import { FEW, isLost, Section, type AnyCard, type Kind } from "./people-section";
import { PeopleSide } from "./people-side";
import { PersonAdd } from "./person-add";

speakWith(t, currentLocale);

/** While faces are searched, the persons are asked for again so often at most. */
const AGAIN_MS = 4000;

export interface PeopleHost {
  /** Shows the photos of a person under "Alle Fotos". */
  show(person: Person): void;
  /** A person has another name now, or became another one; `null`: they are gone. */
  personChanged(person: string, now: { id: string; name: string } | null): void;
  /** Something was stored: others may have a name by now. */
  stored(): void;
  /** Shows a photo in large. */
  openPhoto(hit: LibraryHit, watch: PhotoWatch): void;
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
  readonly add: PersonAdd;
  private readonly added: AddedPhotos;
  private readonly cards = new Map<AnySlot, AnyCard>();
  private readonly board: PeopleBoard;
  private readonly answers: PeopleAnswers;
  private readonly watch = new FacesWatch(faces.state, () => this.drawSearch());
  private readonly again = new Soon(AGAIN_MS, () => this.board.ask());
  private act: Act | null = null;
  /** One thing at a time: a second click does nothing. */
  private acting = false;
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
      stored: () => host.stored(),
      isHeld: (slot) => this.cards.get(slot)?.isHeld() === true,
      told: (text) => this.tellAnswer(text),
      failed: (slot, code) => {
        this.tell(t("people.said.failed", { problem: peopleProblem(code, "error.unknown") }));
        if (this.active && document.activeElement === document.body) this.focusCard(slot);
      },
      back: (slot) => this.focusCard(slot),
    });
    this.answers = new PeopleAnswers(this.board, {
      send: (slot, answer) => this.send(slot, answer),
      show: (text) => this.show(text),
      tell: (text) => this.tell(text),
      openPhoto: (hit, watch) => host.openPhoto(hit, watch),
      focusLost: () => this.focusTop(),
      clearMessage: () => host.clearMessage(),
      showError: (e) => host.showError(e),
    });
    // What the focus goes to after an answer may be any button.
    pressOnce(pane);
    pressOnce(side);
    this.side = new PeopleSide(side, {
      act: (act) => void this.doAct(act),
      setOn: (on) => void this.run(() => faces.setOn(on)),
      focusLost: () => this.focusTop(),
    });
    this.add = new PersonAdd(document.getElementById("people-actions")!, {
      persons: () => this.board.persons,
      store: (run, said) => this.store(run, said),
      added: (text) => this.tellAnswer(text),
      showError: (e) => host.showError(e),
      focusLost: () => this.focusTop(),
    });
    this.persons = new PersonList({
      show: (person) => host.show(person),
      rename: (person) => this.rename.open(person),
      hasAdded: (person) => this.added.any(person),
      added: (person) => this.added.open(person),
      remove: (person) => void this.remove(person),
    });
    const focusPerson = (person: Person) => this.persons.focus(person.id) || this.focusTop();
    this.rename = new RenameDialog({
      rename: (person, name) => this.renamed(person, name),
      closed: focusPerson,
      showError: (e) => host.showError(e),
    });
    this.added = new AddedPhotos({ store: (run) => this.store(run), closed: focusPerson, showError: (e) => host.showError(e) });
    this.failed.dataset.state = "error";
    this.failed.setAttribute("role", "status");
    this.live.setAttribute("role", "status");
    this.intro.append(this.introText, this.introAct);
    this.introAct.addEventListener("click", () => this.act !== null && void this.doAct(this.act));
    for (const section of [this.groups, this.questions]) section.more.addEventListener("click", () => this.showMore(section));
    this.unignore.className = "link";
    this.unignore.addEventListener("click", () => void this.askAgain());
    this.ignored.append(this.ignoredText, " · ", this.unignore);
    this.undo.addEventListener("click", () => void this.answers.takeBack());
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
    this.answers.reset();
    this.acting = false;
    this.rename.reset();
    this.add.reset();
    this.added.reset();
    this.cards.clear();
    this.groups.all = this.questions.all = false;
    this.toldText.textContent = this.live.textContent = "";
    this.watch.reset();
    this.board.reset();
    if (this.active) void this.watch.refresh();
  }

  /** Stores what was said of a face in the large view of a photo; fails as it does. */
  async storeOf(face: string, run: () => Promise<void>): Promise<void> {
    await this.store(run);
    this.board.answered(face);
  }

  /**
   * Stores something that is no answer of a card; fails as it does. "Rückgängig" would be about that from now on, so it
   * goes, or with `said` it is about this.
   */
  private store(run: () => Promise<void>, said?: string): Promise<void> {
    this.toldText.textContent = "";
    return this.board.change(run, said);
  }

  // --- persons ------------------------------------------------------------------

  private async askAgain(): Promise<void> {
    const here = this.here();
    if (!(await this.confirm(countedLine("people.unignore.question", this.board.ignored))) || !here()) return;
    if (await this.change(() => people.unignore())) this.tell(t("people.unignored"));
  }

  /** `false`: the user thought better of it. Fails as `people_rename` does. */
  private async renamed(person: Person, name: string): Promise<boolean> {
    const here = this.here();
    const other = personNamed(this.board.persons, name, person.id);
    if (other !== null && !(await this.confirm(t("people.rename.merge", { name: other.name })))) return false;
    if (!here()) return false;
    let id = person.id;
    await this.store(async () => void (id = await people.rename(person.id, name)));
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
    try {
      await this.store(run);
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
      const { state, failed: unread } = this.watch;
      // The same reason twice says no more.
      this.add.draw(state);
      this.side.draw(known || failed !== null ? state : null, !known || this.any(), unread === failed ? null : unread);
    });
  }

  /** If what had the focus goes, something else gets it. */
  private keepFocus(change: () => void): void {
    const focused = document.activeElement;
    // The menu of a person goes with them.
    const inside = focused !== null && (this.pane.contains(focused) || focused.closest("#people-menu") !== null);
    change();
    if (inside && this.active && !this.moving && isLost()) this.focusTop();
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
      card = slot.kind === "group" ? new GroupCard(slot, this.answers) : new QuestionCard(slot, this.answers);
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

  /** Sends an answer, and moves the focus to the card that has its place then. */
  private send(slot: AnySlot, answer: Answer): void {
    const at = this.slotsOf(slot.kind).indexOf(slot);
    if (at < 0) return;
    this.moving = true;
    void this.board.answer(slot, answer);
    this.moving = false;
    const same = this.drawn(slot.kind);
    const next = same[Math.min(at, same.length - 1)];
    if (next) this.focusCard(next);
    else this.focusTop();
  }

  /** The cards that are in the page. */
  private drawn(kind: Kind): AnySlot[] {
    return this.slotsOf(kind).filter((slot) => this.cards.get(slot)?.el.isConnected === true);
  }

  private show(text: string): void {
    this.toldText.textContent = text;
    this.render();
  }

  /** Says it once, and shows it until the next answer. */
  private tell(text: string): void {
    this.show(text);
    this.speak(text);
  }

  /** The line belongs to the newest answer, which can be taken back. */
  private tellAnswer(text: string): void {
    const { last } = this.board;
    if (last === null || last.said === text) this.tell(text);
    else this.speak(text);
  }

  private speak(text: string): void {
    // The same words again are said only if something is new.
    if (this.active) this.live.textContent = text === this.live.textContent ? `${text}\u00a0` : text;
  }

  private focusCard(slot: AnySlot): void {
    this.render();
    const card = this.cards.get(slot);
    if (this.active && card?.el.isConnected) card.focus();
    else this.focusTop();
  }

  /** Something that is there. */
  private focusTop(): void {
    if (!this.active || document.querySelector("dialog[open]")) return;
    const first = this.drawn("group")[0] ?? this.drawn("question")[0];
    if (first) this.cards.get(first)!.focus();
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
