/** "Longboard seit" in "Touren prüfen": the day from which on Base looks for longboard tours. */
import { api } from "./api";
import { make } from "./gear-form";
import { t, type MessageKey } from "./i18n";
import { dayGiven } from "./tour-check-logic";
import { localDay } from "./tour-filter";
import { hasMoved } from "./tour-sports";

export interface SinceHost {
  account(): string | null;
  clearMessage(): void;
  showError(e: unknown): void;
  /** Another day is stored, or it has to be asked which one is: a check is due. */
  due(): void;
}

/**
 * A day counts once the user is done with it: with Enter, on leaving the
 * field, or picked from the calendar. While one is typed, WebKitGTK reports a
 * change for each part of it.
 */
export class SinceField {
  readonly el = make("div", "tour-check-since");
  private readonly input = make("input");
  private readonly error = make("p", "zg-form-error");
  /** As stored; `null`: none, `undefined`: no check told it yet. */
  private known: string | null | undefined = undefined;
  /** The one asked for last, which is being stored or is `known`. */
  private wanted: string | null | undefined = undefined;
  /** Whether a key was used in the field since it was clicked: then a change may be half a day. */
  private keyed = false;
  /** Counts the days given. */
  private given = 0;
  /** Counts the accounts. */
  private person = 0;
  /** The days being stored, one after the other. */
  private storing: Promise<void> = Promise.resolve();

  constructor(private readonly host: SinceHost) {
    const { input, error } = this;
    input.type = "date";
    input.id = "tour-check-since";
    input.autocomplete = "off";
    input.min = "2000-01-01";
    error.id = "tour-check-since-error";
    error.setAttribute("role", "alert");
    error.hidden = true;
    const label = make("label");
    label.append(make("span", "", t("tours.check.since")), input);
    this.el.append(label, error);
    input.addEventListener("pointerdown", () => (this.keyed = false));
    input.addEventListener("keydown", (e) => {
      if (e.key !== "Enter") {
        this.keyed = true;
        return;
      }
      // Else it might open the calendar.
      e.preventDefault();
      if (!e.repeat) this.done();
    });
    input.addEventListener("change", () => {
      if (!this.keyed) this.done();
    });
    input.addEventListener("focusout", () => {
      // The window lost the focus, or the calendar has it: the user is still in the field.
      if (document.activeElement !== input) this.done();
    });
  }

  /** The day as stored; `undefined`: not known. */
  since(): string | null | undefined {
    return this.known;
  }

  /** For `learn`: which days were given by now. */
  mark(): number {
    return this.given;
  }

  /** Resolves once the days given until now are stored. */
  settled(): Promise<void> {
    return this.storing;
  }

  /** The day a check named that began at `mark`. One given since is newer. */
  learn(day: string | null, mark: number): void {
    if (mark !== this.given) return;
    this.known = this.wanted = day;
    this.show();
  }

  /** The view opens: nothing typed before stays in the field. */
  fresh(): void {
    this.input.max = localDay(Date.now());
    this.showWrong(null);
    this.show();
  }

  /** Another account is open, or none. */
  reset(): void {
    this.person++;
    this.given++;
    this.known = this.wanted = undefined;
    // Also with the focus in it: leaving it must not give this account the day of the last one.
    this.put("");
    this.showWrong(null);
  }

  /** Puts the stored day into the field, unless the user is in it, or left something there that is wrong. */
  private show(): void {
    if (document.activeElement === this.input || this.input.hasAttribute("aria-invalid")) return;
    this.put(this.wanted ?? "");
  }

  private put(day: string): void {
    // Half a day counts as empty, and would stay.
    if (this.input.validity.badInput) this.input.value = "2000-01-01";
    if (this.input.value !== day) this.input.value = day;
  }

  private done(): void {
    this.keyed = false;
    const given = dayGiven(this.input.value, this.input.validity.badInput, localDay(Date.now()));
    this.showWrong("wrong" in given ? given.wrong : null);
    // An empty field takes no day away that is not known.
    if ("wrong" in given || given.day === (this.wanted ?? null)) return;
    const { day } = given;
    const { person } = this;
    const account = this.host.account();
    this.wanted = day;
    this.given++;
    this.host.clearMessage();
    this.storing = this.storing.then(() => this.store(day, person, account));
  }

  private async store(day: string | null, person: number, account: string | null): Promise<void> {
    const counts = () => person === this.person && day === this.wanted;
    // Another day was given meanwhile, or another account is open.
    if (!counts()) return;
    try {
      await api.toursLongboardSince(day, account);
    } catch (e) {
      if (person !== this.person || hasMoved(e)) return;
      this.host.showError(e);
      if (!counts()) return;
      this.wanted = this.known;
      this.show();
      if (this.known === undefined) this.host.due();
      return;
    }
    if (person !== this.person) return;
    this.known = day;
    this.host.due();
  }

  private showWrong(key: MessageKey | null): void {
    const { input, error } = this;
    error.textContent = key === null ? "" : t(key);
    error.hidden = key === null;
    if (key === null) {
      input.removeAttribute("aria-invalid");
      input.removeAttribute("aria-describedby");
    } else {
      input.setAttribute("aria-invalid", "true");
      input.setAttribute("aria-describedby", error.id);
    }
  }
}
