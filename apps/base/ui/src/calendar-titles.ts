/** The title of a calendar and the line below it, beside its cover: stored when one is left. */
import { MOST_TEXT } from "./calendar-logic";
import type { MadeWork } from "./calendar-pages";
import { field, make, textInput } from "./gear-form";
import { t } from "./i18n";

export type TitleField = "title" | "below";

export interface CalendarTitlesHost {
  /** Resolves to whether that changed the calendar. */
  store(which: TitleField, text: string): Promise<boolean>;
  /** The field got the focus, or lost it. */
  entered(which: TitleField): void;
  left(): void;
}

const WHICH: readonly TitleField[] = ["title", "below"];

export class CalendarTitles {
  readonly el = make("div", "book-panel");
  private readonly inputs: Record<TitleField, HTMLInputElement>;
  /** What each field had when it was filled or stored last: anything else was typed since. */
  private stored: Record<TitleField, string> = { title: "", below: "" };
  /** Texts on their way to the core: until they are there the calendar has older ones. */
  private waiting: Record<TitleField, number> = { title: 0, below: 0 };
  private work: MadeWork | null = null;
  /** Counts what was typed. */
  private typed = 0;
  /** Is over when no text is on its way any more. */
  private storing: Promise<unknown> = Promise.resolve();

  constructor(private readonly host: CalendarTitlesHost) {
    const input = (which: TitleField) => {
      const el = textInput(`calendar-edit-${which}`);
      el.maxLength = MOST_TEXT;
      el.addEventListener("input", () => this.typed++);
      el.addEventListener("focus", () => host.entered(which));
      el.addEventListener("blur", () => {
        this.commit();
        host.left();
      });
      el.addEventListener("keydown", (e) => {
        if (e.key === "Enter" && !e.isComposing && !e.repeat) this.commit();
      });
      return el;
    };
    this.inputs = { title: input("title"), below: input("below") };
    this.el.append(field(t("calendars.new.title"), this.inputs.title), field(t("calendars.new.below"), this.inputs.below));
  }

  /** The calendar as it is now; what is being typed stays. */
  show(work: MadeWork): void {
    const other = this.work?.entry.id !== work.entry.id;
    if (other) this.forget();
    this.work = work;
    for (const which of WHICH) if (this.waiting[which] === 0 && !this.isTyped(which)) this.fill(which);
  }

  focus(which: TitleField): void {
    this.inputs[which].focus({ preventScroll: true });
    this.inputs[which].select();
  }

  /** Stores what was typed. */
  commit(): void {
    if (this.work === null) return;
    for (const which of WHICH) {
      if (!this.isTyped(which)) continue;
      const text = this.inputs[which].value.trim();
      this.inputs[which].value = this.stored[which] = text;
      this.storing = Promise.allSettled([this.storing, this.store(which, text)]);
    }
  }

  /** Waits for what is on its way: the text that is not stored then, if there is one. */
  async unstored(): Promise<TitleField | null> {
    await this.storing;
    return WHICH.find((which) => this.isTyped(which)) ?? null;
  }

  newEdits(): number {
    return this.typed;
  }

  /** Nothing of the calendar stays. */
  forget(): void {
    this.work = null;
    this.waiting = { title: 0, below: 0 };
    for (const which of WHICH) this.inputs[which].value = this.stored[which] = "";
  }

  private fill(which: TitleField): void {
    const text = this.work!.made[which];
    this.stored[which] = text;
    if (this.inputs[which].value !== text) this.inputs[which].value = text;
  }

  private isTyped(which: TitleField): boolean {
    return this.inputs[which].value !== this.stored[which];
  }

  private async store(which: TitleField, text: string): Promise<void> {
    const { waiting } = this;
    waiting[which]++;
    const changed = await this.host.store(which, text);
    waiting[which]--;
    // Another calendar is open, or a newer text is on its way.
    if (waiting !== this.waiting || waiting[which] > 0 || this.work === null) return;
    if (changed && !this.isTyped(which)) this.fill(which);
    // If it could not be stored the field keeps it, and it is tried again when that is left the next time.
    else this.stored[which] = this.work.made[which];
  }
}
