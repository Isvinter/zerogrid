/**
 * "Touren prüfen": stands in place of the list of the tours and shows those
 * whose pace does not fit their sport, in up to four groups. The user opens
 * them, gives the ticked ones another sport, or says "Stimmt so". A tour that
 * is opened covers the view, and "‹" leads back to it.
 */
import { api, type Activity, type Hint, type SportsChanged, type TourCheck } from "./api";
import { visible } from "./action-bar";
import { currentLocale, t } from "./i18n";
import { ListReads } from "./list-reads";
import { CheckGroup } from "./tour-check-group";
import { checkedLine, ClickedAway, dateNote, Gone, groups, HINTS, keepTicks, speakWith, SPORT_OF, tickKey, waitingLine, type Group } from "./tour-check-logic";
import { SinceField } from "./tour-check-since";
import { hasMoved } from "./tour-sports";

speakWith(t, currentLocale);

export interface TourCheckHost {
  account(): string | null;
  /** Name and day of a tour as the list has them; `null` if it has no such tour. */
  tour(id: string): { title: string; day: string } | null;
  /** What a check depends on, see `toursKey`: with another one it is due again. */
  key(): string;
  openTour(id: string): void;
  /** As `ToursPanel.changeSports`: never rejects, and says itself what came of it. */
  changeSports(ids: string[], activity: Activity): Promise<SportsChanged>;
  /** The view opened or closed: something else stands in place of the list now. */
  shown(): void;
  /** "‹" of the view was pressed, and the list is there again. */
  left(): void;
  clearMessage(): void;
  showError(e: unknown): void;
}

/** Where "‹" leads instead of to the list of the tours. */
export interface CheckOrigin {
  /** What is said of "‹". */
  label: string;
  back(): void;
}

/** What a check found. */
interface Answer {
  check: TourCheck;
  /** See `TourCheckView.opened` and `Gone.begin`. */
  opened: number;
  number: number;
  /** See `SinceField.mark`. */
  days: number;
}

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

export class TourCheckView {
  private readonly section = $("tour-check");
  private readonly title = $("tour-check-title");
  private readonly back = $<HTMLButtonElement>("tour-check-back");
  /** What scrolls. */
  private readonly body = $("tour-check-body");
  private readonly note = $("tour-check-note");
  private readonly again = $<HTMLButtonElement>("tour-check-again");
  private readonly parts: Map<Hint, CheckGroup>;
  private readonly since: SinceField;
  private on = false;
  private origin: CheckOrigin | null = null;
  /** Counts how often it was opened and closed: an answer for another time is dropped. */
  private opened = 0;
  /** Counts the accounts. */
  private person = 0;
  private answer: Answer | null = null;
  /** Whether the last check failed. */
  private failed = false;
  /** The ticks the user set or took away, by `tickKey`. */
  private readonly ticks = new Map<string, boolean>();
  private readonly gone = new Gone();
  private readonly away = new ClickedAway();
  /** The groups whose tours are being changed. */
  private readonly changing = new Set<Hint>();
  /** The groups as drawn. */
  private shownGroups: Group[] = [];
  /** `key` of the host when the last check began. */
  private seen: string | null = null;
  /** Those who wait for a check. */
  private asking = 0;
  /** Counts how often a check was asked for. */
  private asked = 0;
  private place = 0;
  /** The row a tour was opened from, and those below it. */
  private from: string[] = [];
  private readonly checks = new ListReads<Answer | null>(
    () => this.check(),
    (answer) => this.take(answer),
  );

  constructor(private readonly host: TourCheckHost) {
    this.since = new SinceField({
      account: () => host.account(),
      clearMessage: () => host.clearMessage(),
      showError: (e) => host.showError(e),
      due: () => void this.ask(),
    });
    const part = (hint: Hint) =>
      new CheckGroup(hint, {
        tour: (id) => host.tour(id),
        open: (id) => this.openTour(id),
        tick: (id, on) => {
          this.ticks.set(tickKey({ hint, id }), on);
          this.draw();
        },
        fine: (id) => void this.fine(id),
        change: () => void this.change(hint),
      });
    this.parts = new Map(HINTS.map((hint) => [hint, part(hint)]));
    this.parts.get("longboard")!.head.append(this.since.el, this.note);
    $("tour-check-groups").append(...[...this.parts.values()].map(({ el }) => el));
    this.back.addEventListener("click", () => {
      const { origin } = this;
      this.close();
      if (origin === null) host.left();
      else origin.back();
    });
    this.again.addEventListener("click", () => {
      host.clearMessage();
      // The button goes meanwhile.
      this.title.focus({ preventScroll: true });
      void this.ask();
    });
    this.section.addEventListener(
      "click",
      (e) => {
        if (!this.away.meets(e.detail, performance.now())) return;
        e.preventDefault();
        e.stopPropagation();
      },
      true,
    );
    // A key held down presses only what it was pressed on, not what the focus goes to meanwhile, as after "Stimmt so".
    this.section.addEventListener(
      "keydown",
      (e) => {
        if (!e.repeat || (e.key !== "Enter" && e.key !== " ")) return;
        e.preventDefault();
        e.stopPropagation();
      },
      true,
    );
    this.body.addEventListener("scroll", () => {
      if (!this.section.hidden) this.place = this.body.scrollTop;
    });
  }

  /**
   * Opens it and reckons; resolves once what was found is shown, or the check failed.
   * `origin`: another area it was opened from, and "‹" leads back there.
   */
  open(origin: CheckOrigin | null = null): Promise<void> {
    this.origin = origin;
    const label = origin?.label ?? t("tours.back.label");
    this.back.title = label;
    this.back.setAttribute("aria-label", label);
    if (!this.on) {
      this.on = true;
      this.opened++;
      this.since.fresh();
      this.host.shown();
      this.place = this.body.scrollTop = 0;
      this.back.focus({ preventScroll: true });
    }
    return this.ask();
  }

  /** Closes it; ticks do not outlast it. */
  close(): void {
    if (!this.on) return;
    this.on = false;
    this.origin = null;
    this.opened++;
    this.answer = null;
    this.failed = false;
    this.ticks.clear();
    this.from = [];
    this.host.shown();
    this.draw();
  }

  /** Also while a tour covers it. */
  isOpen(): boolean {
    return this.on;
  }

  /** Another account is open, or none: nothing of the last one stays. */
  reset(): void {
    this.person++;
    this.changing.clear();
    this.gone.clear();
    this.since.reset();
    this.close();
  }

  /** Whether a tour stands in its place; the view is where it was when that goes. */
  cover(covered: boolean): void {
    const hidden = covered || !this.on;
    if (hidden === this.section.hidden) return;
    // Out of sight, another area is shown: the last `scroll` counts.
    if (hidden && visible(this.body)) this.place = this.body.scrollTop;
    this.section.hidden = hidden;
    if (hidden) return;
    this.draw();
    this.body.scrollTop = this.place;
  }

  /** The list was read. */
  toursChanged(): void {
    if (!this.on) return;
    if (this.host.key() === this.seen) this.draw();
    else void this.ask();
  }

  /**
   * A sync took tours, maybe only their points, which `key` does not show.
   * What this returns is called once the list is read.
   */
  toursTaken(): () => void {
    return this.oneCheck();
  }

  /** "‹" of tour `id` led back, or it was deleted (`null`): the focus goes to its row, else to the next one. */
  focusRow(id: string | null): void {
    this.focusFirst(id === null ? this.from : [id, ...this.from]);
    this.from = [];
  }

  // --- the check ----------------------------------------------------------------

  /** Reckons, once what runs is done. Never rejects. */
  private async ask(): Promise<void> {
    if (!this.on) return;
    this.asked++;
    this.asking++;
    this.draw();
    await this.checks.refresh();
    this.asking--;
    this.draw();
  }

  /** One check is due from now on: what this returns asks for it, unless one was asked for meanwhile. */
  private oneCheck(): () => void {
    const { asked } = this;
    return () => {
      if (asked === this.asked) void this.ask();
    };
  }

  /** `null`: closed by now, or it failed. */
  private async check(): Promise<Answer | null> {
    // A day just given counts already. One given while this waits is newer than what the check will name.
    const days = this.since.mark();
    await this.since.settled();
    if (!this.on) return null;
    const { opened } = this;
    const number = this.gone.begin();
    this.seen = this.host.key();
    try {
      return { check: await api.toursCheck(this.host.account()), opened, number, days };
    } catch (e) {
      // The page hears of another account a little later.
      if (opened !== this.opened || hasMoved(e)) return null;
      this.failed = true;
      this.host.showError(e);
      return null;
    }
  }

  private take(answer: Answer | null): void {
    if (answer === null || answer.opened !== this.opened) return;
    this.answer = answer;
    this.failed = false;
    this.gone.known(answer.number);
    this.since.learn(answer.check.longboard_since, answer.days);
    this.draw();
  }

  // --- what the user does ----------------------------------------------------------

  private openTour(id: string): void {
    this.from = this.rowsFrom(id);
    this.host.openTour(id);
  }

  private async fine(id: string): Promise<void> {
    if (this.gone.has(id)) return;
    const { person } = this;
    this.host.clearMessage();
    this.away.gone(performance.now());
    this.gone.hide(id);
    this.draw();
    try {
      await api.toursFine([id], this.host.account());
    } catch (e) {
      if (person !== this.person) return;
      this.gone.back(id);
      this.draw();
      if (!hasMoved(e)) this.host.showError(e);
      return;
    }
    if (person !== this.person) return;
    this.gone.stored(id);
    await this.ask();
  }

  private async change(hint: Hint): Promise<void> {
    const sport = SPORT_OF[hint];
    const ids = this.shownGroups.find((group) => group.hint === hint)?.ticked ?? [];
    if (sport === undefined || ids.length === 0 || this.changing.has(hint)) return;
    const { person } = this;
    const check = this.oneCheck();
    this.away.gone(performance.now());
    this.changing.add(hint);
    this.draw();
    const { changed } = await this.host.changeSports(ids, sport);
    if (person !== this.person) return;
    this.changing.delete(hint);
    for (const id of changed) this.gone.stored(id);
    this.draw();
    // Locking took the focus from the button.
    if (this.isFocusLost()) this.focusFirst([], this.parts.get(hint)!.change);
    // The list, read again, asked for it already, unless that failed.
    if (changed.length > 0) check();
  }

  // --- drawing -----------------------------------------------------------------------

  private draw(): void {
    const { answer, failed } = this;
    const busy = this.asking > 0;
    const suspects = answer?.check.suspects.filter(({ id }) => !this.gone.has(id) && this.host.tour(id) !== null) ?? [];
    // Without an answer the first group is there with its date once a check failed.
    this.shownGroups = answer === null && !failed ? [] : groups({ suspects }, keepTicks(this.ticks, suspects));
    this.keepFocus(() => {
      for (const [hint, part] of this.parts) {
        const group = this.shownGroups.find((one) => one.hint === hint) ?? null;
        part.draw(group, this.changing.has(hint));
        if (hint !== "longboard") continue;
        const reckoned = answer?.check.longboard_since ?? null;
        say(this.note, dateNote({ rows: group?.rows.length ?? 0, since: this.since.since(), reckoned, busy }));
      }
    });
    say($("tour-check-nothing"), answer !== null && suspects.length === 0 ? t("tours.check.nothing") : "");
    const found = answer && !failed ? checkedLine(answer.check.checked) : "";
    say($("tour-check-checked"), busy ? t("tours.check.running") : found);
    this.again.hidden = busy || !failed;
    say($("tour-check-waiting"), answer ? waitingLine(answer.check.waiting) : "");
  }

  /**
   * A row that goes with the focus in it gives it to the next one, one drawn
   * anew keeps it, and a button that goes gives it to the title.
   */
  private keepFocus(draw: () => void): void {
    const active = document.activeElement;
    if (!(active instanceof HTMLElement) || !this.body.contains(active)) return draw();
    const row = active.closest<HTMLElement>(".zg-list-row");
    const next = row === null ? [] : this.rowsFrom(row.dataset.id!);
    draw();
    // The button of a group whose tours are being changed gets it back, see `change`.
    const locked = [...this.changing].some((hint) => this.parts.get(hint)!.change === active);
    if (locked || !this.isFocusLost()) return;
    const again = this.rowOf(next[0]);
    const what = active === row ? null : again?.querySelector<HTMLElement>(active.tagName);
    this.focusFirst(next, what);
  }

  private isFocusLost(): boolean {
    const active = document.activeElement;
    // One that is hidden may count as focused until the page is drawn.
    return !(active instanceof HTMLElement) || active === document.body || active.matches(":disabled") || !visible(active);
  }

  /** Focuses `first` if it can take it, else the first of the rows that is there, else the title. */
  private focusFirst(ids: string[], first?: HTMLElement | null): void {
    if (this.section.hidden) return;
    if (first && !first.hidden && !first.matches(":disabled")) {
      first.focus({ preventScroll: true });
      return;
    }
    const row = ids.map((id) => this.rowOf(id)).find((one) => one !== null);
    (row ?? this.title).focus({ preventScroll: true });
    // The next one may be out of sight.
    row?.scrollIntoView({ block: "nearest" });
  }

  private rows(): HTMLElement[] {
    return [...this.body.querySelectorAll<HTMLElement>(".zg-list-row")];
  }

  private rowOf(id: string | undefined): HTMLElement | null {
    return this.rows().find((row) => row.dataset.id === id) ?? null;
  }

  /** The tour `id` and those shown below it. */
  private rowsFrom(id: string): string[] {
    const ids = this.rows().map((row) => row.dataset.id!);
    return ids.includes(id) ? ids.slice(ids.indexOf(id)) : [];
  }
}

/** Puts a text into its line, which is not shown without one. */
function say(line: HTMLElement, text: string): void {
  if (line.textContent !== text) line.textContent = text;
  line.hidden = text === "";
}
