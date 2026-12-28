/**
 * Looking for photos by what they show: the field with the kinds below it, and
 * the line that says what was found and lets a model label the rest. Both
 * stand above the photos (`PhotoFinder`); the line alone also stands in
 * "Einstellungen → Kreativ".
 */
import { button, check, make, textInput } from "./gear-form";
import type { LabelScope } from "./api";
import { currentLocale, t } from "./i18n";
import type { LabelRun } from "./photo-run";
import { finderLine, KINDS, MODEL_PROBLEMS, problemLine, runLine, shownProblem, speakWith, spoken, Typed, type FinderCounts, type LineShown, type Query } from "./photo-search-logic";

speakWith(t, currentLocale);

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
  /** "alle Touren", if that is offered. */
  private readonly all: HTMLInputElement | null = null;

  /**
   * `changed`: 200 ms after the last key press, or at once with a kind, Enter
   * or "alle Touren", which is there only with `allId`, its id.
   */
  constructor(host: { changed(query: Query): void }, allId?: string) {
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
    const line = make("div", "photo-search-line");
    line.append(this.text);
    if (allId !== undefined) {
      const { box, input } = check(allId, t("labels.everywhere"));
      input.addEventListener("change", () => this.typed.now());
      this.all = input;
      line.append(box);
    }
    this.el.append(line, group);
    this.choose(null);
  }

  /** What is looked for now. */
  query(): Query {
    return { text: this.text.value, shows: this.shows };
  }

  /** Whether it goes over all tours. */
  everywhere(): boolean {
    return this.all?.checked === true;
  }

  /** Takes "alle Touren" back without a word to the host. */
  stayHere(): void {
    if (this.all) this.all.checked = false;
  }

  /** Empties the search without a word to the host. */
  reset(): void {
    this.typed.drop();
    this.stayHere();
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
  /** Whose photos it labels. */
  tours(): LabelScope;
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
  /** What stands before that button; empty or left out: nothing. */
  before?: string;
  /** Photos without a label are in folders that are not connected. */
  away?: boolean;
  /** Tells one search from another; empty: nothing is looked for. */
  query?: string;
}

/** One line: what was found, "Einordnen", and during a run how far it is and "Anhalten". */
export class LabelLine {
  readonly el = make("div", "photo-labels");
  /** For screen readers, beside `el`: always there, or what is said right after `el` comes could be missed. */
  readonly live = make("p", "unseen");
  private readonly problem = make("p");
  private readonly why = make("span");
  private readonly said = make("div", "photo-labels-said");
  private readonly text = make("p");
  private readonly settings = button("", t("labels.settings"));
  private readonly before = make("p", "photo-labels-before");
  private readonly start: HTMLButtonElement;
  private readonly progress = make("div", "book-progress");
  private readonly bar = make("progress");
  private readonly far = make("span");
  private readonly stop: HTMLButtonElement;
  private shown: LabelLineShown | null = null;
  /** What was in sight last. */
  private last: LineShown | null = null;

  /** `id` begins the ids of its parts. */
  constructor(
    id: string,
    private readonly run: LabelRun,
    private readonly host: LabelLineHost,
  ) {
    const { said } = this;
    // The focus goes there if its button goes and nothing else can have it.
    said.tabIndex = -1;
    this.live.setAttribute("role", "status");
    this.settings.id = `${id}-settings`;
    this.settings.className = "link";
    this.settings.addEventListener("click", () => host.openSettings?.());
    this.problem.append(this.why, " ", this.settings);
    said.append(this.text, this.problem);
    this.start = button(`${id}-start`, "");
    this.start.title = t("labels.start.hint");
    this.before.id = `${id}-before`;
    this.start.addEventListener("click", () => void run.start(host.tours()));
    this.stop = button(`${id}-stop`, t("labels.stop"));
    this.stop.addEventListener("click", (e) => {
      // The second click of a double click on "Einordnen", whose place it took.
      if (e.detail <= 1) run.stop().catch((error) => host.showError(error));
    });
    this.bar.setAttribute("aria-label", t("labels.progress"));
    this.progress.append(this.bar, this.far, this.stop);
    this.el.append(said, this.before, this.start, this.progress);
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
    const problem = shownProblem({ problem: run.problem, runs, start, away: shown?.away === true, library: this.host.tours() === "library" });
    say(this.text, shown?.text ?? "");
    this.said.hidden = problem === null && this.text.textContent === "";
    this.problem.hidden = problem === null;
    say(this.why, problem === null ? "" : problemLine(problem));
    this.settings.hidden = problem === null || !MODEL_PROBLEMS.includes(problem) || this.host.openSettings === undefined;
    this.start.hidden = start === null || (runs && run.covers(this.host.tours()));
    say(this.start, start ?? "");
    say(this.before, this.start.hidden ? "" : (shown?.before ?? ""));
    this.before.hidden = this.before.textContent === "";
    // Else only the hint of the button is read out with it.
    if (this.before.hidden) this.start.removeAttribute("aria-describedby");
    else this.start.setAttribute("aria-describedby", this.before.id);
    this.progress.hidden = !runs;
    if (runs) this.drawRun();
    this.el.hidden = !runs && start === null && problem === null && this.text.textContent === "";
    this.speak(shown && { query: shown.query ?? "", text: shown.text, problem, runs, open: start !== null });
    if (!focused || (document.activeElement as HTMLElement | null)?.getClientRects().length) return;
    const next = [this.stop, this.start].find((b) => b.getClientRects().length > 0);
    if (next) next.focus({ preventScroll: true });
    else if (this.host.focusLost) this.host.focusLost();
    else this.said.focus({ preventScroll: true });
  }

  private speak(now: LineShown | null): void {
    const text = now && spoken(this.last, now);
    this.last = now;
    // The same words again are said only if something is new.
    if (text) this.live.textContent = text === this.live.textContent ? `${text}\u00a0` : text;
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

export interface PhotoFinderHost extends Omit<LabelLineHost, "focusLost"> {
  /** What is looked for changed, or where. */
  changed(): void;
  /** The id of "alle Touren", if that is offered. */
  allId?: string;
}

export interface Findings extends FinderCounts {
  /** What `found` was asked with. */
  query: Query;
}

/** The search and its line, as they stand above photos. */
export class PhotoFinder {
  readonly el = make("div", "photo-finder");
  readonly search: PhotoSearch;
  private readonly line: LabelLine;

  /** `id` begins the ids of its buttons; `tiles` tells what stands below it. */
  constructor(
    id: string,
    private readonly tiles: () => HTMLElement,
    private readonly run: LabelRun,
    private readonly host: PhotoFinderHost,
  ) {
    this.search = new PhotoSearch({ changed: () => host.changed() }, host.allId);
    this.line = new LabelLine(id, run, {
      tours: () => host.tours(),
      openSettings: host.openSettings && (() => host.openSettings?.()),
      showError: (e) => host.showError(e),
      focusLost: () => {
        if (!this.search.el.hidden) this.search.focus();
      },
    });
    this.el.append(this.search.el, this.line.el, this.line.live);
    this.show(null);
  }

  /** `null`: nothing is known of the photos, or there are none. */
  show(found: Findings | null): void {
    keepPlace(this.tiles(), () => this.render(found));
  }

  private render(found: Findings | null): void {
    this.search.el.hidden = !found?.searchable;
    if (found === null) {
      this.line.show(null);
    } else {
      // Else the progress of the run says what is open.
      const told = this.run.busy() && this.run.covers(this.host.tours()) ? 0 : found.unlabelled;
      const looked = found.found === null ? "" : JSON.stringify(found.query);
      this.line.show({ ...finderLine({ ...found, unlabelled: told }), query: (found.everywhere ? "*" : "") + looked });
    }
    this.el.hidden = this.search.el.hidden && this.line.el.hidden;
  }
}

/** What comes or goes above `el` does not move it, if the sidebar is scrolled; else it is to be seen. */
function keepPlace(el: HTMLElement, change: () => void): void {
  const sidebar = el.closest("#sidebar");
  const before = el.getBoundingClientRect().top;
  change();
  if (sidebar && sidebar.scrollTop > 0 && el.getClientRects().length > 0) sidebar.scrollTop += el.getBoundingClientRect().top - before;
}

/** Sets a text only if it is another one: what somebody marked in it stays marked. */
function say(el: HTMLElement, text: string): void {
  if (el.textContent !== text) el.textContent = text;
}
