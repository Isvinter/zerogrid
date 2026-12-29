/**
 * The small field beside a face on a photo in large: its name, and the
 * buttons that say it is the person or not, or does not matter. It speaks of
 * the face as it was when it opened.
 */
import type { FaceOnPhoto } from "./api";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import { NameField } from "./name-field";
import { pressOnce, say } from "./people-cards";
import type { Known } from "./people-logic";
import { nextTo, saysOf, stateOf, type FaceState, type Says } from "./photo-people-logic";

/** So long after it opened a click is none: it may be the second one on the face, and the field has come under it. */
const QUIET_MS = 300;
/** What the names it suggests need below it. */
const LIST_PX = 170;

export interface FaceFieldHost {
  persons(): readonly Known[];
  /** The user said who it is, or something else of it. */
  said(says: Says | "name", name: string): void;
  /** It is to close; `focus`: back to the face. */
  close(focus: boolean): void;
}

/** What a face is called, as it is said. */
export function calledOf(face: FaceOnPhoto): string {
  const name = face.person?.name ?? "";
  const called: Record<FaceState, () => string> = {
    named: () => name,
    asked: () => t("people.face.asked", { name }),
    ignored: () => t("people.face.ignored"),
    unknown: () => t("people.face.unknown"),
  };
  return called[stateOf(face)]();
}

export class FaceField {
  readonly el = make("div", "photo-face-field");
  private readonly error = make("p", "zg-form-error");
  private readonly name: NameField;
  private readonly opened = performance.now();
  private readonly outside = (e: MouseEvent) => {
    // A click on a face opens another field, or closes this one.
    if (e.target instanceof Element && !this.el.contains(e.target) && !e.target.closest(".photo-face")) this.host.close(false);
  };
  /** `Escape` while nothing in the field has the focus. */
  private readonly lost = (e: KeyboardEvent) => {
    if (e.key !== "Escape" || document.querySelector("dialog[open]")) return;
    if (!(e.target instanceof Node && this.el.contains(e.target))) this.leave(e);
  };
  private readonly moved = () => this.place();

  constructor(
    readonly seen: FaceOnPhoto,
    /** Where the face is in the window. */
    private readonly face: () => DOMRect,
    private readonly host: FaceFieldHost,
  ) {
    const { el, error } = this;
    const title = calledOf(seen);
    el.id = "photo-face-field";
    el.tabIndex = -1;
    el.setAttribute("role", "dialog");
    el.setAttribute("aria-label", title);
    this.name = new NameField({ persons: () => host.persons(), confirm: (name) => host.said("name", name), changed: () => this.tell("") });
    const says = make("div", "photo-face-says");
    for (const what of saysOf(seen)) {
      const made = button("", t(`people.says.${what}`, { name: seen.person?.name ?? "" }), what === "yes" ? "primary" : "");
      made.removeAttribute("id");
      made.dataset.says = what;
      made.addEventListener("click", () => performance.now() - this.opened >= QUIET_MS && host.said(what, ""));
      says.append(made);
    }
    says.hidden = says.childElementCount === 0;
    error.setAttribute("role", "alert");
    this.tell("");
    // "Ja" is what a question waits for, all others for a name.
    const parts = stateOf(seen) === "asked" ? [says, this.name.el] : [this.name.el, says];
    el.append(make("strong", "", title), ...parts, error);
    pressOnce(el);
    el.addEventListener("keydown", (e) => this.key(e));
  }

  open(): void {
    document.body.append(this.el);
    this.place();
    document.addEventListener("mousedown", this.outside, true);
    document.addEventListener("keydown", this.lost, true);
    window.addEventListener("resize", this.moved);
    const yes = this.el.querySelector<HTMLElement>('[data-says="yes"]');
    if (yes) yes.focus({ preventScroll: true });
    else this.name.focus();
  }

  remove(): void {
    document.removeEventListener("mousedown", this.outside, true);
    document.removeEventListener("keydown", this.lost, true);
    window.removeEventListener("resize", this.moved);
    this.el.remove();
  }

  /** The face or the window has another place or size. */
  place(): void {
    const { left, top } = nextTo(this.face(), this.el.getBoundingClientRect(), { width: window.innerWidth, height: window.innerHeight }, LIST_PX);
    this.el.style.left = `${left}px`;
    this.el.style.top = `${top}px`;
  }

  /** Why it was not stored; empty: nothing is wrong. What is typed stays. */
  tell(problem: string): void {
    if (this.error.textContent === problem && this.error.hidden === (problem === "")) return;
    say(this.error, problem);
    if (this.el.isConnected) this.place();
  }

  /** What is behind the field stays open. */
  private leave(e: KeyboardEvent): void {
    e.preventDefault();
    e.stopPropagation();
    if (!e.repeat) this.host.close(true);
  }

  private key(e: KeyboardEvent): void {
    // The photos turn with the arrows, but not while something is typed or chosen here.
    if (e.key.startsWith("Arrow")) e.stopPropagation();
    // An open list of names took it for itself.
    if (e.key === "Escape" && !e.isComposing) this.leave(e);
    if (e.key !== "Tab") return;
    // It stands at the end of the page: the focus goes round in it.
    const stops = [...this.el.querySelectorAll<HTMLElement>("input, button")].filter((stop) => stop.getClientRects().length > 0);
    const at = stops.indexOf(document.activeElement as HTMLElement);
    const next = e.shiftKey ? (at <= 0 ? stops.length - 1 : null) : at === stops.length - 1 ? 0 : null;
    if (next === null) return;
    e.preventDefault();
    stops[next]?.focus();
  }
}
