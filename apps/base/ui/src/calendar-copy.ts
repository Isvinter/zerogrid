/** "⋯ → Kopieren …" of a calendar or a review: asks for the title of the copy, makes it and opens it. */
import { copyTitle } from "./calendar-edit-logic";
import { MOST_TEXT } from "./calendar-logic";
import { t } from "./i18n";
import { say } from "./people-cards";

export interface CopyHost {
  /** Makes the copy from what is asked for so far; resolves to its id and what it is called. */
  copy(id: string, title: string): Promise<{ id: string; title: string }>;
  open(id: string): Promise<void>;
  /** Says what came of it, beside the pages in sight. */
  tell(text: string, isError?: boolean): void;
  /** Its text for the user. */
  describeError(e: unknown): string;
}

export class CopyDialog {
  private readonly dialog: HTMLDialogElement;
  private readonly input: HTMLInputElement;
  private readonly go: HTMLButtonElement;
  private readonly cancel: HTMLButtonElement;
  private readonly error: HTMLElement;
  private id: string | null = null;
  private busy = false;
  /** Counts the accounts. */
  private accounts = 0;

  /** `one`: what the ids of its elements begin with. */
  constructor(
    private readonly one: "calendar" | "review",
    private readonly host: CopyHost,
  ) {
    const el = <T extends HTMLElement>(name: string) => document.getElementById(`${one}-copy${name}`) as T;
    this.dialog = el("");
    this.input = el("-name");
    this.go = el("-go");
    this.cancel = el("-cancel");
    this.error = el("-error");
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
    this.input.value = copyTitle(title, MOST_TEXT, t(`${this.one}s.copy.of`));
    say(this.error, "");
    this.dialog.showModal();
    this.input.select();
  }

  /** Another account is open, or none: nothing of the last one stays. */
  reset(): void {
    this.accounts++;
    this.setBusy(false);
    this.dialog.close();
  }

  private async copy(): Promise<void> {
    const { id } = this;
    if (id === null || this.busy) return;
    this.setBusy(true);
    try {
      await this.make(id, this.input.value.trim());
      if (this.id === id) this.dialog.close();
    } catch (e) {
      if (this.id === id) say(this.error, this.host.describeError(e));
    } finally {
      if (this.id === id || this.id === null) this.setBusy(false);
    }
    if (this.id === id) this.input.focus();
  }

  private async make(id: string, title: string): Promise<void> {
    const { accounts, host } = this;
    const copy = await host.copy(id, title);
    if (accounts !== this.accounts) return;
    const named = { title: copy.title };
    try {
      await host.open(copy.id);
    } catch (e) {
      // It is made all the same: told as an error of copying, it would be made once more.
      host.describeError(e);
      if (accounts === this.accounts) host.tell(t("calendars.copy.unopened", named), true);
      return;
    }
    if (accounts === this.accounts) host.tell(t("calendars.copy.done", named));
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
