// The page logic of the gear area: reading typed numbers and ordering what the
// page shows. Pure and without the DOM; texts are looked up by the page.

// No run-time imports, so `node --test` can load it: the lists of categories and
// sports live here and `api.ts` re-exports them.

import type { Conditions, GearCategory, PackSport } from "./api";
import type { MessageKey } from "./i18n";

export const GEAR_CATEGORIES: GearCategory[] = [
  "clothing",
  "shoes",
  "safety",
  "sport_gear",
  "tools",
  "tech",
  "overnight",
  "food",
  "other",
];
export const PACK_SPORTS: PackSport[] = ["road_bike", "trekking", "mtb", "longboard", "hike", "ski_tour"];

/** "310 g" below 1 kg, else "7,4 kg" with one decimal (rounded in whole grams, half up). */
export function weight(grams: number): string {
  if (grams < 1000) return `${grams} g`;
  const tenths = Math.round(grams / 100);
  return `${Math.floor(tenths / 10)},${tenths % 10} kg`;
}

/** At most nine digits: longer input would become an unsafe number or Infinity. */
function parseDigits(text: string): number | null | "invalid" {
  const trimmed = text.trim();
  if (trimmed === "") return null;
  return /^\d{1,9}$/.test(trimmed) ? Number(trimmed) : "invalid";
}

/** Grams typed by hand: "" → null (no weight); digits → that number; anything else → "invalid". */
export function parseGrams(text: string): number | null | "invalid" {
  return parseDigits(text);
}

/** Whole number typed by hand, for count and elevation: "" → null; digits → number; else "invalid". */
export function parseWhole(text: string): number | null | "invalid" {
  return parseDigits(text);
}

/** Gear grouped by category in the order of GEAR_CATEGORIES; empty categories left out. */
export function byCategory<T extends { category: GearCategory }>(gear: T[]): { category: GearCategory; gear: T[] }[] {
  return GEAR_CATEGORIES.map((category) => ({ category, gear: gear.filter((g) => g.category === category) })).filter(
    (group) => group.gear.length > 0,
  );
}

/** What a module's conditions say, as message keys with values, in fixed order: sports, duration, elevation; manual-only alone; none → "always". */
export function conditionParts(c: Conditions): { key: MessageKey; value?: string }[] {
  if (c.manual_only) return [{ key: "gear.condition.manual" }];
  const parts: { key: MessageKey; value?: string }[] = PACK_SPORTS.filter((s) => c.sports.includes(s)).map((s) => ({
    key: `gear.sport.${s}` as const,
  }));
  if (c.duration === "multi_day") parts.push({ key: "gear.condition.multi_day" });
  if (c.duration === "tent") parts.push({ key: "gear.condition.tent" });
  if (c.min_ele_m !== null) parts.push({ key: "gear.condition.elevation", value: String(c.min_ele_m) });
  return parts.length > 0 ? parts : [{ key: "gear.condition.always" }];
}

/** The "ohne: a, b und 5 weitere" names: at most `limit` names and the count of the rest. */
export function missingShown(missing: string[], limit: number): { names: string[]; more: number } {
  return { names: missing.slice(0, limit), more: Math.max(0, missing.length - limit) };
}

/** The input errors of the core that the forms show as plain text, by code. */
const PACK_ERRORS = ["pack_name_empty", "pack_name_long", "pack_weight", "pack_count", "pack_elevation", "pack_too_many"];

/** The text key of an input error of the core (`pack_*`), else `null`: that error goes to the message line. */
export function packErrorKey(e: unknown): MessageKey | null {
  if (typeof e !== "object" || e === null || !("code" in e) || !("message" in e)) return null;
  const code = (e as { code: unknown }).code;
  return typeof code === "string" && PACK_ERRORS.includes(code) ? (`error.${code}` as MessageKey) : null;
}

/** What the packing list does after a failed step, see `stepFailure`. */
export type StepFailure = "leave" | "unreadable" | "reread" | "message_reread" | "message";

/**
 * After a failed step of the packing list, by the error code and whether the
 * step was a write: a read that finds no route leaves (the route is gone); a
 * write that finds nothing (route or gear) and an error its caller shows at a
 * field read the list again without a message; an unreadable list shows that;
 * any other error goes to the message line, after a write followed by one read.
 * A read is never followed by another read, so a failing one cannot loop.
 */
export function stepFailure(code: string | null, write: boolean, shownByCaller: boolean): StepFailure {
  if (code === "pack_list_unreadable") return "unreadable";
  if (!write) return code === "not_found" ? "leave" : "message";
  if (code === "not_found" || shownByCaller) return "reread";
  return "message_reread";
}

/**
 * Runs writes one after another and shows only the answer of the last one
 * asked: a step starts when the one before it has ended, and an answer that a
 * later step will replace is dropped. A failing step calls `fail` and the next
 * ones run all the same.
 */
export class Steps<T> {
  private readonly show: (value: T) => void;
  private readonly fail: (e: unknown) => void;
  private queue: Promise<void> = Promise.resolve();
  private asked = 0;

  constructor(show: (value: T) => void, fail: (e: unknown) => void) {
    this.show = show;
    this.fail = fail;
  }

  /** Resolves when the step has ended, shown or not; never rejects. */
  run(step: () => Promise<T>): Promise<void> {
    const number = ++this.asked;
    this.queue = this.queue
      .then(async () => {
        try {
          const value = await step();
          if (number === this.asked) this.show(value);
        } catch (e) {
          this.fail(e);
        }
      })
      // A `show` or `fail` that throws must not stop the steps after it.
      .catch(() => undefined);
    return this.queue;
  }
}
