/** What the sidebar shows beside "Personen": how far the search for faces is, and the switch that turns it on or off. */
import type { FacesState } from "./api";
import { button, check, make } from "./gear-form";
import { t } from "./i18n";
import { say } from "./people-cards";
import { sideOf, type Act } from "./people-logic";

export interface PeopleSideHost {
  act(act: Act): void;
  setOn(on: boolean): void;
  /** The focus was on something that went. */
  focusLost(): void;
}

export class PeopleSide {
  private readonly switch = check("people-on", t("people.switch"));
  private readonly problem = make("p", "zg-status");
  private readonly run = make("div", "book-progress");
  private readonly bar = make("progress");
  private readonly text = make("span");
  private readonly go = button("people-run-act", "");
  private act: Act | null = null;

  constructor(
    el: HTMLElement,
    private readonly host: PeopleSideHost,
  ) {
    this.problem.id = "people-problem";
    this.problem.dataset.state = "error";
    this.problem.setAttribute("role", "status");
    this.run.id = "people-run";
    this.bar.setAttribute("aria-label", t("people.progress"));
    this.switch.input.addEventListener("change", () => host.setOn(this.switch.input.checked));
    this.go.addEventListener("click", (e) => {
      // Not the second click of a double click: the button may do something else by then.
      if (this.act !== null && e.detail <= 1) host.act(this.act);
    });
    this.run.append(this.bar, this.text, this.go);
    // What Base offers beside it comes above: `#people-actions`.
    const actions = make("div");
    actions.id = "people-actions";
    el.append(actions, this.switch.box, this.problem, this.run);
    this.draw(null, false);
  }

  /** `any`: persons are known, or there is something to ask. `failed`: a code, why the state could not be read. */
  draw(state: FacesState | null, any: boolean, failed: string | null = null): void {
    const focused = document.activeElement;
    const side = sideOf(state, any, failed);
    this.switch.box.hidden = side?.hasSwitch !== true;
    this.switch.input.checked = state?.on === true;
    say(this.problem, side?.problem ?? "");
    say(this.text, side?.text ?? "");
    const bar = side?.bar ?? null;
    this.bar.hidden = bar === null;
    if (bar !== null && bar.total > 0) {
      this.bar.max = bar.total;
      this.bar.value = bar.done;
    } else {
      this.bar.removeAttribute("value");
    }
    this.act = side?.act ?? null;
    say(this.go, this.act === null ? "" : t(`people.act.${this.act}`));
    this.run.hidden = this.text.hidden && this.go.hidden;
    if ((focused === this.go || focused === this.switch.input) && focused.getClientRects().length === 0) this.host.focusLost();
  }

  /** The button that goes on, stops or cancels, if there is one. */
  focus(): boolean {
    if (this.go.getClientRects().length === 0) return false;
    this.go.focus({ preventScroll: true });
    return true;
  }
}
