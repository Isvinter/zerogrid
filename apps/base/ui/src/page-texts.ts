/** The fields for the texts of a page, beside it: stored when one is left. What is typed and not stored yet has `page-drafts.ts`. */
import type { One } from "./creative-list";
import { field, make, textInput } from "./gear-form";
import { PageDrafts } from "./page-drafts";
import type { Paged, PageKind, TextField } from "./page-kind";

export interface PageTextsHost<K extends string> {
  /** Resolves to whether that changed the work. */
  store(at: number, key: K, text: string): Promise<boolean>;
  /** The field got the focus, or lost it. */
  entered(key: K): void;
  left(): void;
}

type Input = HTMLInputElement | HTMLTextAreaElement;

export class PageTexts<M extends Paged, K extends string> {
  /** Each field with its label, to be put where the calendar or the review wants it. */
  readonly boxes: Readonly<Record<K, HTMLElement>>;
  private readonly inputs = new Map<K, Input>();
  private readonly drafts: PageDrafts<K>;
  private shown: { id: string; at: number } | null = null;
  /** Counts what was typed. */
  private typed = 0;

  constructor(
    one: One,
    private readonly kind: Pick<PageKind<M, unknown, K>, "texts">,
    fields: readonly TextField<K>[],
    private readonly host: PageTextsHost<K>,
  ) {
    const keys = fields.map(({ key }) => key);
    this.drafts = new PageDrafts(keys, { store: (at, key, text) => host.store(at, key, text), changed: () => this.fill() });
    const boxes = fields.map((its) => [its.key, field(its.label, this.input(`${one}-edit-${its.key}`, its))]);
    this.boxes = Object.fromEntries(boxes) as Record<K, HTMLElement>;
  }

  has(key: string): key is K {
    return this.inputs.has(key as K);
  }

  /** The work as it is now, and the page in sight; what is being typed stays. */
  show(id: string, made: M, at: number): void {
    if (this.shown?.id !== id) this.forget();
    this.shown = { id, at };
    this.drafts.show(this.reading(made));
    this.fill();
  }

  /** Only those the page has are in sight, and none while a place for a photo is chosen (`photo`). */
  render(photo: boolean): void {
    for (const key of this.inputs.keys()) this.boxes[key].hidden = photo || this.text(key) === null;
  }

  /** A change was made, which is shown next. */
  follow(made: M, pageAfter: (at: number) => number | null): void {
    this.drafts.follow(pageAfter, this.reading(made));
    if (this.shown !== null) this.shown.at = pageAfter(this.shown.at) ?? this.shown.at;
  }

  focus(key: K): void {
    const input = this.inputs.get(key)!;
    input.focus({ preventScroll: true });
    input.select();
  }

  /** Stores what was typed. */
  commit(): void {
    if (this.shown !== null) this.drafts.commit();
  }

  /** Waits for what is on its way: the text that is not stored then, if there is one. */
  unstored(): Promise<K | null> {
    return this.drafts.unstored();
  }

  newEdits(): number {
    return this.typed;
  }

  /** Nothing of the work stays. */
  forget(): void {
    this.shown = null;
    this.drafts.forget();
    for (const input of this.inputs.values()) input.value = "";
  }

  private reading(made: M): (at: number, key: K) => string | null {
    return (at, key) => this.kind.texts(made, at).find((one) => one.key === key)?.text ?? null;
  }

  /** What the field of a text has to show; `null`: the page in sight has no such text. */
  private text(key: K): string | null {
    return this.shown === null ? null : this.drafts.text(this.shown.at, key);
  }

  private fill(): void {
    for (const [key, input] of this.inputs) {
      const text = this.text(key);
      if (text !== null && input.value !== text) input.value = text;
    }
  }

  private input(id: string, { key, most, lines }: TextField<K>): Input {
    const input = lines === undefined ? textInput(id) : textArea(id, lines);
    input.maxLength = most;
    this.inputs.set(key, input);
    const el: HTMLElement = input;
    el.addEventListener("input", () => {
      this.typed++;
      if (this.shown !== null) this.drafts.type(this.shown.at, key, input.value);
    });
    el.addEventListener("focus", () => this.host.entered(key));
    el.addEventListener("blur", () => {
      this.commit();
      this.host.left();
    });
    el.addEventListener("keydown", (e) => {
      // In a field of several lines it is for the next one.
      if (e.key === "Enter" && lines === undefined && !e.isComposing && !e.repeat) this.commit();
    });
    return input;
  }
}

function textArea(id: string, lines: number): HTMLTextAreaElement {
  const el = make("textarea");
  el.id = id;
  el.rows = lines;
  el.autocomplete = "off";
  el.spellcheck = false;
  return el;
}
