/** What the user says on the cards of "Personen": the commands behind it, what is told of it, and "Rückgängig". */
import { isCommandError, people, type LibraryHit } from "./api";
import { t } from "./i18n";
import type { Answer, AnySlot, GroupSlot, PeopleBoard, QuestionSlot } from "./people-board";
import type { CardHost } from "./people-cards";
import { personNamed, saidIgnored, saidNamed, type Known } from "./people-logic";

/** So long after an answer the next card, which has its place then, takes none: a second click was meant for the first. */
const QUIET_MS = 300;

export interface AnswersHost {
  /** Sends the answer of a card and moves the focus to the next one. */
  send(slot: AnySlot, answer: Answer): void;
  /** Shows a text in the line below the cards, with "Rückgängig" if it is that of the last answer. */
  show(text: string): void;
  /** Shows it, and says it once. */
  tell(text: string): void;
  openPhoto(hit: LibraryHit, closed: (focus: boolean) => void): void;
  focusLost(): void;
  clearMessage(): void;
  showError(e: unknown): void;
}

export class PeopleAnswers implements CardHost {
  /** Until then no answer is taken. */
  private quiet = 0;
  private releasing: ReturnType<typeof setTimeout> | undefined;

  constructor(
    private readonly board: PeopleBoard,
    private readonly host: AnswersHost,
  ) {}

  persons(): readonly Known[] {
    return this.board.persons;
  }

  name(slot: GroupSlot, faces: string[], others: string[], name: string): void {
    this.send(slot, saidNamed(this.shownName(name), faces.length), async () => void (await people.name(faces, others, name, null)));
  }

  ignore(slot: GroupSlot, faces: string[], others: string[]): void {
    this.send(slot, saidIgnored(faces.length), () => people.ignore(faces, others));
  }

  answer(slot: QuestionSlot, yes: boolean, name: string): void {
    const { face, person } = slot.question;
    this.send(slot, yes ? saidNamed(name, 1) : t("people.said.no", { name }), () => people.answer(face, person, yes));
  }

  other(slot: QuestionSlot, name: string): void {
    const { face, person } = slot.question;
    this.send(slot, saidNamed(this.shownName(name), 1), async () => void (await people.name([face], [], name, person)));
  }

  openPhoto(hit: LibraryHit, closed: (focus: boolean) => void): void {
    this.host.openPhoto(hit, closed);
  }

  focusLost(): void {
    this.host.focusLost();
  }

  letGo(): void {
    // The focus may be on its way to another card.
    clearTimeout(this.releasing);
    this.releasing = setTimeout(() => this.board.release());
  }

  async takeBack(): Promise<void> {
    const said = this.board.last?.said ?? "";
    this.host.clearMessage();
    this.host.show("");
    try {
      // Of another account nothing fails.
      await this.board.undo(t("people.undone"));
    } catch (e) {
      if (isCommandError(e) && e.code === "not_found") {
        this.host.tell(t("people.undo.gone"));
        return;
      }
      this.host.show(said);
      this.host.showError(e);
    }
  }

  /** Another account is open, or none. */
  reset(): void {
    clearTimeout(this.releasing);
    this.quiet = 0;
  }

  /** As the person is called already, however it was typed. */
  private shownName(name: string): string {
    return personNamed(this.board.persons, name)?.name ?? name;
  }

  private send(slot: AnySlot, said: string, run: () => Promise<void>): void {
    if (performance.now() < this.quiet) return;
    this.quiet = performance.now() + QUIET_MS;
    this.host.clearMessage();
    this.host.show("");
    this.host.send(slot, { run, said });
  }
}
