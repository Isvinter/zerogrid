// What the search for photos and the labelling of photos say and decide. Pure
// and without the DOM.

// No run-time imports, so `node --test` can load it. The page hands over its
// `t` and its locale once (`speakWith`), so the texts stay in `de.ts`.

import type { LabelProgress, LabelState, PhotoLabel } from "./api";
import type { MessageKey } from "./i18n";

type Say = (key: MessageKey, values?: Record<string, string | number>) => string;
let say: Say = (key) => key;
let locale: () => string = () => "de";

export function speakWith(texts: Say, inLocale: () => string = locale): void {
  say = texts;
  locale = inLocale;
}

const whole = (n: number): string => n.toLocaleString(locale(), { maximumFractionDigits: 0 });

/** What somebody looks for; `shows`: the stored name of a kind, `null` for all. */
export type Query = { text: string; shows: string | null };

/** The kinds to choose from. "Sonstiges" is none: nobody looks for it. */
export const KINDS: { shows: string | null; label: MessageKey }[] = [
  { shows: null, label: "labels.shows.all" },
  { shows: "landscape", label: "labels.shows.landscape" },
  { shows: "people", label: "labels.shows.people" },
  { shows: "lodging", label: "labels.shows.lodging" },
  { shows: "building", label: "labels.shows.building" },
  { shows: "detail", label: "labels.shows.detail" },
];

/** Whether it looks for anything: signs alone do not, as for `Search` in `core-book`. */
export const looksFor = ({ text, shows }: Query): boolean => shows !== null || /[\p{L}\p{N}]/u.test(text);

/** The line below the photos; `found` `null`: nothing is looked for. */
export function countLine(found: number | null, all: number, unlabelled: number): string {
  const open = unlabelled === 0 ? "" : say("labels.open", { n: whole(unlabelled) });
  if (found === null) return open;
  // A sentence of its own, so no dot between.
  if (found === 0) return [say("labels.found.none"), open].filter((part) => part).join(" ");
  return [say("labels.found", { found: whole(found), all: whole(all) }), open].filter((part) => part).join(" · ");
}

export interface FinderCounts {
  /** How many photos fit; `null`: nothing is looked for, or there is no answer yet. */
  found: number | null;
  /** Something is looked for in all tours, also before the answer. */
  asked?: boolean;
  /** All photos there are to choose from. */
  all: number;
  /** Without a label. */
  unlabelled: number;
  /** Some of those could get one. */
  can: boolean;
  /** There are labels or names to look among. */
  searchable: boolean;
  /** The search goes over all tours. */
  everywhere: boolean;
}

/** The line above photos, and the button that labels the rest, if there is any. */
export function finderLine({ found, asked, all, unlabelled, can, searchable, everywhere }: FinderCounts): { text: string; start: string | null } {
  if (everywhere && found === null) return { text: asked ? "" : say("labels.everywhere.empty"), start: null };
  const start = everywhere ? "labels.start.all" : searchable ? "labels.start.rest" : "labels.start";
  return { text: searchable ? countLine(found, all, unlabelled) : "", start: can ? say(start) : null };
}

/** So many hits of all tours are shown at first, and with each "Mehr zeigen". */
export const HITS_STEP = 60;

export const shownHits = <T>(found: T[], limit: number): { hits: T[]; more: boolean } => ({
  hits: found.slice(0, limit),
  more: found.length > limit,
});

/** The line of "Einstellungen → Kreativ". */
export const openLine = ({ labelled, unlabelled }: { labelled: number; unlabelled: number }): string =>
  say("labels.all", { labelled: whole(labelled), all: whole(labelled + unlabelled) });

/** How far a run is; `null`: it is not known yet, the model is being looked for. */
export function runLine(running: LabelProgress | null): string {
  if (running === null) return say("labels.starting");
  const { done, total, waiting } = running;
  return say(waiting ? "labels.waiting" : "labels.running", { done: whole(done), total: whole(total) });
}

/** Why the last run ended early or could not begin. */
export function problemLine(code: string): string {
  switch (code) {
    case "ollama_silent":
    case "ollama_old":
    case "ollama_error":
    case "not_here":
    case "no_model":
    case "folder_away":
      return say(`labels.problem.${code}`);
    case "model_gone":
      return say("books.halted.model_gone");
    default:
      return say("labels.problem.other");
  }
}

/** Problems of Ollama or a model: what to do about them is found in "Einstellungen → Kreativ". */
export const MODEL_PROBLEMS: readonly string[] = ["ollama_silent", "ollama_old", "ollama_error", "not_here", "no_model", "model_gone"];

/** Which problem of the run a line tells, if any. */
export function shownProblem({ problem, runs, start, away, library }: {
  problem: string | null;
  runs: boolean;
  /** The button of the line; `null`: nothing is left to label. */
  start: string | null;
  /** There are photos without a label whose folders are not connected. */
  away: boolean;
  /** The line stands for the photos of folders too. */
  library: boolean;
}): string | null {
  if (problem === null || runs) return null;
  if (problem === "folder_away") return library && away ? problem : null;
  return start === null ? null : problem;
}

/** What a line about labels shows. */
export interface LineShown {
  /** Tells one search from another; empty: nothing is looked for. */
  query: string;
  text: string;
  problem: string | null;
  runs: boolean;
  /** There are photos left to label. */
  open: boolean;
}

/**
 * What a screen reader says once the line shows `now`; `null`: nothing. A run
 * changes the line every few seconds, so only what the user waits for is said:
 * what a search found, a problem, and the end of the run.
 */
export function spoken(before: LineShown | null, now: LineShown): string | null {
  // It comes into sight, and is read like everything else there.
  if (before === null) return null;
  if (now.problem !== null && now.problem !== before.problem) return problemLine(now.problem);
  if (now.query !== before.query && now.text !== "") return now.text;
  if (!before.runs || now.runs || now.problem !== null) return null;
  return now.open ? [say("labels.over"), now.text].filter((part) => part).join(" ") : say("labels.done");
}

/** Does something a while after the last key press. */
export class Typed {
  private timer: ReturnType<typeof setTimeout> | undefined;
  private readonly waitMs: number;
  private readonly run: () => void;

  // Spelled out: `node --test` knows no parameter properties.
  constructor(waitMs: number, run: () => void) {
    this.waitMs = waitMs;
    this.run = run;
  }

  later(): void {
    this.drop();
    this.timer = setTimeout(this.run, this.waitMs);
  }

  now(): void {
    this.drop();
    this.run();
  }

  drop(): void {
    clearTimeout(this.timer);
  }
}

/** `T`: what is asked about a photo, as a rule its label. */
export interface ShownLabelHost<T = PhotoLabel> {
  ask(photo: string): Promise<T | null>;
  /** Another photo is in sight: what is shown is not its label. */
  wait(): void;
  /** `other`: of another photo than the last one. */
  show(label: T | null, other: boolean): void;
}

/** The label of the one photo in sight: answers about others are dropped. */
export class ShownLabel<T = PhotoLabel> {
  private photo: string | null = null;
  private asked = 0;
  /** What is shown, to compare; `null`: nothing of this photo yet. */
  private shown: string | null = null;
  private readonly host: ShownLabelHost<T>;

  constructor(host: ShownLabelHost<T>) {
    this.host = host;
  }

  /** `photo` is in sight now; `null`: none is. */
  of(photo: string | null): void {
    if (photo === this.photo) {
      this.again();
      return;
    }
    this.photo = photo;
    this.shown = null;
    if (photo === null) {
      this.asked++;
      this.host.show(null, true);
      return;
    }
    this.host.wait();
    this.again();
  }

  /** It may have a label by now, or no longer. */
  again(): void {
    if (this.photo === null) return;
    const asked = ++this.asked;
    const told = (label: T | null) => {
      const now = JSON.stringify(label);
      if (asked !== this.asked || now === this.shown) return;
      const other = this.shown === null;
      this.shown = now;
      this.host.show(label, other);
    };
    // The photo is what matters: without its label nothing is said.
    this.host.ask(this.photo).then(told, () => told(null));
  }
}

/** What is known of the labels: of the open tour, or of all tours. */
export interface Known extends LabelState {
  everywhere: boolean;
  /** There are labels to look among, if only those of other tours, or names. */
  searchable: boolean;
}

export interface KnownHost {
  /** The switch "alle Touren", as it is now. */
  everywhere(): boolean;
  /** The labels of all tours, or of the open one; `null`: another account is open by now. */
  read(all: boolean): Promise<LabelState | null>;
  /** No other look began since. */
  newest(): boolean;
  /** Whether anybody has a name: the search finds those too. */
  named(): Promise<boolean>;
  /** Whether other tours have labels; `null`: not asked since this tour was opened. */
  others: { elsewhere: boolean | null };
}

/** Whether anybody has a name. It is counted once, until `forget`. */
export class NamedPersons {
  private known: boolean | null = null;
  private turn = 0;
  private readonly count: () => Promise<number>;

  constructor(count: () => Promise<number>) {
    this.count = count;
  }

  /** Persons that cannot be counted are none. */
  async any(): Promise<boolean> {
    if (this.known !== null) return this.known;
    const { turn } = this;
    const persons = await this.count().catch(() => null);
    if (persons !== null && turn === this.turn) this.known = persons > 0;
    return persons !== null && persons > 0;
  }

  /** There may be others by now. */
  forget(): void {
    this.turn++;
    this.known = null;
  }
}

/**
 * Reads the labels for where the search goes; `null`: the answer does not
 * count any more. If the switch changed meanwhile it reads again, instead of
 * leaving that to another look: this one may be what tells the end of a run.
 */
export async function readKnown(host: KnownHost): Promise<Known | null> {
  const { others } = host;
  for (;;) {
    const everywhere = host.everywhere();
    const state = await host.read(everywhere);
    if (state === null || !host.newest()) return null;
    if (host.everywhere() !== everywhere) continue;
    let named = false;
    if (!everywhere && state.labelled === 0) {
      named = await host.named();
      if (!host.newest()) return null;
      if (host.everywhere() !== everywhere) continue;
    }
    if (!everywhere && state.labelled === 0 && !named && others.elsewhere === null) {
      const all = await host.read(true);
      if (all === null || !host.newest()) return null;
      others.elsewhere = all.labelled > 0;
      if (host.everywhere() !== everywhere) continue;
    }
    return { ...state, everywhere, searchable: everywhere || state.labelled > 0 || named || others.elsewhere === true };
  }
}
