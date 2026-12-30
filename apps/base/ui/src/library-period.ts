/** The period to look for photos in: from a year to a year, and one month of all of them. In "Alle Fotos", and where another photo for a calendar is chosen. */
import type { LibraryQuery } from "./api";
import { field, make } from "./gear-form";
import { t } from "./i18n";
import { monthNames, yearOptions, yearsOf } from "./library-logic";

export class LibraryPeriod {
  readonly el = make("div", "library-period");
  private readonly from: HTMLSelectElement;
  private readonly to: HTMLSelectElement;
  private readonly month: HTMLSelectElement;

  /** `id` begins the ids of the three lists; `changed`: the user chose something else. */
  constructor(id: string, changed: () => void) {
    [this.from, this.to, this.month] = [select(`${id}-from`), select(`${id}-to`), select(`${id}-month`)];
    this.el.append(field(t("library.from"), this.from), field(t("library.to"), this.to), field(t("library.month"), this.month));
    fill(this.month, [["", t("library.month.any")], ...monthNames().map((name, i): [string, string] => [String(i + 1), name])]);
    this.month.addEventListener("change", changed);
    // The two ends never cross: the other one comes along.
    for (const [end, other] of [[this.from, this.to], [this.to, this.from]] as const) {
      end.addEventListener("change", () => {
        if (this.from.value !== "" && this.to.value !== "" && Number(this.from.value) > Number(this.to.value)) other.value = end.value;
        changed();
      });
    }
    this.offer(null);
  }

  chosen(): Pick<LibraryQuery, "years" | "month"> {
    return { years: yearsOf(this.from.value, this.to.value), month: this.month.value === "" ? null : Number(this.month.value) };
  }

  /** The years there are photos of; what is chosen stays. */
  offer(years: [number, number] | null): void {
    for (const choice of [this.from, this.to]) {
      const all = yearOptions(years, choice.value).map((year): [string, string] => [String(year), String(year)]);
      fill(choice, [["", t("library.year.any")], ...all]);
    }
  }

  /** All of the time again, without a word to the host. */
  reset(): void {
    this.from.value = this.to.value = this.month.value = "";
  }
}

export function select(id: string): HTMLSelectElement {
  const made = make("select");
  made.id = id;
  return made;
}

/** Other options only if they are others, so that an open list stays open; the chosen one stays, if it is still there. */
export function fill(choice: HTMLSelectElement, options: [string, string][]): void {
  const now = [...choice.options];
  if (now.length === options.length && options.every(([value, text], i) => now[i]!.value === value && now[i]!.text === text)) return;
  const chosen = choice.value;
  choice.replaceChildren(
    ...options.map(([value, text]) => {
      const option = make("option", "", text);
      option.value = value;
      return option;
    }),
  );
  choice.value = options.some(([value]) => value === chosen) ? chosen : options[0]![0];
}
