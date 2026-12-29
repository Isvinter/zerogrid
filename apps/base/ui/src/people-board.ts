// What is open under "Personen": the groups and questions as cards, and what
// becomes of them while the user answers and Base goes on calculating. Without
// the DOM.

// No run-time imports, so `node --test` can load it.

import type { FaceGroup, FaceQuestion, PeopleOverview, Person } from "./api";

/** Which faces of a group are confirmed: those the user saw and left ticked. */
export class GroupDraft {
  group: FaceGroup;
  /** All faces are open, not only the examples. */
  all = false;
  private readonly off = new Set<string>();
  private readonly seen = new Set<string>();

  constructor(group: FaceGroup) {
    this.group = group;
  }

  /** The faces that are open, the examples first. */
  shown(): string[] {
    const { examples, faces } = this.group;
    return this.all ? [...new Set([...examples, ...faces])] : examples;
  }

  /** Its picture was in sight. */
  see(face: string): void {
    this.seen.add(face);
  }

  isOn(face: string): boolean {
    return !this.off.has(face);
  }

  toggle(face: string): void {
    if (!this.off.delete(face)) this.off.add(face);
  }

  chosen(): string[] {
    return this.shown().filter((face) => this.seen.has(face) && this.isOn(face));
  }

  /** How many more of the group there are, without those the user took out. */
  rest(): number {
    return Math.max(0, this.group.size - this.chosen().length - this.off.size);
  }

  get touched(): boolean {
    return this.all || this.off.size > 0;
  }
}

interface Slot {
  /** Tells a card from all others, also after the next overview. */
  key: string;
  faces: readonly string[];
  /** What stands in its name field. */
  typed: string;
  /** A code: why the last answer failed. */
  problem: string | null;
}

export interface GroupSlot extends Slot {
  kind: "group";
  draft: GroupDraft;
}

export interface QuestionSlot extends Slot {
  kind: "question";
  question: FaceQuestion;
}

export type AnySlot = GroupSlot | QuestionSlot;

export interface Answer {
  run(): Promise<void>;
  /** Taken back with "Rückgängig". */
  faces: string[];
  /** What is told once it is stored. */
  said: string;
}

export interface BoardCore {
  overview(): Promise<PeopleOverview>;
  undo(face: string): Promise<void>;
}

export interface BoardHost {
  changed(): void;
  /** The user works on this card: it must neither change nor move. */
  isHeld(slot: AnySlot): boolean;
  told(text: string): void;
  /** The answer was not stored; its card is back. */
  failed(slot: AnySlot, code: string): void;
  /** The answer was taken back, and its card is back. */
  back(slot: AnySlot): void;
}

const ofGroup = (group: FaceGroup): GroupSlot => ({
  kind: "group", key: group.examples.join(" "), faces: group.faces, draft: new GroupDraft(group), typed: "", problem: null,
});

const ofQuestion = (question: FaceQuestion): QuestionSlot => ({
  kind: "question", key: `${question.face} ${question.person}`, faces: [question.face], question, typed: "", problem: null,
});

export class PeopleBoard {
  /** Whether there was an overview since the account opened. */
  known = false;
  persons: Person[] = [];
  ignored = 0;
  groups: GroupSlot[] = [];
  questions: QuestionSlot[] = [];
  /** A code: why the last overview could not be read. */
  failed: string | null = null;
  /** The last answer, as long as it can be taken back. */
  last: { slot: AnySlot; at: number; faces: string[]; said: string } | null = null;
  private moreGroups = 0;
  private moreQuestions = 0;
  /** The last overview, while cards held back what is new in it. */
  private latest: PeopleOverview | null = null;
  private active = false;
  /** Only the newest question counts, and none from before an answer. */
  private asked = 0;
  /** Answers that are not stored yet: an overview could or could not know them. */
  private open = 0;
  /** Counts the answers: only the newest one can be taken back. */
  private answers = 0;
  private account = 0;
  /** The cards whose answers are not stored yet, or not taken back yet. */
  private readonly away = new Set<AnySlot>();
  private readonly core: BoardCore;
  private readonly host: BoardHost;

  // Spelled out: `node --test` knows no parameter properties.
  constructor(core: BoardCore, host: BoardHost) {
    this.core = core;
    this.host = host;
  }

  /** How many wait, also those that did not come along. */
  get groupsLeft(): number {
    return this.groups.length + this.moreGroups;
  }

  get questionsLeft(): number {
    return this.questions.length + this.moreQuestions;
  }

  /** Whether a card that is not there any more never comes back. */
  isOver(slot: AnySlot): boolean {
    return !this.away.has(slot) && this.last?.slot !== slot;
  }

  /** The cards stay as they are while they are out of sight. */
  setActive(active: boolean): void {
    if (active === this.active) return;
    this.active = active;
    if (active) void this.ask();
    else this.asked++;
  }

  /** Another account is open, or none. */
  reset(): void {
    this.account++;
    this.asked++;
    this.open = 0;
    this.away.clear();
    this.known = false;
    this.persons = [];
    this.ignored = this.moreGroups = this.moreQuestions = 0;
    this.groups = [];
    this.questions = [];
    this.failed = this.last = this.latest = null;
    this.host.changed();
    if (this.active) void this.ask();
  }

  async ask(): Promise<void> {
    // The end of the last answer asks.
    if (!this.active || this.open > 0) return;
    const asked = ++this.asked;
    try {
      const overview = await this.core.overview();
      if (asked !== this.asked) return;
      this.failed = null;
      this.known = true;
      this.latest = overview;
      this.apply(overview);
    } catch (e) {
      if (asked !== this.asked) return;
      this.failed = codeOf(e);
    }
    this.host.changed();
  }

  /** The user may have let go of a card: what is new shows now. */
  release(): void {
    if (this.latest === null) return;
    this.apply(this.latest);
    this.host.changed();
  }

  private apply(overview: PeopleOverview): void {
    this.persons = overview.persons;
    this.ignored = overview.ignored;
    const holds = (slot: AnySlot) => this.host.isHeld(slot) || (slot.problem !== null && slot.problem !== "not_found");
    const asks = held(this.questions, holds);
    // The questions stand below the groups, and would move with them.
    const groups = asks > 0 ? this.groups.length : held(this.groups, holds);
    if (asks === 0) this.moreGroups = overview.more_groups;
    this.moreQuestions = overview.more_questions;
    this.groups = follow(this.groups, groups, asks > 0 ? [] : overview.groups.map(ofGroup), (slot, { draft, faces }) => {
      slot.faces = faces;
      slot.draft.group = draft.group;
    });
    this.questions = follow(this.questions, asks, overview.questions.map(ofQuestion), (slot, { question }) => {
      slot.question = question;
    });
    if (groups === 0 && asks === 0) this.latest = null;
  }

  /** The card goes at once, and comes back if the answer cannot be stored. */
  async answer(slot: AnySlot, { run, faces, said }: Answer): Promise<void> {
    const at = this.listOf(slot).indexOf(slot as never);
    if (at < 0) return;
    this.listOf(slot).splice(at, 1);
    slot.problem = null;
    this.last = null;
    const answer = ++this.answers;
    const { account } = this;
    this.away.add(slot);
    this.begin();
    this.host.changed();
    try {
      await run();
    } catch (e) {
      if (account !== this.account) return;
      slot.problem = codeOf(e);
      this.putBack(slot, at);
      this.end();
      this.host.failed(slot, slot.problem);
      return;
    }
    if (account !== this.account) return;
    this.away.delete(slot);
    if (answer === this.answers) this.last = { slot, at, faces, said };
    this.end();
    this.host.told(said);
  }

  /** Takes the last answer back; fails as its commands do. */
  async undo(said: string): Promise<void> {
    const { last, answers } = this;
    if (last === null) return;
    this.last = null;
    const { account } = this;
    this.away.add(last.slot);
    this.begin();
    this.host.changed();
    try {
      for (const face of last.faces) {
        await this.core.undo(face).catch((e: unknown) => {
          // Its photo is gone, and with it what was said of it.
          if (codeOf(e) !== "not_found") throw e;
        });
        if (account !== this.account) return;
      }
      this.putBack(last.slot, last.at);
    } catch (e) {
      if (account !== this.account) return;
      this.away.delete(last.slot);
      if (answers === this.answers) this.last = last;
      this.end();
      throw e;
    }
    this.host.back(last.slot);
    this.end();
    this.host.told(said);
  }

  /** Runs something that changes persons, or many faces at once; fails as it does. */
  async change(run: () => Promise<void>): Promise<void> {
    const { account } = this;
    this.last = null;
    this.answers++;
    this.begin();
    this.host.changed();
    try {
      await run();
    } catch (e) {
      // Nobody is there to hear of it.
      if (account === this.account) throw e;
    } finally {
      if (account === this.account) this.end();
    }
  }

  /** A person is another one now, or gone (`null`): so are the questions about them. */
  became(person: string, now: string | null): void {
    this.questions = this.questions.flatMap((slot) => {
      if (slot.question.person !== person) return [slot];
      if (now === null) return [];
      slot.question = { ...slot.question, person: now };
      slot.key = `${slot.question.face} ${now}`;
      return [slot];
    });
    this.host.changed();
  }

  private listOf(slot: AnySlot): AnySlot[] {
    return slot.kind === "group" ? this.groups : this.questions;
  }

  private putBack(slot: AnySlot, at: number): void {
    const list = this.listOf(slot);
    list.splice(Math.min(at, list.length), 0, slot);
    this.away.delete(slot);
  }

  private begin(): void {
    this.open++;
    this.asked++;
    this.latest = null;
  }

  private end(): void {
    this.open--;
    this.host.changed();
    if (this.open === 0) void this.ask();
  }
}

/** How many cards stay as they are: up to the last one that is held. */
export function held<S extends AnySlot>(slots: readonly S[], holds: (slot: S) => boolean): number {
  let stay = slots.length;
  while (stay > 0 && !holds(slots[stay - 1]!)) stay--;
  return stay;
}

/** The first `stay` cards as they are, then those of the overview; `renew`: a card that is there already gets what is new. */
function follow<S extends AnySlot>(now: S[], stay: number, fresh: S[], renew: (slot: S, fresh: S) => void): S[] {
  const kept = now.slice(0, stay);
  const taken = new Set(kept.flatMap(({ faces }) => faces));
  const known = new Map(now.slice(stay).map((slot) => [slot.key, slot]));
  const next = fresh
    // The same group, as it is by now.
    .filter(({ faces }) => !faces.some((face) => taken.has(face)))
    .map((slot) => {
      const same = known.get(slot.key);
      if (same === undefined) return slot;
      renew(same, slot);
      return same;
    });
  return [...kept, ...next];
}

function codeOf(e: unknown): string {
  const code = typeof e === "object" && e !== null ? (e as { code?: unknown }).code : null;
  return typeof code === "string" ? code : "unknown";
}
