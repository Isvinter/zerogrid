// What the area "Kreativ" says and decides. Pure and without the DOM.

// No run-time imports, so `node --test` can load it. The page hands over its
// `t` once (`speakWith`), so the texts stay in `de.ts`.

import type { BookCheck, BookEntry, BookModels, BookStage, RunningBook } from "./api";
import type { MessageKey } from "./i18n";

type Say = (key: MessageKey, values?: Record<string, string | number>) => string;
let say: Say = (key) => key;

export function speakWith(texts: Say): void {
  say = texts;
}

/** Where Ollama listens by itself (`DEFAULT_ADDRESS` in `ollama-model`). */
export const DEFAULT_ADDRESS = "http://127.0.0.1:11434";

/** Longer names are cut: with the ending they stay below the limit of every file system. */
const MAX_NAME = 80;

/** `total` is 0 while it is not known yet. */
export function progressText(stage: string, done: number, total: number): string {
  switch (stage) {
    case "speech":
      // A single note can take minutes: the one under way is named, not the ones done.
      return total === 1
        ? say("books.progress.speech.one")
        : say("books.progress.speech", { done: Math.min(done + 1, total), total });
    case "photos":
      return total === 0 ? say("books.progress.tours") : say("books.progress.photos", { done, total });
    case "judge":
    case "captions":
    case "texts":
    case "pages":
      return say(`books.progress.${stage}`);
    default:
      return say("books.progress.other");
  }
}

/** The file name offered for a book, without signs some file system refuses. */
export function defaultPath(title: string): string {
  const name = Array.from(title.replace(/[\p{C}/\\:*?"<>|]+/gu, " ").replace(/\s+/g, " "))
    .slice(0, MAX_NAME)
    .join("")
    // A dot in front hides a file, one at the end is lost on Windows.
    .replace(/^[\s.]+|[\s.]+$/g, "");
  return `${name || say("books.file")}.pdf`;
}

/** What a book of the ticked tours can be; `offerPlain`: no model can help. */
export function startState(check: BookCheck): { can: boolean; hints: string[]; offerPlain: boolean } {
  const { photos, notes, untranscribed, speech_ready, models } = check;
  const heard = speech_ready ? untranscribed : 0;
  const can = photos + notes + heard > 0;
  const offerPlain = models.used.judge === null && models.used.writer === null;
  const hints: string[] = [];
  if (!can) hints.push(say("books.new.nothing"));
  if (untranscribed > heard) {
    hints.push(untranscribed === 1 ? say("books.new.unheard.one") : say("books.new.unheard", { n: untranscribed }));
  }
  if (can && models.problem !== null) hints.push(problemText(models));
  return { can, hints, offerPlain };
}

/** What becomes of an empty title: the plain one in the field, unless a model writes one. */
export function titleHint(check: BookCheck, tours: string[]): string {
  // The name somebody gave the only tour is kept.
  const given = tours.length === 1 && tours[0]?.trim() === check.title;
  return say(given || check.models.used.writer === null ? "books.new.title.plain" : "books.new.title.written");
}

/** Why the models are not as they should be, and what that means. */
function problemText(models: BookModels): string {
  const { judge, writer } = models.used;
  switch (models.problem) {
    case "model_missing":
      return say("books.models.missing");
    case "no_model":
      if (judge !== null) return say("books.models.no_writer");
      return say(writer !== null ? "books.models.no_judge" : "books.models.none");
    case "ollama_silent":
    case "ollama_old":
    case "not_here":
      return say(`books.models.${models.problem}`);
    default:
      return say("books.models.ollama_error");
  }
}

/** The models in a line; `ok`: at least one can help. */
export function modelsLine(models: BookModels): { ok: boolean; text: string } {
  const { judge, writer } = models.used;
  const names = [
    judge === null ? null : say("books.models.judge", { name: judge }),
    writer === null ? null : say("books.models.writer", { name: writer }),
  ].filter((name) => name !== null);
  const used = names.length === 0 ? [] : [`${names.join(", ")}.`];
  const problem = models.problem === null ? [] : [problemText(models)];
  return { ok: names.length > 0, text: [...problem, ...used].join(" ") };
}

export type Role = "judge" | "writer";

/** The choice of a model for `role`; the value "" leaves it to Base. */
export function modelOptions(models: BookModels, role: Role): { value: string; label: string }[] {
  const suggested = models.suggested[role];
  const chosen = models.chosen[role];
  const names = models.choices[role].map((choice) => choice.name);
  return [
    { value: "", label: suggested === null ? say("books.models.auto") : say("books.models.auto_name", { name: suggested }) },
    ...names.map((name) => ({ value: name, label: name })),
    // Without its line the choice would look like another one.
    ...(chosen !== null && !names.includes(chosen) ? [{ value: chosen, label: say("books.models.gone", { name: chosen }) }] : []),
  ];
}

/** The typed address, or `null` for the usual one. */
export function addressToStore(typed: string): string | null {
  const address = typed.trim();
  return address.replace(/\/+$/, "") === DEFAULT_ADDRESS || address === "" ? null : address;
}

/** What the user changed on "Einstellungen → Kreativ"; a model "" leaves it to Base. */
export interface ModelsEdit {
  address?: string;
  judge?: string;
  writer?: string;
}

/** The values to store after `edit`: all three go together, so the others are those last read. */
export function modelsToStore(known: BookModels, edit: ModelsEdit): Record<"address" | Role, string | null> {
  const model = (role: Role) => {
    const chosen = edit[role];
    return chosen === undefined ? known.chosen[role] : chosen || null;
  };
  return { address: addressToStore(edit.address ?? known.address), judge: model("judge"), writer: model("writer") };
}

/** How far a book is: `seen` if it was told while `read` was still being read, and is of the same book. */
export function newerRunning(read: RunningBook | null, seen: RunningBook | null, toldSince: boolean): RunningBook | null {
  return toldSince && read !== null && read.book === seen?.book ? seen : read;
}

export type BookKind = "running" | "finished" | "halted" | "unreadable";

/** What can be done with a book; of an unreadable one only its deletion. */
export function kindOf(entry: BookEntry, running: RunningBook | null): BookKind {
  if (running?.book === entry.id) return "running";
  if (entry.stage === null || entry.damaged) return "unreadable";
  return entry.stage === "finished" ? "finished" : "halted";
}

/** Why a book waits; `remarks` are those of the core, the reason first. */
export function haltText(stage: BookStage, remarks: string[]): string {
  if (stage === "stopped") return say("books.halted.stopped");
  return remarks[0] ?? say(stage === "model_gone" ? "books.halted.model_gone" : "books.halted.failed");
}
