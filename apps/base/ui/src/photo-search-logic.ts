// What the search for photos and the labelling of photos say and decide. Pure
// and without the DOM.

// No run-time imports, so `node --test` can load it. The page hands over its
// `t` once (`speakWith`), so the texts stay in `de.ts`.

import type { LabelProgress, PhotoLabel } from "./api";
import type { MessageKey } from "./i18n";

type Say = (key: MessageKey, values?: Record<string, string | number>) => string;
let say: Say = (key) => key;

export function speakWith(texts: Say): void {
  say = texts;
}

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
  const open = unlabelled === 0 ? "" : say("labels.open", { n: unlabelled });
  if (found === null) return open;
  // A sentence of its own, so no dot between.
  if (found === 0) return [say("labels.found.none"), open].filter((part) => part).join(" ");
  return [say("labels.found", { found, all }), open].filter((part) => part).join(" · ");
}

/** The line of "Einstellungen → Kreativ". */
export const openLine = ({ labelled, unlabelled }: { labelled: number; unlabelled: number }): string =>
  say("labels.all", { labelled, all: labelled + unlabelled });

/** How far a run is; `null`: it is not known yet, the model is being looked for. */
export function runLine(running: LabelProgress | null): string {
  if (running === null) return say("labels.starting");
  const { done, total, waiting } = running;
  return say(waiting ? "labels.waiting" : "labels.running", { done, total });
}

/** Why the last run ended early or could not begin. */
export function problemLine(code: string): string {
  switch (code) {
    case "ollama_silent":
    case "ollama_old":
    case "ollama_error":
    case "not_here":
    case "no_model":
      return say(`labels.problem.${code}`);
    case "model_gone":
      return say("books.halted.model_gone");
    default:
      return say("labels.problem.other");
  }
}

/** Whether what to do about the problem is found in "Einstellungen → Kreativ". */
export const isOfModels = (code: string): boolean => problemLine(code) !== say("labels.problem.other");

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

export interface ShownLabelHost {
  ask(photo: string): Promise<PhotoLabel | null>;
  /** Another photo is in sight: what is shown is not its label. */
  wait(): void;
  show(label: PhotoLabel | null): void;
}

/** The label of the one photo in sight: answers about others are dropped. */
export class ShownLabel {
  private photo: string | null = null;
  private asked = 0;
  private readonly host: ShownLabelHost;

  constructor(host: ShownLabelHost) {
    this.host = host;
  }

  /** `photo` is in sight now; `null`: none is. */
  of(photo: string | null): void {
    if (photo === this.photo) {
      this.again();
      return;
    }
    this.photo = photo;
    if (photo === null) {
      this.asked++;
      this.host.show(null);
      return;
    }
    this.host.wait();
    this.again();
  }

  /** It may have a label by now, or no longer. */
  again(): void {
    if (this.photo === null) return;
    const asked = ++this.asked;
    const told = (label: PhotoLabel | null) => {
      if (asked === this.asked) this.host.show(label);
    };
    // The photo is what matters: without its label nothing is said.
    this.host.ask(this.photo).then(told, () => told(null));
  }
}
