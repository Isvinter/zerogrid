// The forms above the list of the tours: one of them is open at a time, and
// one button is the main one. No run-time imports, so `node --test` can load it.

/** A form above the list. */
export interface ListForm {
  /** Its main button. */
  readonly main: HTMLButtonElement;
  /** The button that opens it; an entry of a menu asks `blocked` itself. */
  readonly opener?: HTMLButtonElement;
  /** What it is doing, while it must not be closed; else `null`. */
  busy(): string | null;
  /** Another form is opened: closes, unless it holds something typed. */
  giveWay(): void;
}

/** "Importieren …" is the main button while no form is open, else that of the form opened last. */
export class ListForms {
  private readonly standing: HTMLButtonElement;
  private readonly forms: ListForm[] = [];
  /** The one opened last at the end. */
  private open: ListForm[] = [];

  constructor(standing: HTMLButtonElement) {
    this.standing = standing;
  }

  add(form: ListForm): void {
    this.forms.push(form);
  }

  /** Why `form` cannot be opened now; `null`: it can. */
  blocked(form: ListForm): string | null {
    for (const other of this.open) {
      const reason = other === form ? null : other.busy();
      if (reason !== null) return reason;
    }
    return null;
  }

  /** `form` was opened, or asked for again while it was open. */
  opened(form: ListForm): void {
    for (const other of [...this.open]) if (other !== form) other.giveWay();
    this.open = [...this.open.filter((other) => other !== form), form];
    this.show();
  }

  closed(form: ListForm): void {
    this.open = this.open.filter((other) => other !== form);
    this.show();
  }

  /** Shows the main button and what can be opened; also after `busy` of a form changed. */
  show(): void {
    const main = this.open.at(-1)?.main ?? this.standing;
    for (const button of [this.standing, ...this.forms.map((form) => form.main)]) {
      button.classList.toggle("primary", button === main);
    }
    for (const form of this.forms) {
      if (!form.opener) continue;
      const reason = this.blocked(form);
      form.opener.disabled = reason !== null;
      form.opener.title = reason ?? "";
    }
  }
}
