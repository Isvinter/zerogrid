/** The buttons for the chosen photo of a page, and for how many photos it has. They say what is to be done, `page-edit.ts` does it. */
import { canMove } from "./book-edit-logic";
import type { One } from "./creative-list";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import { photoActions } from "./page-edit-logic";
import type { Paged, PageKind } from "./page-kind";
import type { SpotButtons } from "./page-spots";
import { pressOnce, say } from "./people-cards";

export interface PageButtonsHost {
  /** Takes back the last change, of whatever kind. */
  undo(): void;
  /** Shows the photos to choose from, or hides them. */
  other(): void;
  /** Begins the moving, or ends it. */
  crop(): void;
  /** Back to where the photo was when the moving began, or to where Base had put it. */
  reset(): void;
  automatic(): void;
  leaveOut(): void;
}

/** What the buttons depend on. */
export interface ButtonState<M> {
  made: M;
  at: number;
  /** The key of the chosen field, or `null`. */
  field: string | null;
  undo: boolean;
  photosOpen: boolean;
  spots: SpotButtons;
}

export class PageButtons<M extends Paged> {
  private readonly photo = make("div", "gear-actions");
  private readonly other: HTMLButtonElement;
  private readonly crop: HTMLButtonElement;
  private readonly reset: HTMLButtonElement;
  private readonly automatic: HTMLButtonElement;
  private readonly out: HTMLButtonElement;
  private readonly cropNote: HTMLElement;
  readonly undo: HTMLButtonElement;
  /** In the order they stand beside the page. */
  readonly parts: readonly HTMLElement[];

  /** `beside`: stands before "Rückgängig". */
  constructor(
    one: One,
    private readonly kind: Pick<PageKind<M, unknown, string>, "canLeaveOut" | "words">,
    host: PageButtonsHost,
    beside?: HTMLElement,
  ) {
    this.other = button(`${one}-photo-other`, "");
    this.crop = button(`${one}-crop`, "");
    this.reset = button(`${one}-crop-reset`, t("calendars.photo.crop.reset"));
    this.automatic = button(`${one}-crop-automatic`, t("calendars.photo.crop.automatic"));
    this.out = button(`${one}-photo-out`, t("calendars.photo.leave_out"));
    this.undo = button(`${one}-undo`, t("calendars.edit.undo"));
    this.undo.title = t("calendars.edit.undo.keys");
    this.cropNote = make("p", "gear-note", t(kind.words.cropHint));
    this.cropNote.id = `${one}-crop-note`;
    this.crop.setAttribute("aria-describedby", this.cropNote.id);
    const pressed: [HTMLButtonElement, () => void][] = [
      [this.undo, host.undo], [this.other, host.other], [this.crop, host.crop],
      [this.reset, host.reset], [this.automatic, host.automatic], [this.out, host.leaveOut],
    ];
    for (const [it, run] of pressed) it.addEventListener("click", run);
    this.photo.append(this.other, this.crop, this.reset, this.automatic, this.out);
    const undo = make("div", "gear-actions page-undo");
    undo.append(...(beside ? [beside] : []), this.undo);
    this.parts = [this.photo, this.cropNote, undo];
  }

  focusPhoto(): void {
    this.other.focus({ preventScroll: true });
  }

  /** Everything is changed in place: a button replaced between press and release would lose its click. */
  render({ made, at, field, undo, photosOpen, spots }: ButtonState<M>): void {
    this.undo.hidden = !undo;
    const can = field === null ? null : photoActions(this.kind, made, at, field);
    const moving = spots.isMoving();
    this.photo.hidden = can === null;
    this.cropNote.hidden = can === null || !moving;
    if (can === null || field === null) return;
    const one = made.pages[at]!.fields.find(({ photo }) => field === `photo:${photo}`);
    const moved = spots.moved();
    say(this.other, t(this.kind.words[can.other]));
    this.other.setAttribute("aria-expanded", String(photosOpen));
    say(this.crop, t(moving ? "calendars.photo.crop.done" : this.kind.words.crop));
    this.crop.setAttribute("aria-pressed", String(moving));
    // A photo that is seen in full there cannot be moved.
    this.crop.hidden = !can.crop || !one?.shown || !canMove(one.shown, { width: one.w, height: one.h });
    // Until the new page is in sight the places are those of the last one.
    this.crop.disabled = !moving && !spots.canMove(field);
    this.reset.hidden = moved === null;
    // Else both would do the same.
    this.automatic.hidden = !can.automatic || moved?.edited === false;
    this.out.hidden = !can.out;
  }
}

/** How many photos a page is to have: "1" to `most`, side by side. */
export class CountButtons {
  readonly el = make("div", "zg-seg calendar-count");

  /** `label`: what they are for. */
  constructor(one: One, label: string, most: number, press: (n: number) => void) {
    this.el.id = `${one}-count`;
    this.el.setAttribute("role", "group");
    this.el.setAttribute("aria-label", label);
    this.el.title = label;
    for (let n = 1; n <= most; n++) {
      const it = button(`${one}-count-${n}`, String(n));
      it.setAttribute("aria-label", n === 1 ? t("calendars.edit.count.one") : t("calendars.edit.count.many", { n }));
      it.addEventListener("click", () => press(n));
      this.el.append(it);
    }
  }

  /** `null`: the page has a place for only so many. */
  render(count: number | null): void {
    this.el.hidden = count === null;
    [...this.el.children].forEach((it, i) => it.setAttribute("aria-pressed", String(i + 1 === count)));
  }
}

/** One press is for one button, however the buttons come and go meanwhile. */
export function oneForEach(el: HTMLElement): void {
  pressOnce(el);
  keepClicks(el);
}

/** The buttons change with what is chosen: the second half of a double click must not press another one. */
function keepClicks(el: HTMLElement): void {
  let first: Element | null = null;
  const pressed = (e: MouseEvent) => (e.target instanceof Element ? e.target.closest("button") : null);
  el.addEventListener(
    "click",
    (e) => {
      const now = pressed(e);
      if (e.detail <= 1) first = now;
      else if (now !== null && now !== first) {
        e.preventDefault();
        e.stopPropagation();
      }
    },
    true,
  );
}
