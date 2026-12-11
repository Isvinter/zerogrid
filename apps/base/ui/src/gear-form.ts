/**
 * The small form helpers the pages of the gear area share: elements, labelled
 * fields, checkboxes, buttons and the error line of a form.
 */
import { t, type MessageKey } from "./i18n";

/** An element with a class and, if given, a text. */
export function make<K extends keyof HTMLElementTagNameMap>(tag: K, className = "", text?: string): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  if (className) el.className = className;
  if (text !== undefined) el.textContent = text;
  return el;
}

/** A labelled field: the label above, the control (and what stands beside it) below. */
export function field(label: string, ...controls: HTMLElement[]): HTMLLabelElement {
  const box = make("label", "gear-field");
  box.append(make("span", "gear-field-label", label));
  if (controls.length === 1) box.append(controls[0]);
  else {
    const line = make("span", "gear-field-line");
    line.append(...controls);
    box.append(line);
  }
  return box;
}

/** A checkbox with its text after it. */
export function check(id: string, text: string): { box: HTMLLabelElement; input: HTMLInputElement } {
  const box = make("label", "check");
  const input = make("input");
  input.type = "checkbox";
  input.id = id;
  box.append(input, make("span", "", text));
  return { box, input };
}

/** A text field; `id` may be empty for fields found by a data attribute. */
export function textInput(id: string, className = ""): HTMLInputElement {
  const input = make("input", className);
  input.type = "text";
  if (id) input.id = id;
  input.autocomplete = "off";
  input.spellcheck = false;
  return input;
}

export function button(
  id: string,
  text: string,
  kind: "" | "primary" | "danger" = "",
  type: "button" | "submit" = "button",
): HTMLButtonElement {
  const b = make("button", kind, text);
  b.type = type;
  b.id = id;
  return b;
}

/**
 * The error line of a form: placed right under the field it is about, which
 * is marked invalid; `hide` takes both back.
 */
export class FormError {
  private marked: HTMLElement | null = null;

  constructor(readonly el: HTMLElement) {
    el.className = "zg-form-error";
    el.setAttribute("role", "alert");
    el.hidden = true;
  }

  /** Shows `key` under `after` and marks `invalid` (default: `after`). */
  show(key: MessageKey, after: HTMLElement, invalid: HTMLElement | null = after): void {
    this.hide();
    this.el.textContent = t(key);
    this.el.hidden = false;
    after.after(this.el);
    if (invalid) {
      invalid.setAttribute("aria-invalid", "true");
      this.marked = invalid;
    }
  }

  hide(): void {
    this.el.hidden = true;
    this.el.textContent = "";
    this.marked?.removeAttribute("aria-invalid");
    this.marked = null;
  }
}
