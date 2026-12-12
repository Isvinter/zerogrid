/**
 * Which tours were taken over from a message without all of their photos and
 * notes, on this computer: the core says once what was missing, and the
 * conversation goes on saying it. Keyed by the own tour, so an account sees
 * only its own.
 */
import { api } from "./api";
import type { PartlyTaken } from "./messages-logic";

const KEY = "outdoor.takeovers";

function read(): Record<string, PartlyTaken> {
  try {
    const value: unknown = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    return typeof value === "object" && value !== null ? (value as Record<string, PartlyTaken>) : {};
  } catch {
    return {};
  }
}

export function partlyTaken(tour: string): PartlyTaken | undefined {
  const kept = read();
  return Object.hasOwn(kept, tour) ? kept[tour] : undefined;
}

/** `null`: nothing is missing any more. A storage that takes nothing is no error: only the hint is lost. */
export function keepPartlyTaken(tour: string, state: PartlyTaken | null): void {
  const { [tour]: _, ...others } = read();
  try {
    localStorage.setItem(KEY, JSON.stringify(state === null ? others : { ...others, [tour]: state }));
  } catch (e) {
    api.log("error", `takeovers: ${String(e)}`);
  }
}
