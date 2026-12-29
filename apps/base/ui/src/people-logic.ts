// What "Personen" says, and which names it suggests. Pure and without the DOM.

// No run-time imports, so `node --test` can load it. The page hands over its
// `t` and its locale once (`speakWith`), so the texts stay in `de.ts`.

import type { FacesState } from "./api";
import type { MessageKey } from "./i18n";

type Say = (key: MessageKey, values?: Record<string, string | number>) => string;
let say: Say = (key) => key;
let locale: () => string = () => "de";

export function speakWith(texts: Say, inLocale: () => string): void {
  say = texts;
  locale = inLocale;
}

const whole = (n: number): string => n.toLocaleString(locale(), { maximumFractionDigits: 0 });

/** The text of a key that ends in `.one` or `.many`. */
export const countedLine = (key: string, n: number, values: Record<string, string> = {}): string =>
  say(`${key}.${n === 1 ? "one" : "many"}` as MessageKey, { n: whole(n), ...values });

// --- names --------------------------------------------------------------------

/** As in `photo-library`: a name has 1 to 60 characters. */
export const MOST_NAME_CHARS = 60;
const MOST_SUGGESTED = 8;

/** Somebody with a name. */
export interface Known {
  id: string;
  name: string;
}

/** A name as it is compared, as `photo-library` does it: without case, needless spaces and what nobody sees. */
const folded = (name: string): string =>
  name
    .replace(/[\u00ad\u200b-\u200f\u202a-\u202e\u2060-\u2069\ufeff]/g, "")
    .normalize("NFC")
    .toLowerCase()
    .normalize("NFC")
    .trim()
    .replace(/\s+/g, " ");

/** Whether one of the words of a name begins with what was typed, or what was typed goes on from there. */
function fits(name: string, typed: string): boolean {
  for (let at = name.indexOf(typed); at >= 0; at = name.indexOf(typed, at + 1)) {
    if (at === 0 || !/[\p{L}\p{N}\p{M}]/u.test(name[at - 1]!)) return true;
  }
  return false;
}

/** Those whose name fits what was typed: first those that begin with it. `all`: without anything typed, everybody. */
export function suggest<P extends Known>(persons: readonly P[], typed: string, all = false): P[] {
  const wanted = folded(typed);
  if (wanted === "") return all ? [...persons] : [];
  const fitting = persons.map((person) => ({ person, name: folded(person.name) })).filter(({ name }) => fits(name, wanted));
  const begins = fitting.filter(({ name }) => name.startsWith(wanted));
  const others = fitting.filter(({ name }) => !name.startsWith(wanted));
  return [...begins, ...others].slice(0, MOST_SUGGESTED).map(({ person }) => person);
}

/** Who has this name, however it is written; `but`: not this one. */
export const personNamed = <P extends Known>(persons: readonly P[], name: string, but?: string): P | null =>
  persons.find((person) => person.id !== but && folded(person.name) === folded(name)) ?? null;

/** Why this is no name; `null`: it is one. */
export function nameProblem(typed: string): MessageKey | null {
  if (folded(typed) === "") return "people.name.empty";
  return [...typed.trim().replace(/\s+/g, " ")].length > MOST_NAME_CHARS ? "people.name.long" : null;
}

// --- cards --------------------------------------------------------------------

/** "12 Gesichter ausgewählt. 36 weitere, ähnliche ordnet Base selbst zu." */
export function groupLine(chosen: number, rest: number): string {
  if (chosen === 0) return say("people.chosen.none");
  const line = countedLine("people.chosen", chosen);
  return rest === 0 ? line : `${line} ${countedLine("people.rest", rest)}`;
}

export const leftLine = (n: number): string => say("people.left", { n: whole(n) });
export const saidNamed = (name: string, faces: number): string => countedLine("people.said.named", faces, { name });
export const saidIgnored = (faces: number): string => countedLine("people.said.ignored", faces);
export const ignoredLine = (faces: number): string => countedLine("people.ignored", faces);

// --- the search for faces -----------------------------------------------------

/** Codes with a text of their own (`error.<code>`), which says all there is. */
export const PEOPLE_CODES = [
  "person_name",
  "faces_off",
  "faces_failed",
  "faces_model_missing",
  "faces_model_broken",
  "faces_model_unreadable",
  "faces_model_download",
  "faces_model_space",
  "faces_model_write",
  "no_face",
  "no_picture",
  "photo_large",
  "faces_photo",
  "look_again",
  "too_many_photos",
] as const;
/** Those that others have too. */
const OTHER_CODES = ["library_broken", "library_newer", "library_unavailable", "not_found", "storage", "file_away", "picture_tool"] as const;

/** The text of a code; `other` for one without. */
export function peopleProblem(code: string, other: MessageKey = "people.problem.other"): string {
  if (code === "folder_away") return say("people.problem.folder_away");
  const known = [...PEOPLE_CODES, ...OTHER_CODES].find((own) => own === code);
  return say(known ? `error.${known}` : other);
}

/** What a button of the search does. */
export type Act = "load" | "on" | "cancel" | "stop" | "go_on";

/** What stands in place of the cards while there is nobody and nothing to ask; `any`: there is. */
export function introOf(state: FacesState | null, any: boolean): { text: string; act: Act | null } | null {
  if (state === null || any) return null;
  if (state.model === "loading") return { text: say("people.intro.loading"), act: null };
  if (state.model !== "ready") return { text: say("people.intro.about"), act: "load" };
  if (!state.on) return { text: say("people.intro.about"), act: "on" };
  if (state.running !== null) return { text: say("people.intro.running"), act: null };
  return { text: say(state.paused ? "people.intro.paused" : "people.intro.nothing"), act: null };
}

export interface Side {
  text: string;
  /** `total` 0: it is not known how far it is. */
  bar: { done: number; total: number } | null;
  act: Act | null;
  /** Empty: none. */
  problem: string;
  hasSwitch: boolean;
}

/**
 * What the sidebar says of the search; `any`: persons are known, or there is something to ask. `failed`: why the state
 * could not be read, so that `state` is an older one, or none.
 */
export function sideOf(state: FacesState | null, any: boolean, failed: string | null = null): Side | null {
  // Without an account the sign-in page covers it.
  if (failed === null || failed === "not_signed_in") return state && sideOfState(state, any);
  // "Datenbankfehler" alone does not say of what.
  const problem = failed === "storage" ? say("people.problem.state") : peopleProblem(failed, "people.problem.state");
  const nothing: Side = { text: "", bar: null, act: null, problem: "", hasSwitch: false };
  return { ...(state === null ? nothing : sideOfState(state, any)), problem };
}

function sideOfState(state: FacesState, any: boolean): Side {
  const { model, on, running, paused } = state;
  const side: Side = { text: "", bar: null, act: null, problem: "", hasSwitch: any || model === "ready" };
  if (model === "loading") {
    const done = state.fraction ?? 0;
    return { ...side, text: say("people.run.loading", { percent: Math.floor(done * 100) }), bar: { done, total: 1 }, act: "cancel" };
  }
  if (running !== null) {
    const text = running.total === 0 ? say("people.run.looking") : say("people.run.running", { done: whole(running.done), total: whole(running.total) });
    return { ...side, text, bar: running, act: "stop" };
  }
  // The introduction has the button then, and its text says the rest.
  const problem = state.problem ?? (model === "broken" ? "faces_model_broken" : null);
  if (model !== "ready") {
    if (any && !on) return side;
    const told = { ...side, problem: problem === null ? "" : peopleProblem(problem) };
    return any ? { ...told, text: say("people.run.no_model"), act: "load" } : told;
  }
  if (!on) return side;
  if (paused) return { ...side, text: say("people.run.paused"), act: "go_on" };
  if (problem === null) return { ...side, text: say("people.run.idle") };
  return { ...side, problem: peopleProblem(problem), act: problem === "folder_away" ? null : "go_on" };
}

/** The value of the row "Personen" in "Einstellungen". */
export function rowLine(state: FacesState | null, failed: string | null = null): string {
  if (failed !== null && failed !== "not_signed_in") return say("people.row.failed");
  if (state === null) return "";
  if (!state.on) return say("people.row.off");
  return say(state.model === "missing" || state.model === "broken" ? "people.row.no_model" : "people.row.on");
}

/** Where a key leads from the tab `at` of `all`; `null`: it is no key of the tabs. */
export function tabAfter(key: string, at: number, all: number): number | null {
  if (key === "ArrowRight") return (at + 1) % all;
  if (key === "ArrowLeft") return (at - 1 + all) % all;
  if (key === "Home") return 0;
  return key === "End" ? all - 1 : null;
}

/** The state of the search for the open account: read, or told while it runs. */
export class FacesWatch {
  state: FacesState | null = null;
  /** A code: why it could not be read. */
  failed: string | null = null;
  /** What is told is newer than what was asked for before. */
  private asked = 0;
  private readonly read: () => Promise<FacesState>;
  private readonly changed: () => void;

  constructor(read: () => Promise<FacesState>, changed: () => void) {
    this.read = read;
    this.changed = changed;
  }

  async refresh(): Promise<void> {
    const asked = ++this.asked;
    try {
      const state = await this.read();
      if (asked === this.asked) this.told(state);
    } catch (e) {
      if (asked !== this.asked) return;
      this.failed = codeOf(e);
      this.changed();
    }
  }

  /** `faces:run`. */
  told(state: FacesState): void {
    this.asked++;
    this.state = state;
    this.failed = null;
    this.changed();
  }

  /** Another account is open, or none. */
  reset(): void {
    this.asked++;
    this.state = this.failed = null;
    this.changed();
  }
}

function codeOf(e: unknown): string {
  const code = typeof e === "object" && e !== null ? (e as { code?: unknown }).code : null;
  return typeof code === "string" ? code : "unknown";
}
