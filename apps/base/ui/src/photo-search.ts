/**
 * Looking for photos by what they show: the field with the kinds below it, and
 * the line that says what was found and lets a model label the rest. Used with
 * the photos of a tour; the line alone also in "Einstellungen → Kreativ".
 */
import { button, make, textInput } from "./gear-form";
import { t } from "./i18n";
import type { LabelRun } from "./photo-run";
import { isOfModels, KINDS, problemLine, runLine, speakWith, Typed, type Query } from "./photo-search-logic";

speakWith(t);

/** How long after the last key press a search begins. */
const TYPED_MS = 200;
/** As for the wishes of a book: longer than anything somebody looks for. */
const MOST_CHARS = 100;

/** The field and the kinds. It asks nobody itself, and has no ids: there can be several. */
export class PhotoSearch {
  readonly el = make("div", "photo-search");
  private readonly text = textInput("");
  private readonly kinds: HTMLButtonElement[];
  private shows: string | null = null;
  private readonly typed: Typed;

  /** `changed`: 200 ms after the last key press, or at once with a kind or Enter. */
  constructor(host: { changed(query: Query): void }) {
    this.typed = new Typed(TYPED_MS, () => host.changed(this.query()));
    this.text.placeholder = t("labels.search.example");
    this.text.setAttribute("aria-label", t("labels.search"));
    this.text.maxLength = MOST_CHARS;
    this.text.addEventListener("input", () => this.typed.later());
    this.text.addEventListener("keydown", (e) => {
      if (e.isComposing) return;
      if (e.key === "Enter") this.typed.now();
      else if (e.key === "Escape" && this.text.value !== "") {
        this.text.value = "";
        this.typed.now();
        e.preventDefault();
      }
    });
    const group = make("div", "photo-kinds");
    group.setAttribute("role", "group");
    group.setAttribute("aria-label", t("labels.shows"));
    this.kinds = KINDS.map(({ shows, label }) => {
      const kind = button("", t(label));
      kind.removeAttribute("id");
      if (shows !== null) kind.dataset.shows = shows;
      kind.addEventListener("click", () => {
        // A second click takes the kind back.
        this.choose(shows === this.shows ? null : shows);
        this.typed.now();
      });
      return kind;
    });
    group.append(...this.kinds);
    this.el.append(this.text, group);
    this.choose(null);
  }

  /** What is looked for now. */
  query(): Query {
    return { text: this.text.value, shows: this.shows };
  }

  /** Empties the search without a word to the host. */
  reset(): void {
    this.typed.drop();
    this.text.value = "";
    this.choose(null);
  }

  focus(): void {
    this.text.focus({ preventScroll: true });
  }

  private choose(shows: string | null): void {
    this.shows = shows;
    KINDS.forEach((kind, i) => this.kinds[i]!.setAttribute("aria-pressed", String(kind.shows === shows)));
  }
}

/** What a `LabelLine` stands for. */
export interface LabelLineHost {
  /** Whose photos it labels; `null`: all. */
  tours(): string[] | null;
  /** Opens "Einstellungen → Kreativ"; without it no way there is offered. */
  openSettings?(): void;
  showError(e: unknown): void;
  /** The focus was on a button that went, and no other one is left. */
  focusLost?(): void;
}

export interface LabelLineShown {
  /** What it says beside the run; empty: nothing. */
  text: string;
  /** The button that labels the rest, or `null` if there is nothing to label. */
  start: string | null;
}

/** One line: what was found, "Einordnen", and during a run how far it is and "Anhalten". */
export class LabelLine {
  readonly el = make("div", "photo-labels");
  private readonly problem = make("p");
  private readonly why = make("span");
  private readonly said = make("div", "photo-labels-said");
  private readonly text = make("p");
  private readonly settings = button("", t("labels.settings"));
  private readonly start: HTMLButtonElement;
  private readonly progress = make("div", "book-progress");
  private readonly bar = make("progress");
  private readonly far = make("span");
  private readonly stop: HTMLButtonElement;
  private shown: LabelLineShown | null = null;

  /** `id` begins the ids of its parts. */
  constructor(
    id: string,
    private readonly run: LabelRun,
    private readonly host: LabelLineHost,
  ) {
    const { said } = this;
    said.setAttribute("role", "status");
    this.settings.id = `${id}-settings`;
    this.settings.className = "link";
    this.settings.addEventListener("click", () => host.openSettings?.());
    this.problem.append(this.why, " ", this.settings);
    said.append(this.text, this.problem);
    this.start = button(`${id}-start`, "");
    this.start.title = t("labels.start.hint");
    this.start.addEventListener("click", () => void run.start(host.tours()));
    this.stop = button(`${id}-stop`, t("labels.stop"));
    this.stop.addEventListener("click", (e) => {
      // The second click of a double click on "Einordnen", whose place it took.
      if (e.detail <= 1) run.stop().catch((error) => host.showError(error));
    });
    this.bar.setAttribute("aria-label", t("labels.progress"));
    this.progress.append(this.bar, this.far, this.stop);
    this.el.append(said, this.start, this.progress);
    this.show(null);
  }

  /** `null`: there is nothing to say. */
  show(shown: LabelLineShown | null): void {
    this.shown = shown;
    this.draw();
  }

  /** Updated in place, so that the buttons keep the focus. */
  draw(): void {
    const { shown, run } = this;
    const start = shown?.start ?? null;
    const focused = this.el.contains(document.activeElement);
    // A run elsewhere says nothing where all is done.
    const runs = start !== null && run.busy();
    const problem = start !== null && !runs ? run.problem : null;
    say(this.text, shown?.text ?? "");
    // Not hidden: a screen reader could miss what is said right after.
    this.said.classList.toggle("silent", problem === null && this.text.textContent === "");
    this.problem.hidden = problem === null;
    say(this.why, problem === null ? "" : problemLine(problem));
    this.settings.hidden = problem === null || !isOfModels(problem) || this.host.openSettings === undefined;
    this.start.hidden = start === null || (runs && run.covers(this.host.tours()));
    say(this.start, start ?? "");
    this.progress.hidden = !runs;
    if (runs) this.drawRun();
    this.el.hidden = !runs && start === null && this.text.textContent === "";
    if (!focused || (document.activeElement as HTMLElement | null)?.getClientRects().length) return;
    const next = [this.stop, this.start].find((b) => b.getClientRects().length > 0);
    if (next) next.focus({ preventScroll: true });
    else this.host.focusLost?.();
  }

  private drawRun(): void {
    const { running } = this.run;
    if (running !== null && running.total > 0) {
      this.bar.max = running.total;
      this.bar.value = running.done;
    } else {
      this.bar.removeAttribute("value");
    }
    say(this.far, runLine(running));
  }
}

/** A screen reader repeats a text that is set again. */
function say(el: HTMLElement, text: string): void {
  if (el.textContent !== text) el.textContent = text;
}
