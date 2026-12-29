/** The Land whose holidays a calendar has, and a tick for each that holds only in parts of it. */
import type { Holidays, Land, Regional } from "./api";
import { holidaysOf, LANDS, REGIONAL } from "./calendar-days";
import { check, field, make } from "./gear-form";
import { t } from "./i18n";

/** The value of "Ohne Feiertage"; "" is "Bitte wählen". */
const NONE = "none";

export class HolidayFields {
  readonly el = make("div", "calendar-land");
  readonly select = make("select");
  private readonly ticks = make("div", "calendar-land-parts");
  /** What was ticked or unticked, whatever Land it was at. */
  private readonly chosen = new Map<Regional, boolean>();

  /** `id`: what the ids begin with. `changed`: by the user. */
  constructor(
    private readonly id: string,
    private readonly changed: () => void,
  ) {
    this.select.id = id;
    this.select.append(
      new Option(t("calendars.land.none"), NONE),
      ...Object.entries(LANDS).map(([land, name]) => new Option(name, land)),
    );
    this.select.addEventListener("change", () => {
      this.select.querySelector('option[value=""]')?.remove();
      this.render();
      changed();
    });
    this.ticks.setAttribute("role", "group");
    this.ticks.setAttribute("aria-label", t("calendars.land.parts"));
    this.el.append(field(t("calendars.land"), this.select), this.ticks);
  }

  /** `null`: nothing was chosen yet. */
  get value(): Holidays | null {
    const { value } = this.select;
    return value === "" ? null : holidaysOf(value === NONE ? null : (value as Land), this.chosen);
  }

  set value(holidays: Holidays | null) {
    this.chosen.clear();
    this.select.querySelector('option[value=""]')?.remove();
    if (holidays === null) this.select.prepend(new Option(t("calendars.land.choose"), ""));
    const land = holidays?.land ?? null;
    if (land !== null) for (const [name] of REGIONAL[land] ?? []) this.chosen.set(name, holidays!.regional.includes(name));
    this.select.value = holidays === null ? "" : (land ?? NONE);
    this.render();
  }

  set disabled(on: boolean) {
    this.select.disabled = on;
    for (const input of this.ticks.querySelectorAll("input")) input.disabled = on;
  }

  private render(): void {
    const land = this.select.value as Land;
    const names = (REGIONAL[land] ?? []).map(([name]) => name);
    this.ticks.hidden = names.length === 0;
    const { value } = this;
    const inputs = [...this.ticks.querySelectorAll("input")];
    // The same ones stay: one of them may have the focus.
    if (inputs.map((input) => input.value).join() !== names.join()) {
      this.ticks.replaceChildren(...names.map((name) => this.tick(name)));
    }
    for (const input of this.ticks.querySelectorAll("input")) input.checked = value?.regional.includes(input.value as Regional) ?? false;
  }

  private tick(name: Regional): HTMLElement {
    const { box, input } = check(`${this.id}-${name}`, t(`calendars.regional.${name}`));
    input.value = name;
    input.autocomplete = "off";
    input.addEventListener("change", () => {
      this.chosen.set(name, input.checked);
      this.changed();
    });
    return box;
  }
}
