/**
 * Choosing what to send: a list in which a click selects one row, and the
 * dialog "Tour an Anna senden" around it with a field to search, "mit Fotos
 * und Notizen" and "Senden".
 */
import { listRow, setSelected } from "./action-bar";
import { t } from "./i18n";
import { ATTACHMENT_ICONS } from "./icons";
import { excerpt, found, initial } from "./messages-logic";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** The note below the list quotes this much of the text that goes along. */
const QUOTE_MAX = 120;

/**
 * `Escape` closes a dialog through `close`, also where the browser would do
 * it by itself, and nothing below it hears the key.
 */
export function closeOnEscape(dialog: HTMLDialogElement, close: () => void): void {
  dialog.addEventListener("keydown", (e) => {
    if (e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    close();
  });
  dialog.addEventListener("cancel", (e) => {
    e.preventDefault();
    close();
  });
}

export interface Choice {
  id: string;
  title: string;
  facts: string;
  /** A person, shown with the first letter of the name. */
  person?: boolean;
}

/** The first letter in front of a person. */
function letterOf(name: string): HTMLElement {
  const letter = document.createElement("span");
  letter.className = "messages-initial";
  letter.setAttribute("aria-hidden", "true");
  letter.textContent = initial(name);
  return letter;
}

/** The tick of a person, in sight while selected. */
function tick(): HTMLElement {
  const sign = document.createElement("span");
  sign.className = "zg-list-tick";
  sign.innerHTML = ATTACHMENT_ICONS.chosen;
  return sign;
}

/** Rows of which one can be selected, with the mouse or with the arrows and Enter. */
export class ChoiceList {
  private choices: Choice[] = [];
  private chosen: string | null = null;

  /** `mark` names the attribute each row has its id in, e.g. `contact` for `data-contact`. */
  constructor(
    private readonly list: HTMLElement,
    private readonly changed: (id: string | null) => void,
    private readonly mark = "choice",
  ) {
    list.addEventListener("keydown", (e) => {
      const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
      if (step === 0) return;
      e.preventDefault();
      const rows = this.rows();
      rows[rows.indexOf(document.activeElement as HTMLElement) + step]?.focus();
    });
  }

  selected(): string | null {
    return this.chosen;
  }

  /** Shows these choices; the selected one stays selected while it is among them. */
  show(choices: Choice[], selected = this.chosen): void {
    this.choices = choices;
    this.list.replaceChildren(
      ...choices.map((choice) => {
        const row = listRow({
          key: choice.id,
          title: choice.title,
          facts: choice.facts,
          selected: false,
          ...(choice.person ? { lead: letterOf(choice.title), sign: tick() } : {}),
          onClick: () => this.select(choice.id),
        });
        row.dataset[this.mark] = choice.id;
        row.classList.toggle("messages-chat", choice.person === true);
        return row;
      }),
    );
    this.select(selected);
  }

  /** The focus on the first row. */
  focus(): void {
    this.rows()[0]?.focus();
  }

  private select(id: string | null): void {
    this.chosen = this.choices.some((choice) => choice.id === id) ? id : null;
    for (const row of this.rows()) setSelected(row, row.dataset.id === this.chosen);
    this.changed(this.chosen);
  }

  private rows(): HTMLElement[] {
    return [...this.list.querySelectorAll<HTMLElement>(".zg-list-row")];
  }
}

export interface ChooseRequest {
  kind: "tour" | "route";
  /** To whom. */
  name: string;
  choices: Choice[];
  /** What stands in the field and goes along. */
  text: string;
  send(id: string, withMedia: boolean): void;
  /** Closed without sending. */
  cancelled(): void;
}

export class ChooseDialog {
  private request: ChooseRequest | null = null;
  private readonly dialog = $<HTMLDialogElement>("messages-choose");
  private readonly search = $<HTMLInputElement>("messages-choose-search");
  private readonly list: ChoiceList;

  constructor() {
    this.list = new ChoiceList($("messages-choose-list"), (id) => {
      $<HTMLButtonElement>("messages-choose-go").disabled = id === null;
    });
    this.search.addEventListener("input", () => this.filter());
    this.search.addEventListener("keydown", (e) => {
      if (e.key !== "ArrowDown") return;
      e.preventDefault();
      this.list.focus();
    });
    $("messages-choose-cancel").addEventListener("click", () => this.cancel());
    $("messages-choose-go").addEventListener("click", () => {
      const { request } = this;
      const id = this.list.selected();
      if (request === null || id === null) return;
      const withMedia = request.kind === "tour" && $<HTMLInputElement>("send-with-media").checked;
      this.close();
      request.send(id, withMedia);
    });
    closeOnEscape(this.dialog, () => this.cancel());
  }

  open(request: ChooseRequest): void {
    this.request = request;
    const { kind, name, text } = request;
    $("messages-choose-title").textContent = t(`messages.choose.${kind}`, { name });
    this.search.value = "";
    this.search.placeholder = t(`messages.choose.search.${kind}`);
    this.search.setAttribute("aria-label", t(`messages.choose.search.${kind}`));
    this.search.hidden = request.choices.length === 0;
    $("messages-choose-media").hidden = kind !== "tour" || request.choices.length === 0;
    $<HTMLInputElement>("send-with-media").checked = true;
    const note = $("messages-choose-note");
    note.hidden = text.trim() === "";
    note.textContent = t("messages.choose.text", { text: excerpt(text, QUOTE_MAX) });
    this.list.show([], null);
    this.filter();
    if (!this.dialog.open) this.dialog.showModal();
    if (request.choices.length > 0) this.search.focus();
    else $("messages-choose-cancel").focus();
  }

  close(): void {
    this.request = null;
    if (this.dialog.open) this.dialog.close();
    this.list.show([], null);
  }

  private cancel(): void {
    const { request } = this;
    this.close();
    request?.cancelled();
  }

  /** What the search hides is not selected any more: nobody sends what they do not see. */
  private filter(): void {
    const { request } = this;
    if (request === null) return;
    const choices = request.choices.filter((choice) => found(`${choice.title} ${choice.facts}`, this.search.value));
    this.list.show(choices);
    const empty = $("messages-choose-empty");
    empty.hidden = choices.length > 0;
    empty.textContent = t(request.choices.length === 0 ? `messages.choose.none.${request.kind}` : "messages.choose.noMatch");
  }
}
