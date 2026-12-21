// The page logic of the body data and the energy of a tour: reading typed
// kilograms, the day a weight is valid from, and the lines the page shows.
// Pure and without the DOM.

// No run-time imports, so `node --test` can load it. The texts come in as
// `Words` (the page passes `t` and the locale), so they stay in `de.ts`.

import type { BodySync, TourEnergyView, TourSums } from "./api";
import type { MessageKey } from "./i18n";

/** What the page passes in: its texts and the locale of numbers. */
export interface Words {
  say: (key: MessageKey, values?: Record<string, string | number>) => string;
  /** BCP 47 code of the shown language. */
  locale: string;
}

/** The most extra load a tour can have (`MAX_EXTRA_LOAD_G` in `core-storage`). */
const MAX_LOAD_KG = 100;

/** "64,5", "64.5" or "70" → the number; empty or anything else → `null`. */
export function parseKg(text: string): number | null {
  const trimmed = text.trim();
  // A handful of digits: longer input would be an unsafe number, and no weight needs it.
  if (!/^\d{1,6}([.,]\d{1,6})?$/.test(trimmed)) return null;
  return Number(trimmed.replace(",", "."));
}

/** The extra load typed in kg: empty → `null` (none), else grams from 0 to 100 kg, else "invalid". */
export function loadGrams(text: string): number | null | "invalid" {
  if (text.trim() === "") return null;
  const kg = parseKg(text);
  if (kg === null || kg > MAX_LOAD_KG) return "invalid";
  return Math.round(kg * 1000);
}

/** Kilograms as typed into a field: one decimal with a comma, none if it is 0 ("3", "64,5"). */
export function kgText(kg: number): string {
  const tenths = Math.round(kg * 10);
  const rest = tenths % 10;
  return rest === 0 ? String(Math.floor(tenths / 10)) : `${Math.floor(tenths / 10)},${rest}`;
}

/** Local midnight of the day of `now`: the day a changed weight is valid from. */
export function todayStartMs(now: Date): number {
  return new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
}

/** A whole number as the language writes it, e.g. "1.720". */
function whole(value: number, words: Words): string {
  return value.toLocaleString(words.locale, { maximumFractionDigits: 0 });
}

/** Rounded kcal below this show as "unter 10 kcal": the core rounds to 10, so this is a 0. */
const LEAST_KCAL = 10;

/**
 * The line "Energie" of a tour: "ca. 410 kcal · 1.720 kJ" and below it what
 * the number means; "Körperdaten fehlen", "wird berechnet" or "nicht
 * berechenbar" without a number; `null` where the tour has no such line (no
 * model, not counted). A missing number never shows as 0, a tiny one as
 * "unter 10 kcal".
 */
export function energyLine(e: TourEnergyView, words: Words): { main: string; sub: string | null } | null {
  switch (e.status) {
    case "no_model":
    case "not_counted":
      return null;
    case "no_body":
      return { main: words.say("energy.no_body"), sub: null };
    case "waiting":
      return { main: words.say("energy.waiting"), sub: null };
    case "unavailable":
      return { main: words.say("energy.unavailable"), sub: null };
    case "value":
      break;
  }
  if (e.net_kcal === null || e.net_kj === null) return { main: words.say("energy.waiting"), sub: null };
  const parts = [words.say("energy.net")];
  if (e.gross_kcal !== null) {
    parts.push(
      e.gross_kcal < LEAST_KCAL ? words.say("energy.gross.below") : words.say("energy.gross", { kcal: whole(e.gross_kcal, words) }),
    );
  }
  if (e.partial) parts.push(words.say("energy.partial"));
  return {
    main:
      e.net_kcal < LEAST_KCAL
        ? words.say("energy.below")
        : words.say("energy.value", { kcal: whole(e.net_kcal, words), kj: whole(e.net_kj, words) }),
    sub: parts.join(" · "),
  };
}

/** The net kcal of one section, "ca. 120 kcal" or "unter 10 kcal"; `null` for a rest or a section without a value. */
export function sectionEnergy(kcal: number | null | undefined, words: Words): string | null {
  if (kcal === null || kcal === undefined) return null;
  return kcal < LEAST_KCAL ? words.say("energy.below") : words.say("energy.section", { kcal: whole(kcal, words) });
}

/**
 * The value of the tile "Energie" of the statistics, the unit apart:
 * "ca. 12.400" kcal, "unter 10" kcal, or "–" without a value (never 0).
 * `kcal` is rounded by the core.
 */
export function statsEnergyValue(kcal: number | null, words: Words): { value: string; unit: string } {
  if (kcal === null) return { value: "–", unit: "" };
  if (kcal < LEAST_KCAL) return { value: words.say("statistics.tile.energy.below"), unit: "kcal" };
  return { value: words.say("statistics.tile.energy.about", { value: whole(kcal, words) }), unit: "kcal" };
}

/** The energy of a period, a sport or a bar as one text, "ca. 1.200 kcal" or "unter 10 kcal"; `null` without a value. */
export function statsEnergyText(kcal: number | null, words: Words): string | null {
  return sectionEnergy(kcal, words);
}

/**
 * The small lines under the tile "Energie": always that it is on top of the
 * basal rate; then "Körperdaten fehlen" without body data, else how many
 * tours of the period have no value ("ohne 3 Touren").
 */
export function statsEnergyNotes(sums: TourSums, body: boolean, words: Words): string[] {
  const notes = [words.say("energy.net")];
  if (!body) notes.push(words.say("energy.no_body"));
  else if (sums.energy_missing === 1) notes.push(words.say("statistics.energy.missing.one"));
  else if (sums.energy_missing > 1) {
    notes.push(words.say("statistics.energy.missing.many", { count: whole(sums.energy_missing, words) }));
  }
  return notes;
}

/** The errors of the core about the body data and the extra load that the page shows as plain text. */
const BODY_ERRORS = ["body_birth_year", "body_height", "body_weight", "body_bike", "body_extra_load", "body_damaged"] as const;
export type BodyErrorCode = (typeof BODY_ERRORS)[number];

/** The code of such an error (its text is `error.<code>`), else `null`: that error goes to the message line. */
export function bodyErrorCode(e: unknown): BodyErrorCode | null {
  if (typeof e !== "object" || e === null || !("code" in e) || !("message" in e)) return null;
  const code = (e as { code: unknown }).code;
  return BODY_ERRORS.find((known) => known === code) ?? null;
}

/** The state line of the body data; `action`: the button "Passwort eingeben" belongs to it. */
export function syncLine(sync: BodySync, words: Words): { text: string; action: boolean } {
  return { text: words.say(`body.sync.${sync}`), action: sync === "needs_password" };
}
