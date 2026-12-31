// The sport of many tours at once: which of the ticked ones count, the change
// itself, what it says afterwards, and the form in the list of the tours.

// No run-time imports, so `node --test` can load it. The page hands over its
// `t` once (`speakWith`), so the texts stay in `de.ts`.

import type { BarAction } from "./action-bar";
import type { Activity, SportsChanged } from "./api";
import type { MessageKey } from "./i18n";
import type { ListForm, ListForms } from "./list-forms";
import type { TourItem } from "./tour-filter";

type Say = (key: MessageKey, values?: Record<string, string | number>) => string;
let say: Say = (key) => key;

export function speakWith(texts: Say): void {
  say = texts;
}

/** The ticked tours that `fits` lets through, in the order of the list; a flight has no sport to choose. */
export function tickedForSport(items: TourItem[], ticked: ReadonlySet<string>, fits: (item: TourItem) => boolean): string[] {
  return items
    .filter((item) => ticked.has(item.record.id) && item.record.activity !== "flight" && fits(item))
    .map(({ record }) => record.id);
}

const oneOrMany = (count: number) => (count === 1 ? "one" : "many");

/** "Sportart von 5 Touren"; without any it says what to do. */
export function sportsTitle(count: number): string {
  if (count === 0) return say("tours.sports.none");
  return say(`tours.sports.title.${oneOrMany(count)}`, { count });
}

/** What became of the tours; nothing if there were none. */
export function changedLines({ changed, failed }: SportsChanged, activity: Activity): string[] {
  const lines: string[] = [];
  const count = changed.length;
  // "Keine Angabe" is no name of a sport.
  const text = activity === "other" ? "tours.sports.changed_other" : "tours.sports.changed";
  if (count > 0) lines.push(say(`${text}.${oneOrMany(count)}`, { count, activity: say(`activity.${activity}`) }));
  if (failed > 0) lines.push(say(`tours.sports.failed.${oneOrMany(failed)}`, { count: failed }));
  return lines;
}

/** Changes of sport, of one tour or of many: one at a time. */
export class SportsTurn {
  private last: Promise<void> | null = null;
  private readonly changed: () => void;

  /** `changed` is told whenever `busy` may have changed. */
  constructor(changed: () => void) {
    this.changed = changed;
  }

  /** Whether a change is under way or waits. */
  get busy(): boolean {
    return this.last !== null;
  }

  /** Does `work` once the changes before it are done; at once if there are none. */
  async run<T>(work: () => Promise<T>): Promise<T> {
    const before = this.last;
    let done = () => {};
    const mine = new Promise<void>((resolve) => (done = resolve));
    this.last = mine;
    this.changed();
    try {
      if (before) await before;
      return await work();
    } finally {
      if (this.last === mine) this.last = null;
      done();
      this.changed();
    }
  }
}

/** What `changeSports` needs from the page. */
export interface SportsChangeHost {
  /** Saves what is being typed in the open tour; `false` if that failed, and the user knows by then. */
  save(): Promise<boolean>;
  store(ids: string[], activity: Activity): Promise<SportsChanged>;
  /** The steps that show the tours changed as they are stored now; one that fails keeps no other from being done. */
  read(changed: string[]): (() => Promise<void>)[];
  /** Whether the page knows of another account than the one the change began in. */
  moved(): boolean;
  tell(text: string): void;
  failed(e: unknown): void;
  /** Logs an error and returns its text for the user. */
  describe(e: unknown): string;
}

/** The commands refuse so once another account is open; the page hears of that later. */
const MOVED = ["account_changed", "not_signed_in"];
export const hasMoved = (e: unknown) => MOVED.includes(String((e as { code?: unknown } | null)?.code));

/**
 * Gives the tours the sport and says what became of them. Never rejects: with
 * nothing changed and nothing failed it did not come to it, as something typed
 * could not be saved, the command failed or another account is open. Of the
 * last one nothing is said.
 */
export async function changeSports(ids: string[], activity: Activity, host: SportsChangeHost): Promise<SportsChanged> {
  const nothing: SportsChanged = { changed: [], failed: 0 };
  // It may have waited for another change.
  if (ids.length === 0 || host.moved()) return nothing;
  host.tell("");
  let done: SportsChanged;
  try {
    if (!(await host.save()) || host.moved()) return nothing;
    done = await host.store(ids, activity);
  } catch (e) {
    if (!host.moved() && !hasMoved(e)) host.failed(e);
    return nothing;
  }
  if (host.moved()) return nothing;
  const lines = changedLines(done, activity);
  const said = lines.length;
  // Also if none was changed: those that failed may be gone.
  for (const step of host.read(done.changed)) {
    try {
      await step();
    } catch (e) {
      // They are changed all the same. One error is enough: the next one is most likely the same.
      if (!host.moved() && lines.length === said) lines.push(host.describe(e));
    }
    if (host.moved()) return nothing;
  }
  host.tell(lines.join(" · "));
  return done;
}

/** What the form needs from the list around it. */
export interface SportsFormHost {
  /** The ticked tours whose sport can be changed now. */
  ticked(): string[];
  /** Whether the list has the tour, hidden or not. */
  knows(id: string): boolean;
  change(ids: string[], activity: Activity): Promise<SportsChanged>;
  forms: ListForms;
}

/** Whether a key that presses buttons is held down: only its first event may press one. */
const isHeld = (e: KeyboardEvent) => e.repeat && (e.key === "Enter" || e.key === " ");

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** The form below "Importieren …" that asks for the sport of the ticked tours. */
export class SportsForm implements ListForm {
  private readonly host: SportsFormHost;
  private readonly form = $<HTMLFormElement>("tour-sports");
  private readonly choice = $<HTMLSelectElement>("tour-sports-activity");
  private readonly cancel = $<HTMLButtonElement>("tour-sports-cancel");
  readonly main = $<HTMLButtonElement>("tour-sports-save");
  /** The tours it is for, see `follow`. */
  private ids: string[] = [];
  /** The change under way; the form is locked meanwhile. */
  private running: object | null = null;

  constructor(sports: Activity[], host: SportsFormHost) {
    this.host = host;
    const none = new Option(say("tours.sports.choose"), "");
    none.disabled = true;
    none.hidden = true;
    this.choice.replaceChildren(none, ...sports.map((sport) => new Option(say(`activity.${sport}`), sport)));
    this.choice.addEventListener("change", () => this.lock());
    this.cancel.addEventListener("click", () => this.close());
    this.form.addEventListener("keydown", (e) => this.key(e));
    this.form.addEventListener("submit", (e) => {
      e.preventDefault();
      void this.confirm();
    });
    // The focus comes here when the form closes: the key that closed it may still be down.
    $("tour-list-more").addEventListener("keydown", (e) => {
      if (isHeld(e)) e.preventDefault();
    });
    host.forms.add(this);
  }

  /** The entry of the menu that opens it, for the tours ticked now. */
  entry(): BarAction {
    const ids = this.host.ticked();
    return {
      id: "sports",
      label: say("tours.sports.menu", { count: ids.length }),
      disabled: ids.length === 0 ? say("tours.sports.none") : (this.host.forms.blocked(this) ?? undefined),
      run: () => this.open(ids),
    };
  }

  /** Another account is open: its tours are not those of the form. */
  reset(): void {
    this.running = null;
    this.hide();
  }

  busy(): string | null {
    return this.running ? say("tours.sports.running") : null;
  }

  giveWay(): void {
    this.hide();
  }

  /**
   * The ticks or the list changed: the form is for the tours ticked now. One
   * that is gone from the list has no tick to take away: it stays, and counts
   * as failed. Nothing happens while a change runs.
   */
  follow(): void {
    if (this.running || this.form.hidden) return;
    this.ids = [...this.host.ticked(), ...this.ids.filter((id) => !this.host.knows(id))];
    $("tour-sports-title").textContent = sportsTitle(this.ids.length);
    this.lock();
  }

  private open(ids: string[]): void {
    if (this.running || this.host.forms.blocked(this) !== null) return;
    this.ids = ids;
    this.choice.value = "";
    this.form.hidden = false;
    this.follow();
    this.host.forms.opened(this);
    this.choice.focus();
  }

  /** "Ändern" waits for a tour and a sport, and everything for a change under way. */
  private lock(): void {
    this.choice.disabled = this.cancel.disabled = this.running !== null;
    this.main.disabled = this.running !== null || this.ids.length === 0 || this.choice.value === "";
    this.host.forms.show();
  }

  private key(e: KeyboardEvent): void {
    if (e.defaultPrevented) return;
    if (e.repeat) {
      if (isHeld(e)) e.preventDefault();
      return;
    }
    if (e.key === "Escape") {
      e.preventDefault();
      if (!this.running) this.close();
    } else if (e.key === "Enter" && e.target === this.choice && this.choice.value !== "") {
      // Else it would open the choice again.
      e.preventDefault();
      void this.confirm();
    }
  }

  private async confirm(): Promise<void> {
    const activity = this.choice.value as Activity | "";
    this.follow();
    if (this.running || this.form.hidden || this.ids.length === 0 || activity === "") return;
    const run = (this.running = {});
    this.lock();
    const { changed, failed } = await this.host.change(this.ids, activity);
    // Closed meanwhile, for another account.
    if (this.running !== run) return;
    this.running = null;
    // The ticks may have changed meanwhile.
    this.follow();
    if (changed.length + failed > 0) this.close();
    // It did not come to it, and the message line says why: the choice stays for another try.
    else if (this.hasFocus()) this.choice.focus();
  }

  /** Whether the focus is in the form, or was lost when it was locked: then it is the form's to give. */
  private hasFocus(): boolean {
    const active = document.activeElement;
    return active === null || active === document.body || this.form.contains(active);
  }

  private close(): void {
    const focused = this.hasFocus();
    this.hide();
    if (focused) $("tour-list-more").focus({ preventScroll: true });
  }

  private hide(): void {
    this.ids = [];
    this.form.hidden = true;
    this.lock();
    this.host.forms.closed(this);
  }
}
