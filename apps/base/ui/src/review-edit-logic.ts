// What a finished review has of its own where its pages are changed: beside what
// `page-edit-logic.ts` does for a calendar as well. Pure and without the DOM.

// No run-time imports, so `node --test` can load it. The page hands over its
// `t` once (`speakWith`), so the texts stay in `de.ts`.

import type { MadeReview, OptionalReviewPage, ReviewCandidates, ReviewChange, ReviewPage, ReviewPageName, ReviewText } from "./api";
import type { Rewrite } from "./book-edits";
import type { MessageKey } from "./i18n";
import type { News, PageKind } from "./page-kind";

type Say = (key: MessageKey, values?: Record<string, string | number>) => string;
let say: Say = (key) => key;

export function speakWith(texts: Say): void {
  say = texts;
}

/** As many photos a page can have. */
export const MOST_PHOTOS = 4;

/** The texts of a page by what they are. */
export type TextKey = ReviewText["what"];

const OPTIONAL: readonly ReviewPageName[] = ["numbers", "map", "closing"] satisfies OptionalReviewPage[];
const isOptional = (page: ReviewPageName): page is OptionalReviewPage => OPTIONAL.includes(page);

/** A page for photos as the changes name it; `null`: it is another one. */
function photosPage(page: ReviewPageName | undefined): { chapter: number; page: number } | null {
  if (typeof page !== "object" || !("photos" in page)) return null;
  const [chapter, at] = page.photos;
  return { chapter, page: at };
}

/** The chapter a page belongs to; `null`: none. */
function chapterOf(page: ReviewPageName): number | null {
  return typeof page !== "object" ? null : "opener" in page ? page.opener : page.photos[0];
}

/** The cover and the page of numbers can have any photo of the book. */
const isOfBook = ({ page }: ReviewPage): boolean => chapterOf(page) === null;

/** "Kapitel 3, Anfang" without what comes after the comma. */
const shortName = ({ name }: Pick<ReviewPage, "name">): string => name.split(",")[0]!;

// --- what can be done ---------------------------------------------------------------

/** What is offered for a page of which nothing is chosen. */
export interface PageActions {
  /** What can be clicked on the page; empty: nothing. */
  hint: string;
  /** The button for the only photo a page can have. */
  photo: "exchange" | "choose" | null;
  /** The number of photos, where that can be chosen. */
  count: number | null;
  cut: boolean;
  colour: boolean;
  insert: boolean;
  remove: boolean;
  hide: OptionalReviewPage | null;
  /** "Wie vorgeschlagen" for the whole page. */
  proposed: boolean;
  /** "Seiten im Buch". */
  ticks: boolean;
  /** The chapter whose text a model can write anew. */
  rewrite: number | null;
}

export function pageActions({ pages, optional }: Pick<MadeReview, "pages" | "optional">, at: number): PageActions {
  const { page, fields, takes_photo, texts, actions } = pages[at]!;
  const isForPhotos = photosPage(page) !== null;
  const photo = isForPhotos ? null : takes_photo ? "choose" : fields.length > 0 ? "exchange" : null;
  return {
    hint: isForPhotos ? say("reviews.edit.hint.photos") : photo === "exchange" ? say("reviews.edit.hint.photo") : "",
    photo,
    count: actions.count,
    cut: actions.other_cut,
    colour: actions.other_colour,
    insert: actions.insert !== null,
    remove: actions.remove,
    hide: isOptional(page) ? page : null,
    proposed: actions.as_proposed === false,
    ticks: page === "cover" && optional.length > 0,
    rewrite: texts.some(({ what }) => what === "text") ? chapterOf(page) : null,
  };
}

/** The text Base had proposed, where another one stands now; `null`: nothing can be put back. */
export function proposedText({ pages }: Pick<MadeReview, "pages">, at: number, key: TextKey): string | null {
  const text = pages[at]?.texts.find(({ what }) => what === key);
  return text === undefined || !text.own || text.proposed === text.text ? null : text.proposed;
}

// --- the changes. `null`: there is nothing to change ------------------------------------

type Change = (made: MadeReview, at: number) => ReviewChange | null;

export function countTo({ pages }: MadeReview, at: number, count: number): ReviewChange | null {
  const page = photosPage(pages[at]?.page);
  return page === null || pages[at]!.fields.length === count ? null : { count: { ...page, count } };
}

/** Makes a change of a page for photos, and of no other one. */
const ofPhotos =
  (change: (page: { chapter: number; page: number }) => ReviewChange): Change =>
  ({ pages }, at) => {
    const page = photosPage(pages[at]?.page);
    return page === null ? null : change(page);
  };

export const nextCut = ofPhotos((next_cut) => ({ next_cut }));
const remove = ofPhotos((remove_page) => ({ remove_page }));
/** The page may have become the only one of a month meanwhile, which stays. */
export const removePage: Change = (made, at) => (made.pages[at]?.actions.remove ? remove(made, at) : null);
export const nextColour: Change = ({ pages }, at) => ({ next_colour: { page: pages[at]!.page } });
/** Behind the page `at`. */
export const insertPage: Change = ({ pages }, at) => {
  const insert_page = pages[at]?.actions.insert ?? null;
  return insert_page === null ? null : { insert_page };
};
export const asProposed: Change = ({ pages }, at) =>
  pages[at]?.actions.as_proposed === false ? { as_proposed: { page: pages[at].page } } : null;

export const hidePage = ({ optional }: Pick<MadeReview, "optional">, page: OptionalReviewPage, hidden: boolean): ReviewChange | null =>
  optional.some((one) => one.page === page && one.hidden !== hidden) ? { hide: { page, hidden } } : null;

// --- what the editor asks -----------------------------------------------------------------

const TEXTS: Record<TextKey, MessageKey> = {
  title: "calendars.changed.title",
  below: "calendars.changed.below",
  text: "reviews.changed.text",
  place: "reviews.changed.place",
};

/** The photos for page `at`, by the lists of `reviewKind`. For a page of photos the spare ones come first. */
export function listsOf({ kept, chapter }: Pick<ReviewCandidates, "kept" | "chapter">, { pages }: MadeReview, at: number) {
  const isSpare = (one: (typeof kept)[number]) => isOfBook(pages[at]!) || one.at === null;
  return { kept: [...kept.filter(isSpare), ...kept.filter((one) => !isSpare(one))], chapter };
}

/** The pages that are only in one of the two: a change puts one in or takes one out. */
function cameAndWent(before: MadeReview, after: MadeReview): { came: number; went: number } {
  const without = ({ pages }: MadeReview, other: MadeReview) => pages.findIndex(({ id }) => other.pages.every((one) => one.id !== id));
  return { came: without(after, before), went: without(before, after) };
}

/** Pages come and go, each has an `id` that lasts. */
export const reviewKind: PageKind<MadeReview, ReviewChange, TextKey> = {
  outdated: ["review_changed", "review_not_in_book"],
  // Beside the page only: Base does not tell where they stand on it.
  texts: ({ pages }, at) => (pages[at]?.texts ?? []).map(({ what, text }) => ({ key: what, text, area: null, name: say(TEXTS[what]) })),
  write: ({ pages }, at, key, text) => {
    const { page, texts } = pages[at]!;
    const chapter = chapterOf(page);
    if (chapter === null) return key === "title" ? { title: text } : { below: text };
    // As proposed it is none of one's own, and goes on with what it was made from.
    const own = texts.find(({ what }) => what === key)?.proposed === text ? null : text;
    if (key === "text") return { chapter_text: { chapter, text: own } };
    const photos = photosPage(page);
    return key === "place" && photos !== null ? { place: { ...photos, place: own } } : { chapter_title: { chapter, title: own } };
  },
  put: ({ pages }, at, field, photo, seen) => ({ photo: { page: pages[at]!.page, field, with: photo, seen } }),
  // Only asked for where `canLeaveOut` says so.
  leaveOut: ({ pages }, at, field, seen) => ({ leave_out: { ...photosPage(pages[at]!.page)!, field, seen } }),
  canLeaveOut: ({ pages }, at) => photosPage(pages[at]?.page) !== null,
  crop: (photo, crop) => ({ crop: { photo, crop } }),
  lists: [
    { group: "kept", head: ({ pages }, at) => say(isOfBook(pages[at]!) ? "reviews.photo.kept.book" : "calendars.photo.kept") },
    { group: "chapter", head: () => say("reviews.photo.chapter") },
  ],
  noOther: ({ pages }, at) => say(isOfBook(pages[at]!) ? "reviews.photo.none.book" : "reviews.photo.none"),
  standsOn: ({ pages }, on, at) => {
    if (on === at) return { short: say("reviews.photo.this"), long: say("reviews.photo.on.this") };
    const page = pages[on]!;
    const long = page.page === "cover" ? say("calendars.photo.on.cover") : say("calendars.photo.on", { page: page.name });
    return { short: shortName(page), long };
  },
  pageAfter: (before, after, at) => {
    const now = after.pages.findIndex(({ id }) => id === before.pages[at]?.id);
    return now < 0 ? null : now;
  },
  changed: (before, after) => {
    const { came, went } = cameAndWent(before, after);
    if (came >= 0) return { what: say(isOptional(after.pages[came]!.page) ? "reviews.changed.hidden" : "reviews.changed.removed"), at: came };
    if (went >= 0) {
      const { page, name } = before.pages[went]!;
      if (isOptional(page)) return { what: say("reviews.changed.shown", { page: name }) };
      return { what: say("reviews.changed.inserted"), at: Math.min(went, after.pages.length - 1) };
    }
    for (const [at, { texts }] of after.pages.entries()) {
      const had = before.pages[at]!.texts;
      // The place of the photos is another one with other photos: that is no change of it.
      const told = ({ what, text, own }: ReviewText) => (what === "place" && !own ? null : text);
      const changed = texts.find((text, i) => had[i] !== undefined && told(text) !== told(had[i]));
      if (changed !== undefined) return { what: say(TEXTS[changed.what]), at };
    }
    return null;
  },
  words: {
    edit: "reviews.edit",
    other: "reviews.photo.other",
    choose: "reviews.edit.photo.choose",
    crop: "reviews.photo.crop",
    cropHint: "reviews.photo.crop.hint",
    swap: "reviews.photo.swap",
    many: "reviews.changed.many",
  },
};

/** What is told once a page came or went, by who asked for it on page `at`; empty: none did. */
export function pagesText(before: MadeReview, after: MadeReview, at: number): string {
  const { came, went } = cameAndWent(before, after);
  if (came >= 0) {
    const { page, name } = after.pages[came]!;
    return say(isOptional(page) ? "reviews.edit.was.shown" : "reviews.edit.was.inserted", { page: name });
  }
  if (went < 0) return "";
  const { page, name } = before.pages[went]!;
  if (!isOptional(page)) return say("reviews.edit.was.removed", { page: name });
  const hidden = say("reviews.edit.was.hidden", { page: name });
  return before.pages[at]?.page === "cover" ? hidden : `${hidden} ${say("reviews.edit.was.hidden.back")}`;
}

/** What is told of a change that puts a page in or takes one out. `next`: the page behind is the new one, for who waits for it. */
export const pagesNews =
  (next: boolean) =>
  (before: MadeReview, after: MadeReview, at: number): News => ({ text: pagesText(before, after, at), ...(next ? { goTo: at + 1 } : {}) });

/** A text with the page it stands on. */
export const textName = ({ pages }: Pick<MadeReview, "pages">, { at, key }: { at: number; key: TextKey }): string =>
  say("reviews.changed.named", { what: say(TEXTS[key]), page: pages[at]?.name ?? "" });

// --- a text written anew ----------------------------------------------------------------------

/** The page a chapter begins with; `null`: there is no such chapter. */
export function openerOf({ pages }: Pick<MadeReview, "pages">, chapter: number): number | null {
  const at = pages.findIndex(({ page }) => typeof page === "object" && "opener" in page && page.opener === chapter);
  return at < 0 ? null : at;
}

/** A chapter in what is told of its text. */
export const chapterName = ({ pages }: Pick<MadeReview, "pages">, chapter: number): string => {
  const at = openerOf({ pages }, chapter);
  return at === null ? "" : shortName(pages[at]!);
};

/** What stands below the wish for a new text. */
export interface Writing {
  says: string;
  buttons: "ask" | "stop" | "take";
  /** Whether "Schreiben lassen" or "Abbrechen" does something now. */
  can: boolean;
  /** What stands where the proposal comes; `null`: there is no room for it. Once there is, it stays: nothing is to move under the hand when the model is done. */
  room: string | null;
  text: string | null;
}

/**
 * `lock`: why the model cannot write now, `why`: what was wrong with the last try.
 * `unchecked`: nobody knows whether the proposal names a place near home.
 */
export function writing(rewrite: Rewrite | undefined, { lock, why, unchecked }: { lock: string; why: string; unchecked: boolean }): Writing {
  if (rewrite?.state === "writes") {
    const stopping = rewrite.stopping === true;
    const says = say(stopping ? "reviews.write.stopping" : "reviews.write.running");
    return { says, buttons: "stop", can: !stopping, room: say("reviews.write.coming"), text: null };
  }
  if (rewrite?.state === "proposal") {
    return { says: say(unchecked ? "reviews.text.home_unchecked" : "reviews.write.ready"), buttons: "take", can: true, room: "", text: rewrite.text };
  }
  const ends = { nothing: say("reviews.write.nothing"), stopped: say("error.review_rewrite_stopped"), failed: why };
  const says = lock || (rewrite === undefined ? say("reviews.write.about") : ends[rewrite.state]);
  return { says, buttons: "ask", can: lock === "", room: rewrite === undefined ? null : say("reviews.write.none"), text: null };
}
