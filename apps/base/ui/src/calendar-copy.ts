/** "⋯ → Kopieren …": asks for the title of the copy. */
import { copyTitle } from "./calendar-edit-logic";
import { MOST_TEXT } from "./calendar-logic";
import { t } from "./i18n";
import { say } from "./people-cards";

export interface CopyHost {
  /** Makes the copy and opens it. */
  copy(id: string, title: string): Promise<void>;
  /** Its text for the user. */
  describeError(e: unknown): string;
}

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

export class CopyDialog {
  private readonly dialog = $<HTMLDialogElement>("calendar-copy");
  private readonly input = $<HTMLInputElement>("calendar-copy-name");
  private readonly go = $<HTMLButtonElement>("calendar-copy-go");
  private readonly cancel = $<HTMLButtonElement>("calendar-copy-cancel");
  private readonly error = $("calendar-copy-error");
  private id: string | null = null;
  private busy = false;

  constructor(private readonly host: CopyHost) {
    this.input.maxLength = MOST_TEXT;
    this.setBusy(false);
    this.cancel.addEventListener("click", () => this.dialog.close());
    this.go.addEventListener("click", () => void this.copy());
    this.input.addEventListener("input", () => say(this.error, ""));
    this.input.addEventListener("keydown", (e) => {
      if (e.key !== "Enter" || e.isComposing) return;
      e.preventDefault();
      if (!e.repeat) void this.copy();
    });
    // What is being made opens at the end: until then nothing else is.
    this.dialog.addEventListener("cancel", (e) => {
      if (this.busy) e.preventDefault();
    });
    this.dialog.addEventListener("close", () => {
      this.id = null;
      this.input.value = "";
    });
  }

  open(id: string, title: string): void {
    this.id = id;
    this.input.value = copyTitle(title, MOST_TEXT);
    say(this.error, "");
    this.dialog.showModal();
    this.input.select();
  }

  /** Another account is open, or none: nothing of the last one stays. */
  reset(): void {
    this.setBusy(false);
    this.dialog.close();
  }

  private async copy(): Promise<void> {
    const { id } = this;
    if (id === null || this.busy) return;
    this.setBusy(true);
    try {
      await this.host.copy(id, this.input.value.trim());
      if (this.id === id) this.dialog.close();
    } catch (e) {
      if (this.id === id) say(this.error, this.host.describeError(e));
    } finally {
      if (this.id === id || this.id === null) this.setBusy(false);
    }
    if (this.id === id) this.input.focus();
  }

  private setBusy(on: boolean): void {
    this.busy = on;
    this.input.readOnly = on;
    // Not the one that was pressed: greyed out it would lose the focus.
    this.cancel.disabled = on;
    this.go.setAttribute("aria-busy", String(on));
    this.go.textContent = t(on ? "calendars.copy.busy" : "calendars.copy.do");
  }
}
