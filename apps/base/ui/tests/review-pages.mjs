// Pages of a finished review as the core answers them, for the tests of what changes them.

const shown = { width: 3000, height: 2000, crop: { x: 0.5, y: 0.5 }, crop_edited: false };
const text = (what, its, more = {}) => ({ what, text: its, own: false, proposed: its, cut_off: false, ...more });
const actions = { count: null, other_cut: false, other_colour: false, as_proposed: true, remove: false, insert: null };

/** Photos side by side; `null` is an empty field. */
const fieldsOf = (photos) => photos.map((photo, i) => ({ x: i * 50, y: 0, w: 49, h: 60, photo, shown: photo && shown }));

function page(id, name, photos, { texts = [], can = {}, ...more } = {}) {
  const fields = fieldsOf(photos);
  return {
    id, page: id, name, key: JSON.stringify([id, photos, texts.map((one) => one.text), more]),
    fields, takes_photo: false, texts, strip: null, actions: { ...actions, ...can }, empty: false, coarse: [], ...more,
  };
}

/** The cover, and the pages for numbers and for the beginning of a chapter: without a photo they take one. */
const beside = (photos) => ({ takes_photo: photos.length === 0 });

export const cover = (photos, more = {}) =>
  page("cover", "Deckblatt", photos, { texts: [text("title", "2027"), text("below", "")], can: { other_colour: true }, ...beside(photos), ...more });
export const numbers = (photos = []) => page("numbers", "Das Jahr in Zahlen", photos, beside(photos));
export const map = () => page("map", "Das Jahr auf der Karte", []);
export const closing = () => page("closing", "Schlussseite", []);

export const opener = (chapter, photos, more = {}) =>
  page(`c${chapter}`, `Kapitel ${chapter + 1}, Anfang`, photos, {
    page: { opener: chapter },
    texts: [text("title", `Titel ${chapter + 1}`), text("text", `Text ${chapter + 1}.`)],
    can: { other_colour: true, insert: { chapter, after: null } },
    ...beside(photos),
    ...more,
  });

/** `id`: what is left of it when it is the page `at` of its chapter by now. */
export const photos = (chapter, at, its, { id = `c${chapter}-p${at}`, title, place = "Am Hafen", own = false, ...more } = {}) =>
  page(id, `Kapitel ${chapter + 1}, Fotoseite ${at + 1}`, its, {
    page: { photos: [chapter, at] },
    texts: [...(title === undefined ? [] : [text("title", title)]), text("place", place, { own, proposed: own ? "Am Hafen" : place })],
    strip: { date: "3. Mai", place, values: "" },
    can: { count: its.length, other_cut: its.length > 1, other_colour: true, remove: true, insert: { chapter, after: at } },
    empty: its.every((photo) => photo === null),
    ...more,
  });

export const madeOf = (...pages) => ({
  size: { width: 297, height: 210 },
  pages,
  blank_pages: 0,
  optional: [["numbers", "Das Jahr in Zahlen"], ["map", "Das Jahr auf der Karte"], ["closing", "Schlussseite"]].map(([its, name]) => ({
    page: its,
    name,
    hidden: !pages.some(({ id }) => id === its),
  })),
  proposal_lost: false,
});

/** A book with two chapters: the second one has pages of its own. */
export const usual = () =>
  madeOf(
    cover(["a"]), numbers(), map(),
    opener(0, ["b"]), photos(0, 0, ["c", "d"]),
    opener(1, []), photos(1, 0, ["e", null]), photos(1, 1, ["f", "g", "h"]),
    closing(),
  );

/** The same pages but for those that another one takes the place of, by their ids; `null`: it goes. */
export function but(made, changes) {
  const pages = made.pages.flatMap((one) => (one.id in changes ? (changes[one.id] ?? []) : [one]));
  return { ...madeOf(...pages.flat()) };
}

export const at = ({ pages }, id) => pages.findIndex((one) => one.id === id);
