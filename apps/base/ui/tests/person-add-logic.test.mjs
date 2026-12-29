import test from "node:test";
import assert from "node:assert/strict";

const { AddDraft, fileName, MOST_PHOTOS, whyNot } = await import("../src/person-add-logic.ts");

const faces = (n) => Array.from({ length: n }, (_, index) => ({ index, area: [0, 0, 0.1, 0.1], picture: `data:${index}` }));
/** A draft with photos on which so many faces were found. */
function draftOf(...counts) {
  const draft = new AddDraft();
  draft.add(counts.map((_, i) => `/photos/${i}.jpg`));
  counts.forEach((n, i) => draft.found(draft.photos[i], faces(n)));
  return draft;
}

test("the only face is chosen by itself, one of several by the user", () => {
  const draft = draftOf(1, 3);
  assert.deepEqual(draft.chosen(), [{ path: "/photos/0.jpg", index: 0 }]);
  assert.equal(draft.toChoose(), 1);
  assert.equal(draft.isReady(), false);
  draft.choose(draft.photos[1], 2);
  assert.deepEqual(draft.chosen(), [{ path: "/photos/0.jpg", index: 0 }, { path: "/photos/1.jpg", index: 2 }]);
  draft.choose(draft.photos[1], 1);
  assert.equal(draft.chosen()[1].index, 1);
  assert.equal(draft.toChoose(), 0);
  assert.equal(draft.isReady(), true);
});

test("a photo without a face is named and left out, the others count", () => {
  const draft = draftOf(0, 1);
  assert.equal(draft.photos[0].state, "none");
  assert.equal(draft.photos[0].name, "0.jpg");
  assert.deepEqual(draft.chosen(), [{ path: "/photos/1.jpg", index: 0 }]);
  assert.equal(draft.isReady(), true);
  // As a code it says the same; another one is told.
  const other = new AddDraft();
  other.add(["/a.jpg", "/b.jpg"]);
  other.failed(other.photos[0], "no_face");
  other.failed(other.photos[1], "no_picture");
  assert.deepEqual(other.photos.map(({ state, problem }) => [state, problem]), [["none", null], ["failed", "no_picture"]]);
  assert.equal(other.isReady(), false);
});

test("nothing is added while a photo is still looked at", () => {
  const draft = new AddDraft();
  draft.add(["/a.jpg", "/b.jpg"]);
  assert.deepEqual(draft.toLook(), draft.photos);
  assert.equal(draft.photos[0].state, "looks");
  // Nobody looks twice.
  assert.deepEqual(draft.toLook(), []);
  draft.found(draft.photos[0], faces(1));
  assert.equal(draft.isReady(), false);
  assert.equal(draft.looking(), true);
  draft.found(draft.photos[1], faces(1));
  assert.equal(draft.looking(), false);
  assert.equal(draft.isReady(), true);
});

test("a photo can be taken out again, also while it is looked at", () => {
  const draft = draftOf(1, 2);
  draft.remove(draft.photos[1]);
  assert.equal(draft.isReady(), true);
  draft.add(["/c.jpg"]);
  const [gone] = draft.toLook();
  draft.remove(gone);
  draft.found(gone, faces(1));
  assert.equal(draft.chosen().length, 1);
  draft.remove(draft.photos[0]);
  assert.equal(draft.isReady(), false);
});

test("a photo comes once, and only so many", () => {
  const draft = new AddDraft();
  assert.equal(draft.add(["/a.jpg", "/a.jpg"]), true);
  assert.equal(draft.add(["/a.jpg"]), true);
  assert.equal(draft.photos.length, 1);
  assert.equal(draft.add(Array.from({ length: MOST_PHOTOS }, (_, i) => `/${i}.jpg`)), false);
  assert.equal(draft.photos.length, MOST_PHOTOS);
});

test("a face nobody can see is not to be chosen, and the one that is left is not chosen by itself", () => {
  const draft = new AddDraft();
  draft.add(["/a.jpg"]);
  const [photo] = draft.photos;
  draft.found(photo, [{ ...faces(1)[0], picture: "" }, { ...faces(1)[0], index: 1 }]);
  assert.deepEqual(draft.chosen(), []);
  assert.equal(draft.toChoose(), 1);
  draft.choose(photo, 1);
  assert.deepEqual(draft.chosen(), [{ path: "/a.jpg", index: 1 }]);
  // Its picture turns out to be none.
  draft.unseen(photo, 1);
  assert.equal(photo.state, "none");
  assert.deepEqual(draft.chosen(), []);
});

test("a picture that fails leaves the choice of the user alone", () => {
  const draft = draftOf(3);
  const [photo] = draft.photos;
  draft.choose(photo, 1);
  draft.unseen(photo, 0);
  assert.equal(photo.chosen, 1);
  // The chosen one itself: the last one does not take its place.
  draft.unseen(photo, 1);
  assert.equal(photo.chosen, null);
  assert.equal(draft.toChoose(), 1);
  const other = draftOf(2);
  other.unseen(other.photos[0], 0);
  assert.equal(other.toChoose(), 1);
});

test("photos Base forgot are looked at again", () => {
  const draft = draftOf(1, 2, 0);
  draft.choose(draft.photos[1], 1);
  draft.again();
  assert.deepEqual(draft.chosen(), []);
  assert.equal(draft.looking(), true);
  assert.deepEqual(draft.toLook().map(({ name }) => name), ["0.jpg", "1.jpg"]);
  assert.equal(draft.photos[2].state, "none");
});

test("the name of a file", () => {
  assert.equal(fileName("/photos/Ein Bild.jpg"), "Ein Bild.jpg");
  assert.equal(fileName("C:\\photos\\a.jpg"), "a.jpg");
  assert.equal(fileName("a.jpg"), "a.jpg");
});

test("why nobody can be added", () => {
  const state = { model: "ready", on: true };
  assert.deepEqual(whyNot(state), { can: true, why: null });
  assert.deepEqual(whyNot({ ...state, on: false }), { can: false, why: "people.add.off" });
  assert.deepEqual(whyNot({ ...state, model: "missing" }), { can: false, why: "people.add.no_model" });
  assert.deepEqual(whyNot({ model: "broken", on: false }), { can: false, why: "people.add.no_model" });
  assert.deepEqual(whyNot({ ...state, model: "loading" }), { can: false, why: "people.add.loading" });
  assert.deepEqual(whyNot(null), { can: false, why: null });
});
