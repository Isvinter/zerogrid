/**
 * The field for the name of a person: known names are suggested while
 * somebody types, a new one simply works. Enter confirms what is typed, or the
 * suggestion the arrows chose; a click on a suggestion confirms it too.
 */
import { button, make, textInput } from "./gear-form";
import { currentLocale, t, type MessageKey } from "./i18n";
import { nameProblem, speakWith, suggest, type Known } from "./people-logic";

speakWith(t, currentLocale);

export interface NameFieldHost {
  /** Who is suggested, those with the most photos first. */
  persons(): readonly Known[];
  /** A name that may be one, without spaces around it. */
  confirm(name: string): void;
  /** Something else is typed. */
  changed?(): void;
  /** Why this is none; without it, what is wrong with the name of a person. */
  problem?(typed: string): MessageKey | null;
}

/** Counts the fields: the ids of their lists tell them apart. */
let fields = 0;

export class NameField {
  readonly el = make("div", "name-field");
  readonly input = textInput("");
  /** "Benennen". */
  readonly go = button("", t("people.name.do"), "primary");
  private readonly list = make("ul", "name-field-list");
  private readonly error = make("p", "zg-form-error");
  private shown: Known[] = [];
  /** The suggestion the arrows chose, -1 for none. */
  private at = -1;

  constructor(private readonly host: NameFieldHost) {
    const id = `name-field-${++fields}`;
    const { input, list, error, go } = this;
    list.id = `${id}-list`;
    list.setAttribute("role", "listbox");
    list.setAttribute("aria-label", t("people.name.known"));
    error.id = `${id}-error`;
    error.setAttribute("role", "alert");
    go.removeAttribute("id");
    this.label = t("people.name");
    input.setAttribute("role", "combobox");
    input.setAttribute("aria-autocomplete", "list");
    input.setAttribute("aria-controls", list.id);
    input.setAttribute("aria-describedby", error.id);
    input.addEventListener("input", () => {
      this.tell("");
      this.open(suggest(host.persons(), input.value));
      host.changed?.();
    });
    input.addEventListener("keydown", (e) => this.key(e));
    input.addEventListener("blur", () => this.open([]));
    // The field keeps the focus, or the list would go before the click.
    list.addEventListener("mousedown", (e) => e.preventDefault());
    list.addEventListener("click", (e) => {
      const option = e.target instanceof Element ? e.target.closest("li") : null;
      const chosen = option === null ? undefined : this.shown[[...list.children].indexOf(option)];
      if (chosen && e.detail <= 1) this.confirm(chosen.name);
    });
    go.addEventListener("click", (e) => {
      // Not the second click of a double click: another card may have this place by then.
      if (e.detail <= 1) this.confirm(input.value);
    });
    const box = make("div", "name-field-box");
    box.append(input, list);
    this.el.append(box, go, error);
    this.tell("");
    this.open([]);
  }

  get value(): string {
    return this.input.value;
  }

  set value(name: string) {
    this.input.value = name;
    this.tell("");
    this.open([]);
  }

  /** What is to be typed. */
  set label(text: string) {
    this.input.placeholder = text;
    this.input.setAttribute("aria-label", text);
  }

  focus(): void {
    this.input.focus({ preventScroll: true });
  }

  /** There are persons to suggest now: for a name that is being typed already they are shown at once. */
  personsCame(): void {
    if (document.activeElement === this.input) this.open(suggest(this.host.persons(), this.input.value));
  }

  /** What is wrong; empty: nothing. */
  tell(problem: string): void {
    this.error.textContent = problem;
    this.error.hidden = problem === "";
    if (problem === "") this.input.removeAttribute("aria-invalid");
    else this.input.setAttribute("aria-invalid", "true");
  }

  private confirm(name: string): void {
    this.open([]);
    const problem = this.host.problem ? this.host.problem(name) : nameProblem(name);
    if (problem !== null) {
      this.tell(t(problem));
      this.focus();
      return;
    }
    this.input.value = name.trim();
    this.host.confirm(this.input.value);
  }

  private key(e: KeyboardEvent): void {
    if (e.isComposing) return;
    const all = this.shown.length;
    if (e.key === "Enter") {
      e.preventDefault();
      if (!e.repeat) this.confirm(this.shown[this.at]?.name ?? this.input.value);
    } else if (e.key === "Escape" && all > 0) {
      // Only the list: what holds the field stays.
      e.preventDefault();
      e.stopPropagation();
      this.open([]);
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const down = e.key === "ArrowDown";
      // Without anything typed the arrows show everybody.
      if (all === 0) this.open(suggest(this.host.persons(), this.input.value, true), down ? 0 : -1);
      // Beyond the ends is what was typed.
      else this.mark(down ? (this.at + 2) % (all + 1) - 1 : (this.at + all + 1) % (all + 1) - 1);
    }
  }

  private open(shown: Known[], at = -1): void {
    this.shown = shown;
    this.list.hidden = shown.length === 0;
    this.list.replaceChildren(
      ...shown.map(({ name }, i) => {
        const option = make("li", "", name);
        option.id = `${this.list.id}-${i}`;
        option.setAttribute("role", "option");
        return option;
      }),
    );
    this.input.setAttribute("aria-expanded", String(shown.length > 0));
    this.mark(at);
  }

  private mark(at: number): void {
    this.at = at;
    [...this.list.children].forEach((option, i) => option.setAttribute("aria-selected", String(i === at)));
    const option = this.list.children[at];
    if (option === undefined) {
      this.input.removeAttribute("aria-activedescendant");
      return;
    }
    this.input.setAttribute("aria-activedescendant", option.id);
    option.scrollIntoView({ block: "nearest" });
  }
}
