/** The places of a part of a book that can be chosen, over its picture. */
import { bookPhotoUrl, type Crop, type OpenBook } from "./api";
import { inOrder, placeOf, spotLabel, type Place } from "./book-edit-logic";
import { isCover, PAGE } from "./books-logic";
import { SpotButtons, type PageSpot } from "./page-spots";

export interface BookSpotsHost {
  /** `byKey`: with the keyboard. */
  choose(place: Place, byKey: boolean): void;
  /** The photo was moved and let go. */
  crop(photo: string, crop: Crop | null): void;
}

export class BookSpots extends SpotButtons {
  private places = new Map<string, Place>();

  constructor(host: BookSpotsHost) {
    super({
      rest: { stage: "book-stage", title: "book-edit-title" },
      choose: (key, byKey) => {
        const place = this.places.get(key);
        if (place) host.choose(place, byKey);
      },
      crop: (photo, crop) => host.crop(photo, crop),
      photoUrl: bookPhotoUrl,
    });
  }

  /** The picture of this part is in sight. */
  show(book: OpenBook, at: number): void {
    const part = book.parts[at];
    const spots = part && !part.left_out ? inOrder(part.spots) : [];
    this.places = new Map(spots.map(placeOf).map((place) => [place.key, place]));
    this.put({
      of: book,
      id: book.entry.id,
      page: { width: PAGE.width * (isCover(book.parts, at) ? 1 : 2), height: PAGE.height },
      spots: spots.map((spot): PageSpot => {
        const place = placeOf(spot);
        const { x, y, w, h } = spot;
        return { key: place.key, label: spotLabel(book, place), x, y, w, h, photo: spot.kind === "photo" || spot.kind === "cover" ? spot.photo : null };
      }),
      photos: book.photos,
    });
  }
}
