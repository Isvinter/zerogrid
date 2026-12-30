/** The buttons beside an open calendar: for the whole sheet, or for the chosen photo. They say what is to be done, `calendar-edit.ts` does it. */
import { canMove } from "./book-edit-logic";
import { MOST_PHOTOS, photoActions, sheetActions } from "./calendar-edit-logic";
import type { MadeWork } from "./calendar-pages";
import type { CalendarSpots } from "./calendar-spots";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import { pressOnce, say } from "./people-cards";

export interface CalendarButtonsHost {
  cut(): void;
  count(n: number): void;
  colour(): void;
  proposed(): void;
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
export interface ButtonState {
  work: MadeWork;
  at: number;
  /** The key of the chosen field, or `null`. */
  field: string | null;
  undo: boolean;
  photosOpen: boolean;
  spots: CalendarSpots;
}

export class CalendarButtons {
  private readonly hint = make("p", "gear-note");
  private readonly sheet = make("div", "gear-actions");
  private readonly cut = button("calendar-cut", t("calendars.edit.cut"));
  private readonly count = make("div", "zg-seg calendar-count");
  private readonly colour = button("calendar-colour", t("calendars.edit.colour"));
  private readonly proposed = button("calendar-proposed", t("calendars.edit.proposed"));
  private readonly photo = make("div", "gear-actions");
  private readonly other = button("calendar-photo-other", "");
  private readonly crop = button("calendar-crop", "");
  private readonly reset = button("calendar-crop-reset", t("calendars.photo.crop.reset"));
  private readonly automatic = button("calendar-crop-automatic", t("calendars.photo.crop.automatic"));
  private readonly out = button("calendar-photo-out", t("calendars.photo.leave_out"));
  private readonly cropNote = make("p", "gear-note", t("calendars.photo.crop.hint"));
  readonly undo = button("calendar-undo", t("calendars.edit.undo"));

  /** All of it goes into `el`, with the fields for the title, what is said of the changes, and the photos to choose from. */
  constructor(el: HTMLElement, titles: HTMLElement, said: HTMLElement, photos: HTMLElement, host: CalendarButtonsHost) {
    this.count.id = "calendar-count";
    this.count.setAttribute("role", "group");
    this.count.setAttribute("aria-label", t("calendars.edit.count"));
    this.count.title = t("calendars.edit.count");
    for (let n = 1; n <= MOST_PHOTOS; n++) {
      const one = button(`calendar-count-${n}`, String(n));
      one.setAttribute("aria-label", n === 1 ? t("calendars.edit.count.one") : t("calendars.edit.count.many", { n }));
      one.addEventListener("click", () => host.count(n));
      this.count.append(one);
    }
    this.undo.title = t("calendars.edit.undo.keys");
    this.cropNote.id = "calendar-crop-note";
    this.crop.setAttribute("aria-describedby", this.cropNote.id);
    const pressed: [HTMLButtonElement, () => void][] = [
      [this.cut, host.cut], [this.colour, host.colour], [this.proposed, host.proposed], [this.undo, host.undo], [this.other, host.other],
      [this.crop, host.crop], [this.reset, host.reset], [this.automatic, host.automatic], [this.out, host.leaveOut],
    ];
    for (const [one, run] of pressed) one.addEventListener("click", run);
    this.sheet.append(this.cut, this.count, this.colour, this.proposed);
    this.photo.append(this.other, this.crop, this.reset, this.automatic, this.out);
    const undo = make("div", "gear-actions");
    undo.append(this.undo);
    el.setAttribute("role", "group");
    el.setAttribute("aria-label", t("calendars.edit"));
    el.append(this.hint, titles, this.sheet, this.photo, this.cropNote, undo, said, photos);
    pressOnce(el);
    keepClicks(el);
  }

  focusPhoto(): void {
    this.other.focus({ preventScroll: true });
  }

  /** Everything is changed in place: a button replaced between press and release would lose its click. */
  render(state: ButtonState): void {
    const { work, at, field } = state;
    const can = sheetActions(work, at);
    this.hint.hidden = this.sheet.hidden = field !== null;
    this.hint.textContent = t(at === 0 ? "calendars.edit.hint.cover" : "calendars.edit.hint");
    this.cut.hidden = !can.cut;
    this.colour.hidden = !can.colour;
    this.proposed.hidden = !can.proposed;
    this.count.hidden = can.count === null;
    [...this.count.children].forEach((one, i) => one.setAttribute("aria-pressed", String(i + 1 === can.count)));
    this.undo.hidden = !state.undo;
    this.renderPhoto(state);
  }

  private renderPhoto({ work, at, field, photosOpen, spots }: ButtonState): void {
    const can = field === null ? null : photoActions(work.made, at, field);
    const moving = spots.isMoving();
    this.photo.hidden = can === null;
    this.cropNote.hidden = can === null || !moving;
    if (can === null || field === null) return;
    const one = work.made.pages[at]!.fields.find(({ photo }) => field === `photo:${photo}`);
    const moved = spots.moved();
    say(this.other, t(can.other === "choose" ? "calendars.photo.choose" : "calendars.photo.other"));
    this.other.setAttribute("aria-expanded", String(photosOpen));
    say(this.crop, t(moving ? "calendars.photo.crop.done" : "calendars.photo.crop"));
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
