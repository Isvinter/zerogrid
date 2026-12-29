// The holidays a calendar can have, and the list of birthdays and own days.
// Pure and without the DOM.

// No run-time imports, so `node --test` can load it. The page hands over its
// `t` and its language once (`speakWith`), so the texts stay in `de.ts`.

import type { CalendarPreset, DayKind, Holidays, Land, NewDay, OwnDay, Regional, StoredPreset, YearMonth } from "./api";
import type { MessageKey } from "./i18n";

type Say = (key: MessageKey, values?: Record<string, string | number>) => string;
let say: Say = (key) => key;
let locale: () => string = () => "de";

export function speakWith(texts: Say, inLocale: () => string): void {
  say = texts;
  locale = inLocale;
}

// --- holidays ---------------------------------------------------------------------

/** By the alphabet (`Land::german`). */
export const LANDS: Record<Land, string> = {
  baden_wuerttemberg: "Baden-Württemberg",
  bayern: "Bayern",
  berlin: "Berlin",
  brandenburg: "Brandenburg",
  bremen: "Bremen",
  hamburg: "Hamburg",
  hessen: "Hessen",
  mecklenburg_vorpommern: "Mecklenburg-Vorpommern",
  niedersachsen: "Niedersachsen",
  nordrhein_westfalen: "Nordrhein-Westfalen",
  rheinland_pfalz: "Rheinland-Pfalz",
  saarland: "Saarland",
  sachsen: "Sachsen",
  sachsen_anhalt: "Sachsen-Anhalt",
  schleswig_holstein: "Schleswig-Holstein",
  thueringen: "Thüringen",
};

/** What holds only in parts of a Land, and whether it is ticked at first (`Land::regional`). */
export const REGIONAL: Partial<Record<Land, [Regional, boolean][]>> = {
  bayern: [
    ["mariae_himmelfahrt", true],
    ["friedensfest", false],
  ],
  sachsen: [["fronleichnam", false]],
  thueringen: [["fronleichnam", false]],
};

/** The holidays of a Land; what was not ticked or unticked by hand is as Base has it. */
export function holidaysOf(land: Land | null, chosen: ReadonlyMap<Regional, boolean>): Holidays {
  const there = land === null ? [] : (REGIONAL[land] ?? []);
  return { land, regional: there.filter(([name, first]) => chosen.get(name) ?? first).map(([name]) => name) };
}

// --- one day ------------------------------------------------------------------------

export type KindChoice = "birthday" | "yearly" | "once";

/** The fields of a day, as they were typed and chosen. */
export interface DayDraft {
  text: string;
  day: string;
  month: string;
  kind: KindChoice;
  year: string;
}
export type DayField = "text" | "day" | "month" | "year";

/** The limits of the core (`own_days.rs`). */
const MOST_TEXT = 80;
/** With a 29 February. */
const DAYS_IN = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

/** The day that was typed, or what is wrong and in which field. */
export function dayOf({ text, day, month, kind, year }: DayDraft): { day: NewDay } | { problem: MessageKey; field: DayField } {
  const kept = text.replace(/[\s\p{Cc}]+/gu, " ").trim();
  if (kept === "") return { problem: "calendars.days.wrong.text", field: "text" };
  if ([...kept].length > MOST_TEXT) return { problem: "calendars.days.wrong.long", field: "text" };
  const [d, m] = [Number(day), Number(month)];
  if (d === 0) return { problem: "calendars.days.wrong.no_day", field: "day" };
  if (m === 0) return { problem: "calendars.days.wrong.no_day", field: "month" };
  if (d > (DAYS_IN[m - 1] ?? 0)) return { problem: "calendars.days.wrong.date", field: "day" };
  const typed = year.trim();
  const known = /^\d{4}$/.test(typed) && Number(typed) >= 1900 && Number(typed) <= 2100;
  if (kind !== "yearly" && typed !== "" && !known) return { problem: "calendars.days.wrong.year", field: "year" };
  if (kind === "once" && typed === "") return { problem: "calendars.days.wrong.no_year", field: "year" };
  const of: DayKind = kind === "yearly" ? "yearly" : kind === "once" ? { once: Number(typed) } : { birthday: { born: typed === "" ? null : Number(typed) } };
  return { day: { text: kept, month: m, day: d, kind: of } };
}

/** The fields to change a day with. */
export function draftOf({ text, day, month, kind }: OwnDay): DayDraft {
  const fields = { text, day: String(day), month: String(month) };
  if (kind === "yearly") return { ...fields, kind, year: "" };
  if ("once" in kind) return { ...fields, kind: "once", year: String(kind.once) };
  return { ...fields, kind: "birthday", year: kind.birthday.born === null ? "" : String(kind.birthday.born) };
}

/** By the day in the year, then by the text. */
export const sortedDays = <D extends NewDay>(days: readonly D[]): D[] =>
  [...days].sort((a, b) => a.month - b.month || a.day - b.day || a.text.localeCompare(b.text, locale()));

/** "12. März". */
export const dateText = ({ day, month }: Pick<OwnDay, "day" | "month">): string =>
  new Intl.DateTimeFormat(locale(), { day: "numeric", month: "long", timeZone: "UTC" }).format(Date.UTC(2028, month - 1, day));

/** What kind of day it is, with its year. */
export function kindText({ kind }: Pick<OwnDay, "kind">): string {
  if (kind === "yearly") return say("calendars.days.yearly");
  if ("once" in kind) return say("calendars.days.once", { year: kind.once });
  return kind.birthday.born === null ? say("calendars.days.birthday") : say("calendars.days.birthday.born", { year: kind.birthday.born });
}

export const countText = (n: number): string => (n === 0 ? say("calendars.days.none") : say("calendars.days.count", { n }));

/** What stands on the sheet of `year` (`text_in` of the core). */
export function entryText({ text, kind }: Pick<OwnDay, "text" | "kind">, year: number): string {
  if (kind === "yearly" || "once" in kind) return text;
  const { born } = kind.birthday;
  return born !== null && born < year ? say("calendars.entry.turns", { name: text, n: year - born }) : say("calendars.entry.birthday", { name: text });
}

/** The own days on the sheet of a month; a 29 February is on the 28 in other years. */
export function daysOfMonth(days: readonly OwnDay[], [year, month]: YearMonth): { id: string; day: number; text: string }[] {
  const last = new Date(Date.UTC(year, month, 0)).getUTCDate();
  return sortedDays(days)
    .filter((day) => day.month === month && (typeof day.kind === "string" || !("once" in day.kind) || day.kind.once === year))
    .map((day) => ({ id: day.id, day: Math.min(day.day, last), text: entryText(day, year) }));
}

// --- the list -------------------------------------------------------------------------

export interface DayListCore {
  read(): Promise<StoredPreset>;
  write(preset: CalendarPreset): Promise<StoredPreset>;
  /** Something else is to be shown. */
  changed(): void;
  failed(e: unknown): void;
}

const codeOf = (e: unknown): string => String((e as { code?: unknown } | null)?.code ?? "");

/** The list of the open account and what is remembered with it. One change is stored after the other. */
export class DayList {
  private preset: StoredPreset | null = null;
  /** The code of why the list cannot be read. */
  unread: "days_damaged" | "days_newer" | null = null;
  /** Counts the accounts: nothing of one is shown to the next, nor stored for it. */
  private account = 0;
  /** Counts what makes a reading under way obsolete. */
  private reads = 0;
  private storing: Promise<unknown> = Promise.resolve();
  private readonly core: DayListCore;

  constructor(core: DayListCore) {
    this.core = core;
  }

  /** `null`: not read yet, or it cannot be read. */
  get own(): OwnDay[] | null {
    return this.preset?.own ?? null;
  }

  /** What the last calendar had; `null`: there was none yet. */
  get holidays(): Holidays | null {
    return this.preset?.holidays ?? null;
  }

  /** The list made without an account cannot be read, so it did not become this one's. */
  get leftUnread(): boolean {
    return this.preset?.left_unread ?? false;
  }

  async refresh(): Promise<void> {
    const read = ++this.reads;
    try {
      const preset = await this.core.read();
      if (read === this.reads) this.show(preset);
    } catch (e) {
      if (read !== this.reads) return;
      const code = codeOf(e);
      if (code === "days_damaged" || code === "days_newer") {
        this.preset = null;
        this.unread = code;
        this.core.changed();
      } else this.core.failed(e);
    }
  }

  /** Another account is open, or none. */
  reset(): void {
    this.account++;
    this.reads++;
    this.preset = null;
    this.unread = null;
    this.core.changed();
  }

  /** Whether `edit` of the list is stored. */
  change(edit: (own: NewDay[]) => NewDay[]): Promise<boolean> {
    return this.store(({ own, ...rest }) => ({ ...rest, own: edit(own) }));
  }

  /** Remembers what a form asked for. */
  remember(asked: Omit<CalendarPreset, "own">): Promise<boolean> {
    return this.store(({ own }) => ({ ...asked, own }));
  }

  private store(edit: (preset: CalendarPreset) => CalendarPreset): Promise<boolean> {
    const { account } = this;
    const stored = this.storing.then(async () => {
      // Never over a list that is not known.
      if (account !== this.account || this.preset === null) return false;
      const { left_unread: _, ...preset } = this.preset;
      try {
        const answer = await this.core.write(edit(preset));
        if (account !== this.account) return false;
        this.reads++;
        this.show(answer);
        return true;
      } catch (e) {
        if (account === this.account) this.core.failed(e);
        return false;
      }
    });
    this.storing = stored;
    return stored;
  }

  private show(preset: StoredPreset): void {
    this.preset = preset;
    this.unread = null;
    this.core.changed();
  }
}
