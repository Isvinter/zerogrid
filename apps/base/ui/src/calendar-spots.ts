/** The places of a page of a calendar that can be chosen, over its picture. */
import { calendarPhotoUrl, type Crop } from "./api";
import { placesOn } from "./calendar-edit-logic";
import type { MadeWork } from "./calendar-pages";
import { SpotButtons } from "./page-spots";

export interface CalendarSpotsHost {
  /** `byKey`: with the keyboard. */
  choose(key: string, byKey: boolean): void;
  /** The photo was moved and let go. */
  crop(photo: string, crop: Crop | null): void;
  /** The photo is moving under the hand. */
  moved(): void;
}

export class CalendarSpots extends SpotButtons {
  constructor(host: CalendarSpotsHost) {
    super({
      ...host,
      rest: { stage: "calendar-stage", title: "calendar-sheet-title" },
      photoUrl: calendarPhotoUrl,
    });
  }

  /** The picture of this page is in sight. */
  show({ entry, made }: MadeWork, at: number): void {
    const fields = made.pages[at]?.fields ?? [];
    this.put({
      of: made,
      id: entry.id,
      page: made.size,
      spots: placesOn(made, at),
      photos: Object.fromEntries(fields.flatMap(({ photo, shown }) => (photo !== null && shown !== null ? [[photo, shown]] : []))),
    });
  }
}
