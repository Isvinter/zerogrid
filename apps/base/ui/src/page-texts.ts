/** The fields for the texts of a page, beside it: stored when one is left. What is typed and not stored yet has `page-drafts.ts`. */
import type { One } from "./creative-list";
import { field, make, textInput } from "./gear-form";
import { PageDrafts } from "./page-drafts";
import type { Paged, PageKind, TextField } from "./page-kind";

export interface PageTextsHost<K extends string> {
  /** Resolves to whether that changed the work. */
  store(at: number, key: K, text: string): Promise<boolean>;
  /** Gets the focus from a field whose page goes. */
  title: HTMLElement;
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
  /** The work whose texts they are. */
  private id: string | null = null;
  /** Counts what was typed. */
  private typed = 0;

  constructor(
    one: One,
    private readonly kind: Pick<PageKind<M, unknown, K>, "texts">,
    fields: readonly TextField<K>[],
    private readonly host: PageTextsHost<K>,
  ) {
    const keys = fields.map(({ key }) => key);
    this.drafts = new PageDrafts(keys, {
      store: (at, key, text) => host.store(at, key, text),
      fill: (key, text) => this.fill(key, text),
      letGo: () => this.letGo(),
    });
    const boxes = fields.map((its) => [its.key, field(its.label, this.input(`${one}-edit-${its.key}`, its))]);
    this.boxes = Object.fromEntries(boxes) as Record<K, HTMLElement>;
  }

  has(key: string): key is K {
    return this.inputs.has(key as K);
  }

  /** The work as it is now, and the page in sight, see `PageDrafts.show`; what is being typed stays, but nobody types on in another page. */
  show(id: string, made: M, at: number, turned: boolean): void {
    if (this.id !== id) this.forget();
    this.id = id;
    this.drafts.show(at, this.reading(made), turned);
  }

  /** Only those the page has are in sight, and none while a place for a photo is chosen (`photo`). */
  render(photo: boolean): void {
    for (const key of this.inputs.keys()) this.boxes[key].hidden = photo || this.drafts.text(key) === null;
  }

  /** A change was made, which is shown next. */
  follow(made: M, pageAfter: (at: number) => number | null): void {
    this.drafts.follow(pageAfter, this.reading(made));
  }

  /** Stores a text as if it was typed in its field. */
  put(key: K, text: string): void {
    this.typed++;
    this.drafts.put(key, text);
  }

  focus(key: K): void {
    const input = this.inputs.get(key)!;
    input.focus({ preventScroll: true });
    input.select();
  }

  /** Stores what was typed; `again`: also what could not be stored before. */
  commit(again = false): void {
    this.drafts.commit(again ? "all" : null);
  }

  /** Waits for what is on its way: the text that is not stored then, if there is one. */
  unstored(): Promise<{ at: number; key: K } | null> {
    return this.drafts.unstored();
  }

  newEdits(): number {
    return this.typed;
  }

  /** Nothing of the work stays. */
  forget(): void {
    this.id = null;
    this.drafts.forget();
    for (const input of this.inputs.values()) input.value = "";
  }

  private reading(made: M): (at: number, key: K) => string | null {
    return (at, key) => this.kind.texts(made, at).find((one) => one.key === key)?.text ?? null;
  }

  private fill(key: K, text: string): void {
    const input = this.inputs.get(key)!;
    // The same once more would move the place where is typed.
    if (input.value !== text) input.value = text;
  }

  private letGo(): void {
    if ([...this.inputs.values()].some((input) => input === document.activeElement)) this.host.title.focus({ preventScroll: true });
  }

  private input(id: string, { key, most, lines }: TextField<K>): Input {
    const input = lines === undefined ? textInput(id) : textArea(id, lines);
    input.maxLength = most;
    this.inputs.set(key, input);
    const el: HTMLElement = input;
    el.addEventListener("input", () => {
      this.typed++;
      this.drafts.type(key, input.value);
    });
    el.addEventListener("focus", () => this.host.entered(key));
    el.addEventListener("blur", () => {
      this.commit();
      this.host.left();
    });
    el.addEventListener("keydown", (e) => {
      // In a field of several lines it is for the next one.
      if (e.key === "Enter" && lines === undefined && !e.isComposing && !e.repeat) this.drafts.commit("page");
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
