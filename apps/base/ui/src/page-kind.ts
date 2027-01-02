/**
 * What a calendar or a review hands in so that its pages can be changed (`page-edit.ts`):
 * a `PageKind` with all that is only reckoned, and a `PageOwn` with what it has on the
 * page and asks of the core. Only types, so that `node --test` can load who uses them.
 */
import type { Area, Crop } from "./api";
import type { One } from "./creative-list";
import type { MessageKey } from "./i18n";
import type { Opened, PageEdits } from "./page-edits";

// --- the pages ------------------------------------------------------------------------

/** A place for a photo; without one it is empty. */
export interface PageField extends Area {
  photo: string | null;
  /** The pixels of the copy, and the part of it that is shown. */
  shown: { width: number; height: number; crop: Crop; crop_edited: boolean } | null;
}

export interface Page {
  name: string;
  /** Another one whenever the page looks different. */
  key: string;
  fields: readonly PageField[];
  /** It has no field, but takes a photo all the same, as its field 0. */
  takes_photo?: boolean;
}

/** The pages in the order they are turned; the first one is the cover. */
export interface Paged {
  size: { width: number; height: number };
  pages: readonly Page[];
}

/** A calendar or a review that is finished. */
export interface PageWork<M> {
  entry: { id: string };
  /** A change can be taken back. */
  undo: boolean;
  made: M;
}

/** A text of a page that is typed in a field beside it. */
export interface PageText<K extends string> {
  /** Names it on its page, and the field it is typed in. */
  key: K;
  text: string;
  /** Where it stands; `null`: it is not seen there. */
  area: Area | null;
  /** What that place is called. */
  name: string;
}

/** A photo to choose, as the core offers it. */
export interface Candidate {
  photo: string;
  /** Milliseconds, as a clock on the spot showed them; `null` without a date. */
  taken: number | null;
  /** Its small picture, for `pictureUrl`. */
  picture: { scheme: string; path: string };
}

/** What a calendar or a review has of its own. `M`: its pages, `E`: a change of it as the core takes it, `K`: the keys of its texts. */
export interface PageKind<M extends Paged, E, K extends string> {
  /** The codes of the core for a change whose place is not as it was any more, or not there. The first one is told where the page finds that out. */
  outdated: readonly [string, ...string[]];
  /** The texts of a page, as one reads them. */
  texts(made: M, at: number): readonly PageText<K>[];
  /** The change that makes a text of a page this one. */
  write(made: M, at: number, key: K, text: string): E;
  /** The change that puts a photo in a field; `seen`: the one that is there. */
  put(made: M, at: number, field: number, photo: string, seen: string | null): E;
  leaveOut(made: M, at: number, field: number, seen: string | null): E;
  /** Whether the photos of a page can be left out. */
  canLeaveOut(made: M, at: number): boolean;
  /** `crop` `null`: the one Base finds. */
  crop(photo: string, crop: Crop | null): E;
  /** The photos there are for a page, in so many lists one below the other; `head`: what stands above one. */
  lists: readonly { group: string; head(made: M, at: number): string }[];
  /** That the lists have no other photo for the page. */
  noOther(made: M, at: number): string;
  /** That a photo stands on page `on`, seen from page `at`: in the corner of its tile, and to be read out. */
  standsOn(made: M, on: number, at: number): { short: string; long: string };
  /** Where a page is after a change; `null`: it is gone. A kind whose pages come and go knows them by a name that lasts: two empty ones look the same. */
  pageAfter(before: M, after: M, at: number): number | null;
  /**
   * What a change has changed beside photos, cuts and colours; `null`: nothing. Without
   * `at` it is seen on the page that looks different; a page that came or went needs it.
   */
  changed(before: M, after: M): { what: string; at?: number } | null;
  /** The texts that name a page, "Blatt" or "Seite"; the others are the same for both. */
  words: {
    /** What the buttons are for. */
    edit: MessageKey;
    /** The button for another photo, and for one in an empty field. */
    other: MessageKey;
    choose: MessageKey;
    /** The button to move the part of a photo that is shown, and how that is done. */
    crop: MessageKey;
    cropHint: MessageKey;
    /** That two photos change places. */
    swap: MessageKey;
    /** Photos of several pages were changed at once. */
    many: MessageKey;
  };
}

// --- beside the page ---------------------------------------------------------------------

/** A field for the text of that key, on each page that has one. */
export interface TextField<K extends string> {
  key: K;
  label: string;
  /** As many characters it can have. */
  most: number;
  /** So many lines are in sight; otherwise there is only one. */
  lines?: number;
}

/** What there is to choose for a page. */
export interface Offer {
  /** By the names of `PageKind.lists`. */
  lists: Readonly<Record<string, readonly Candidate[]>>;
  /** The folders that are not connected: their photos are missing. */
  away: readonly string[];
  /** A code: why not all photos can be read. */
  unread: string | null;
}

/** What only one of them has beside its pages, above the buttons for a photo: made and filled by itself. */
export interface PageTools<M> {
  /** In the order they stand there. */
  readonly parts: readonly HTMLElement[];
  /** Stands beside "Rückgängig". */
  readonly beside?: HTMLElement;
  /** `photo`: a place for a photo is chosen, and all of this makes room for its buttons. */
  render(work: PageWork<M>, at: number, photo: boolean): void;
}

/** What is told once a change is made; empty: nothing. `goTo`: the page it leads to, where it is then. */
export interface News {
  text: string;
  goTo?: number;
}

/**
 * Makes a change of the page in sight. `edit` is asked for it when its turn comes, with
 * the place the page has by then; `null`: there is nothing to change. `news` is asked as
 * soon as it is made, with that place. Nobody is led away who turned to another page or
 * types meanwhile, and nothing is told in place of what went wrong. Resolves when
 * nothing waits any more.
 */
export type ChangePage<M, E> = (edit: (now: M, at: number) => E | null, news?: (before: M, after: M, at: number) => News) => Promise<void>;

/** What those tools can do with the page in sight. */
export interface PageActs<M, E, K extends string> {
  change: ChangePage<M, E>;
  /** Puts a text in its field and stores it, as if it was typed there. */
  write(key: K, text: string): void;
  /** Chooses the only photo of the page, or the place for it, and shows the photos to choose from. */
  pick(): void;
}

/** What a calendar or a review hands in. `O`: what the core answers, the rest as in `PageKind`. */
export interface PageOwn<O, M extends Paged, E, K extends string> {
  /** What the ids of the elements begin with. */
  one: One;
  kind: PageKind<M, E, K>;
  /** The fields for its texts, in the order in which they are stored. */
  fields: readonly TextField<K>[];
  /** `boxes`: the fields with their labels, for their place among the tools. Each is hidden by itself where it has nothing to do. */
  tools(boxes: Readonly<Record<K, HTMLElement>>, acts: PageActs<M, E, K>): PageTools<M>;
  edit(id: string, edit: E): Promise<O>;
  undo(id: string): Promise<O>;
  /** The photos to choose from for a page. */
  offer(id: string, made: M, at: number): Promise<Offer>;
  photoUrl(id: string, photo: string, small: boolean): string;
}

/** What the view does for the editor. */
export interface PageEditHost<O extends Opened> {
  edits: PageEdits<O>;
  /** Where the panel stands. */
  el: HTMLElement;
  /** Gets the focus when a button that had it goes, or the page of a text that was being typed. */
  title: HTMLElement;
  /** Something is chosen, named so, and the rest of the side bar makes room for it; `null`: nothing. */
  chosen(name: string | null): void;
  /** Leafs to a page. */
  goTo(at: number): void;
  /** A change moved the page in sight there, which is shown next. */
  moved(at: number): void;
  showError(e: unknown): void;
}
