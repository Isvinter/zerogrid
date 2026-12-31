/**
 * "Neuer Rückblick": all has a preset, so that a list needs little more than a click.
 * Putting it together takes some seconds; who goes elsewhere meanwhile finds it as a
 * draft in "Kreativ".
 */
import { isCommandError, reviews, type ReviewAsked, type ReviewExtent, type ReviewForm, type ReviewKind } from "./api";
import { textProblem } from "./calendar-logic";
import { folderName } from "./folders-logic";
import { button, check, FormError, make } from "./gear-form";
import { t, type MessageKey } from "./i18n";
import { say } from "./people-cards";
import { Composing } from "./review-compose";
import { awayLine, hasSources, orderOf, periodOf, sentence, tickedOf, titleFor, yearChoices, yearOfNew, type Period, type Span, type Ticked } from "./review-logic";

export interface ReviewNewHost {
  /** The draft `id` is there, and its form still in sight; resolves once its list is open, or could not be. */
  composed(id: string): Promise<void>;
  showError(e: unknown): void;
  /** Only for the log. */
  log(e: unknown): void;
}

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;
const input = (id: string) => $<HTMLInputElement>(id);

const WRONG = {
  from: "reviews.new.wrong.day",
  to: "reviews.new.wrong.day",
  order: "reviews.new.wrong.order",
  long: "reviews.new.wrong.long",
} as const satisfies Record<string, MessageKey>;

export class ReviewNew {
  private readonly year = $<HTMLSelectElement>("review-new-year");
  private readonly from = input("review-new-from");
  private readonly to = input("review-new-to");
  private readonly title = input("review-new-title");
  private readonly below = input("review-new-below");
  private readonly go = $<HTMLButtonElement>("review-new-compose");
  private readonly extents = [...$("review-new-extent").querySelectorAll("button")];
  private readonly error = new FormError(document.createElement("p"));
  private readonly composing: Composing<ReviewAsked>;
  /** What there is to choose from; `null`: it could not be read. */
  private form: ReviewForm | null = null;
  private ticked: Ticked = tickedOf(null);
  private extent: ReviewExtent = "normal";
  /** The folders and persons were read, or could not be: before that nothing is ordered. */
  private stands = false;
  /** The title is the user's, and does not follow the period any more. */
  private typed = false;
  /** The core has nothing for what was ordered, and says why. */
  private nothing: string[] = [];
  /** Counts the forms: what was asked for an earlier one is not for this. */
  private forms = 0;
  /** The ticks "immer Outdoor" are stored one after the other, and before a list is put together. */
  private stored: Promise<void> = Promise.resolve();

  constructor(private readonly host: ReviewNewHost) {
    this.composing = new Composing({
      compose: async (asked) => {
        await this.stored;
        return reviews.compose(asked);
      },
      changed: () => this.render(),
      composed: (id) => host.composed(id),
      failed: (e) => this.failed(e),
      dropped: (e) => host.log(e),
    });
    this.year.setAttribute("aria-label", t("reviews.new.year"));
    this.from.setAttribute("aria-label", t("reviews.new.from"));
    this.to.setAttribute("aria-label", t("reviews.new.to"));
    for (const radio of this.radios("span")) radio.addEventListener("change", () => this.spanChosen());
    for (const field of [this.year, this.from, this.to]) {
      field.addEventListener("change", () => {
        this.followTitle();
        this.changed();
      });
    }
    for (const radio of this.radios("kind")) radio.addEventListener("change", () => this.changed());
    for (const one of this.extents) {
      one.addEventListener("click", () => {
        this.setExtent(one.dataset.extent as ReviewExtent);
        this.changed();
      });
    }
    this.title.addEventListener("input", () => {
      this.typed = this.title.value.trim() !== "";
      this.changed();
    });
    this.below.addEventListener("input", () => this.changed());
    $("review-new-form").addEventListener("submit", (e) => {
      e.preventDefault();
      this.compose();
    });
  }

  /** Begins anew. */
  async open(): Promise<void> {
    this.reset();
    const { forms } = this;
    const year = yearOfNew(new Date());
    this.setYears([], year);
    this.choose("span", "year");
    this.choose("kind", "outdoor");
    this.setExtent("normal");
    this.renderSpan();
    this.followTitle();
    this.below.value = t("reviews.new.below.first");
    this.year.focus({ preventScroll: true });
    const form = await reviews.form().catch((e: unknown) => {
      if (forms === this.forms) this.host.log(e);
      return null;
    });
    if (forms !== this.forms) return;
    this.form = form;
    this.ticked = tickedOf(form);
    this.stands = true;
    // One may have been chosen meanwhile.
    this.setYears(form?.years ?? [], Number(this.year.value));
    this.renderSources();
    this.renderPersons();
    this.render();
  }

  /** The form is left: who comes back begins anew. */
  leave(): void {
    this.composing.stop();
  }

  /** Forgets everything shown and every answer under way. */
  reset(): void {
    this.forms++;
    this.composing.stop();
    this.form = null;
    this.ticked = tickedOf(null);
    this.stands = this.typed = false;
    for (const field of [this.from, this.to, this.title, this.below]) field.value = "";
    this.year.replaceChildren();
    $("review-new-sources").replaceChildren();
    this.renderPersons();
    this.changed();
  }

  // --- the fields ---------------------------------------------------------------------

  private radios(name: "span" | "kind"): HTMLInputElement[] {
    return [...$(`review-new-${name}`).querySelectorAll("input")];
  }

  private choose(name: "span" | "kind", value: Span | ReviewKind): void {
    for (const radio of this.radios(name)) radio.checked = radio.value === value;
  }

  private chosen(name: "span" | "kind"): string {
    return this.radios(name).find((radio) => radio.checked)?.value ?? "";
  }

  private setYears(known: number[], chosen: number): void {
    this.year.replaceChildren(...yearChoices(known, chosen).map((year) => new Option(String(year), String(year))));
    this.year.value = String(chosen);
  }

  private setExtent(extent: ReviewExtent): void {
    this.extent = extent;
    for (const one of this.extents) one.setAttribute("aria-pressed", String(one.dataset.extent === extent));
  }

  private spanChosen(): void {
    if (this.chosen("span") === "days" && this.from.value === "" && this.to.value === "") {
      [this.from.value, this.to.value] = [`${this.year.value}-01-01`, `${this.year.value}-12-31`];
    }
    this.renderSpan();
    this.followTitle();
    this.changed();
  }

  private renderSpan(): void {
    const isYear = this.chosen("span") === "year";
    this.year.hidden = !isYear;
    $("review-new-days").hidden = isYear;
  }

  private period(): ReturnType<typeof periodOf> {
    return periodOf({ span: this.chosen("span") as Span, year: Number(this.year.value), from: this.from.value, to: this.to.value });
  }

  /** As long as nobody typed one, the title is that of the period. */
  private followTitle(): void {
    const period = this.period();
    if ("problem" in period) return;
    this.title.placeholder = titleFor(period);
    if (!this.typed) this.title.value = titleFor(period);
  }

  /** What was said of the order before does not count any more. */
  private changed(): void {
    this.error.hide();
    this.nothing = [];
    this.render();
  }

  private renderSources(): void {
    const tick = (id: string, name: string, on: boolean, choose: (on: boolean) => void) => {
      const { box, input: field } = check(id, name);
      field.checked = on;
      field.autocomplete = "off";
      field.addEventListener("change", () => {
        choose(field.checked);
        this.changed();
      });
      return { box, field };
    };
    const { ticked } = this;
    const line = (kind: string, parts: HTMLElement[]) => {
      const el = make("div", kind);
      el.append(...parts);
      return el;
    };
    const choices = (...parts: HTMLElement[]) => line("calendar-choices", parts);
    const row = (...parts: HTMLElement[]) => line("review-source", parts);
    const folders = (this.form?.folders ?? []).map(({ id, path, always_outdoor }) => {
      const name = folderName(path);
      const { box } = tick(`review-source-${id}`, name, ticked.folders.has(id), (on) => (on ? ticked.folders.add(id) : ticked.folders.delete(id)));
      const outdoor = tick(`review-outdoor-${id}`, t("reviews.new.outdoor"), always_outdoor, (on) => this.setOutdoor(id, on, outdoor.field));
      outdoor.box.classList.add("review-outdoor");
      outdoor.field.setAttribute("aria-label", t("reviews.new.outdoor.named", { name }));
      outdoor.box.title = t("reviews.new.outdoor.named", { name });
      return row(box, outdoor.box);
    });
    $("review-new-sources").replaceChildren(
      choices(
        tick("review-source-tours", t("reviews.new.sources.tours"), ticked.tours, (on) => (ticked.tours = on)).box,
        tick("review-source-flights", t("reviews.new.sources.flights"), ticked.flights, (on) => (ticked.flights = on)).box,
      ),
      ...folders,
    );
  }

  /** Base keeps this tick for all reviews. */
  private setOutdoor(folder: string, on: boolean, field: HTMLInputElement): void {
    const { forms } = this;
    this.stored = this.stored.then(async () => {
      try {
        await reviews.setOutdoor(folder, on);
      } catch (e) {
        if (forms !== this.forms) return this.host.log(e);
        // Unless it was pressed again since: then the next one says how it is.
        if (field.checked === on) field.checked = !on;
        this.host.showError(e);
      }
    });
  }

  private renderPersons(): void {
    const persons = this.form?.persons ?? [];
    const chosen = this.ticked.persons;
    $("review-new-who").hidden = persons.length === 0;
    $("review-new-persons").replaceChildren(
      ...persons.map(({ id, name }) => {
        const toggle = button(`review-person-${id}`, name);
        toggle.setAttribute("aria-pressed", String(chosen.has(id)));
        toggle.addEventListener("click", () => {
          if (!chosen.delete(id)) chosen.add(id);
          toggle.setAttribute("aria-pressed", String(chosen.has(id)));
          this.changed();
        });
        return toggle;
      }),
    );
  }

  // --- the list -------------------------------------------------------------------------

  private render(): void {
    const none = this.stands && !hasSources(this.ticked, this.form);
    this.go.disabled = !this.stands || this.composing.busy || none;
    const found = $("review-new-found");
    if (this.composing.busy) say(found, t("reviews.gathering"));
    else if (!this.stands) say(found, t("reviews.new.reading"));
    else if (none) say(found, t("reviews.new.wrong.sources"));
    else say(found, this.nothing.length > 0 ? t("error.review_nothing") : "");
    const unread = this.stands && this.form === null ? t("reviews.new.unread") : "";
    const hints = [...this.nothing, unread, awayLine(this.form, this.ticked, folderName)].filter((hint) => hint !== "");
    $("review-new-hints").replaceChildren(...hints.map((hint) => make("p", "", hint)));
  }

  /** The days that were chosen, or `null`: then it is told what is wrong with them. */
  private checkPeriod(): Period | null {
    const period = this.period();
    if (!("problem" in period)) return period;
    const field = period.problem === "to" ? this.to : this.from;
    this.error.show(WRONG[period.problem], $("review-new-days"), field);
    field.focus();
    return null;
  }

  private compose(): void {
    if (this.go.disabled) return;
    this.changed();
    const period = this.checkPeriod();
    if (period === null) return;
    const { extent } = this;
    const fields = { period, kind: this.chosen("kind") as ReviewKind, extent, title: this.title.value, below: this.below.value };
    const asked = orderOf(fields, this.ticked, this.form);
    const long = textProblem(asked.order.title, asked.order.below);
    if (long !== null) {
      this.error.show("calendars.wrong.long", this[long]);
      this[long].focus();
      return;
    }
    void this.composing.begin(asked);
  }

  private failed(e: unknown): void {
    if (isCommandError(e) && e.code === "review_nothing") {
      this.host.log(e);
      this.nothing = e.reasons?.length ? e.reasons.map(sentence) : [""];
      this.render();
    } else this.host.showError(e);
    // Greyed out it lost the focus.
    if (document.activeElement === document.body) this.go.focus({ preventScroll: true });
  }
}
