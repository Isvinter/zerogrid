import test from "node:test";
import assert from "node:assert/strict";

const { exchange, followed, isThere, leaveOut, photoActions, placesOn, speakWith, spotsOn, takeAlong, tilesOf, undoneText, whatChanged } =
  await import("../src/page-edit-logic.ts");
const { de } = await import("../src/i18n/de.ts");

speakWith((key, values = {}) => de[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? "")), () => "de");

/** `id`: its name that lasts, as Base sends one for each page of a review. */
const page = (id, photos, more = {}) => ({
  id,
  name: `Seite ${id}`,
  key: JSON.stringify([id, photos, more]),
  fields: photos.map((photo, i) => ({ x: i * 50, y: 0, w: 49, h: 60, photo, shown: photo && { width: 300, height: 200, crop: { x: 0.5, y: 0.5 }, crop_edited: false } })),
  ...more,
});
const book = (...pages) => ({ size: { width: 200, height: 200 }, pages });

/** A kind whose pages come and go, and with texts on any of them. */
const kind = {
  outdated: ["book_changed"],
  texts: ({ pages }, at) =>
    Object.entries(pages[at]?.texts ?? {}).map(([key, text]) => ({ key, text, area: text === "" ? null : { x: 0, y: 70, w: 100, h: 8 }, name: `Text: ${text}` })),
  put: (_made, at, field, photo, seen) => ({ put: [at, field, photo, seen] }),
  leaveOut: (_made, at, field, seen) => ({ out: [at, field, seen] }),
  canLeaveOut: ({ pages }, at) => pages[at].id !== "map",
  pageAfter: (before, after, at) => {
    const now = after.pages.findIndex(({ id }) => id === before.pages[at]?.id);
    return now < 0 ? null : now;
  },
  changed: (before, after) => {
    const ids = ({ pages }) => pages.map(({ id }) => id);
    const came = ids(after).findIndex((id) => !ids(before).includes(id));
    if (came >= 0) return { what: "entfernte Seite", at: came };
    const went = ids(before).findIndex((id) => !ids(after).includes(id));
    if (went >= 0) return { what: "eingefügte Seite", at: Math.min(went, after.pages.length - 1) };
    const texts = ({ pages }) => JSON.stringify(pages.map((one) => one.texts));
    return texts(before) === texts(after) ? null : { what: "Ort" };
  },
  words: { many: "calendars.changed.many" },
};
const usual = () => book(page("cover", ["a"]), page("map", ["b"]), page("1", ["c", "d"], { texts: { place: "Am Hafen" } }), page("2", ["e", null]));
/** As `usual`, with a page before the last one. */
const more = () => { const { pages } = usual(); return book(...pages.slice(0, 3), page("new", ["x"]), pages[3]); };
const less = () => { const { pages } = usual(); return book(pages[0], pages[1], pages[3]); };

test("a text is a place of its page, unless it is empty", () => {
  assert.deepEqual(placesOn(kind, usual(), 2).map(({ key, label }) => [key, label]), [["photo:c", "Foto 1 von 2"], ["photo:d", "Foto 2 von 2"], ["place", "Text: Am Hafen"]]);
  assert.deepEqual(placesOn(kind, usual(), 3).map(({ key }) => key), ["photo:e", "empty:1"]);
  const silent = book(page("cover", []), page("1", [], { texts: { place: "" } }));
  assert.deepEqual(placesOn(kind, silent, 1), []);
  assert.equal(isThere(kind, usual(), 2, "place"), true);
  assert.equal(isThere(kind, usual(), 3, "place"), false);
});

test("the buttons over a page have its size and its photos", () => {
  const made = usual();
  const { of, id, page: size, spots, photos } = spotsOn(kind, { entry: { id: "k" }, undo: false, made }, 3);
  assert.equal(of, made);
  assert.deepEqual([id, size, spots.length, Object.keys(photos)], ["k", made.size, 2, ["e"]]);
});

test("the photos of some pages stay", () => {
  assert.equal(photoActions(kind, usual(), 1, "photo:b").out, false);
  assert.equal(photoActions(kind, usual(), 2, "photo:c").out, true);
});

test("a change names the place as it is now, or tells that it is gone", () => {
  assert.deepEqual(exchange(kind, more(), 4, "photo:e", "y"), { put: [4, 0, "y", "e"] });
  assert.deepEqual(leaveOut(kind, usual(), 3, "empty:1"), { out: [3, 1, null] });
  assert.throws(() => exchange(kind, more(), 3, "photo:e", "y"), (e) => e.code === "book_changed");
});

test("what is chosen goes with its page", () => {
  assert.deepEqual(followed(kind, usual(), more(), { at: 3, key: "photo:e" }), { at: 4, key: "photo:e" });
  // Whose empty field has the name of one on the page that is there now.
  assert.deepEqual(followed(kind, usual(), more(), { at: 3, key: "empty:1" }), { at: 4, key: "empty:1" });
  assert.deepEqual(followed(kind, usual(), more(), { at: 2, key: "place" }), { at: 2, key: "place" });
  assert.equal(followed(kind, usual(), less(), { at: 2, key: "photo:c" }), null);
  assert.equal(followed(kind, usual(), less(), { at: null, key: "photo:c" }), null);
  // A photo that came into its field while the page moved.
  const both = more();
  both.pages[4] = page("2", ["y", null]);
  assert.deepEqual(followed(kind, usual(), both, { at: 3, key: "photo:e" }, "y"), { at: 4, key: "photo:y" });
});

test("two empty pages are told apart by their names, though they look the same", () => {
  const { pages } = usual();
  const two = book(...pages, page("n1", [null]), page("n2", [null]));
  const one = book(...pages, page("n2", [null]));
  assert.deepEqual(followed(kind, two, one, { at: 5, key: "empty:0" }), { at: 4, key: "empty:0" });
  assert.equal(followed(kind, two, one, { at: 4, key: "empty:0" }), null);
});

test("the choice stays at its place when its photo changes places with one of another page, and follows it on its own", () => {
  const swapped = usual();
  swapped.pages[2] = page("1", ["e", "d"], { texts: { place: "Am Hafen" } });
  swapped.pages[3] = page("2", ["c", null]);
  const was = { at: 2, key: "photo:c" };
  assert.deepEqual(followed(kind, usual(), swapped, was, "e"), { at: 2, key: "photo:e" });
  // Also when that is taken back.
  assert.deepEqual(followed(kind, usual(), swapped, was), { at: 2, key: "photo:e" });
  const turned = usual();
  turned.pages[2] = page("1", ["d", "c"], { texts: { place: "Am Hafen" } });
  assert.deepEqual(followed(kind, usual(), turned, was), was);
});

test("all that waits goes with its page, once each", () => {
  const [chosen, twice, whole, gone] = [{ at: 3, key: "photo:e" }, { at: 3, key: "empty:1" }, { at: 3, key: null }, { at: 2, key: null }];
  const waiting = [twice, chosen, twice, whole, gone];
  assert.equal(takeAlong(kind, usual(), more(), { chosen, on: twice, waiting }), true);
  assert.deepEqual([chosen.at, twice.at, whole.at, gone.at], [4, 4, 4, 2]);
  assert.equal(takeAlong(kind, more(), usual(), { chosen, on: null, waiting }), true);
  assert.equal(takeAlong(kind, usual(), less(), { chosen, on: null, waiting }), true);
  assert.deepEqual([chosen, twice, whole, gone], [{ at: 2, key: "photo:e" }, { at: 2, key: "empty:1" }, { at: 2, key: null }, { at: null, key: null }]);
  // What was for a page that is gone stays without one.
  takeAlong(kind, less(), usual(), { chosen, on: null, waiting });
  assert.equal(gone.at, null);
});

test("the place a change was for has the photo that was wanted there, and others keep theirs", () => {
  const after = usual();
  after.pages[2] = page("1", ["y", "d"], { texts: { place: "Am Hafen" } });
  const [on, other] = [{ at: 2, key: "photo:c" }, { at: 2, key: "photo:d" }];
  assert.equal(takeAlong(kind, usual(), after, { chosen: other, on, wanted: "y", waiting: [on] }), true);
  assert.deepEqual([on.key, other.key], ["photo:y", "photo:d"]);
  // What is only waiting keeps its key: if its photo is gone that is told.
  const later = { at: 2, key: "photo:c" };
  takeAlong(kind, usual(), after, { chosen: null, on: null, waiting: [later] });
  assert.equal(later.key, "photo:c");
});

test("the chosen place is lost with its page, or with its photo", () => {
  const chosen = { at: 2, key: "photo:c" };
  assert.equal(takeAlong(kind, usual(), less(), { chosen, on: chosen, waiting: [chosen] }), false);
  assert.equal(chosen.at, null);
  const after = usual();
  after.pages[2] = page("1", ["d"], { texts: { place: "Am Hafen" } });
  const other = { at: 2, key: "photo:c" };
  assert.equal(takeAlong(kind, usual(), after, { chosen: other, on: null, waiting: [] }), false);
});

test("a page that came or went is told as the kind says it, with the page to go to", () => {
  // Taken back: a page that had been removed, then one that had been inserted.
  assert.deepEqual(whatChanged(kind, less(), usual(), 0), { what: "entfernte Seite", at: 2 });
  assert.equal(undoneText(usual(), whatChanged(kind, less(), usual(), 0), 0), "Zurückgenommen: entfernte Seite (Seite 1)");
  assert.deepEqual(whatChanged(kind, more(), usual(), 0), { what: "eingefügte Seite", at: 3 });
});

test("a text is told where it stands, from wherever the user is", () => {
  const after = usual();
  after.pages[2] = page("1", ["c", "d"], { texts: { place: "" } });
  assert.deepEqual(whatChanged(kind, usual(), after, 0), { what: "Ort", at: 2 });
  assert.deepEqual(whatChanged(kind, usual(), after, 2), { what: "Ort", at: 2 });
});

test("pages are compared with what they were, wherever they are now", () => {
  const silent = { ...kind, changed: () => null };
  assert.equal(whatChanged(silent, usual(), more(), 0), null);
  const after = more();
  after.pages[4] = page("2", ["y", null]);
  assert.deepEqual(whatChanged(silent, usual(), after, 0), { what: "Foto", at: 4 });
});

test("a photo stays in its list when it goes from one to another", () => {
  const one = (photo) => ({ photo, taken: null, picture: { scheme: "media", path: photo } });
  const first = tilesOf({ kept: [one("a")], chapter: [one("b"), one("c")] }, []);
  const now = tilesOf({ kept: [one("b"), one("n"), one("a")], chapter: [one("c")] }, first);
  assert.deepEqual(now.map(({ photo, group }) => `${group} ${photo}`), ["kept a", "chapter b", "chapter c", "kept n"]);
});
