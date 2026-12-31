import test from "node:test";
import assert from "node:assert/strict";

const { canMove, changes, counter, cropNote, cropPosition, cropToStart, cropWaits, editError, failureLine, goneLine, hasEmoji, hasText, inOrder, isPrinted, isThere, leftOutPartOf, moveCrop, offerNotes, partOf, placeName, placeOf, quotesLost, setText, speakWith, spotLabel, textEdited, textOf, textPlace, tileLabels, tilesOf, typedText, typedWish, wishStays, writeError, writeLock } =
  await import("../src/book-edit-logic.ts");
const { de } = await import("../src/i18n/de.ts");

const say = (key, values = {}) => de[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? ""));
speakWith(say);

const near = (is, want) => assert.ok(Math.abs(is - want) < 1e-9, `${is} is not ${want}`);
const form = (suggested, edited = null, by_model = false) => ({ suggested, edited, by_model });
const quote = (day, second = false) => ({ Quote: { day, second } });

// 15 January, 10:12 and on, as a clock on the spot showed it.
const at = (minute) => Date.UTC(2027, 0, 15, 10, minute);
const photoForm = (minute, more = {}) => ({
  width: 4000, height: 3000, taken: at(minute), caption: form("Am Steg"), crop: { x: 0.5, y: 0.5 }, crop_edited: false, left_out: false, ...more,
});
const spot = (kind, x, y, w, h, more) => ({ kind, x, y, w, h, ...more });
const part = (more = {}) => ({
  key: "k", left_out: false, spots: [], layouts: 3, layout_edited: false, photos: [], texts: [], ...more,
});

/** A book of one day on two spreads; `more` replaces parts of it. */
function bookWith(more = {}) {
  return {
    entry: { id: "b" },
    title: form("Rund um den See"),
    cover: { photo: "a", suggested: "a" },
    photos: { a: photoForm(12), b: photoForm(20), c: photoForm(30) },
    days: [{ heading: "Freitag, 15. Januar", text: form("Früh los."), quote: form("Der Weg ist zu."), second: form("") }],
    most: { title: 80, caption: 120, day_text: 900, quote: 240 },
    parts: [
      part({ texts: ["Title"], layouts: 0, spots: [spot("title", 20, 156, 257, 46), spot("cover", 78.5, 38, 140, 105, { photo: "a" })] }),
      part({
        photos: [{ photo: "a", suggested: "a" }],
        texts: [{ DayText: 0 }, quote(0)],
        spots: [
          spot("day_text", 20, 20, 100, 60, { day: 0 }),
          spot("quote", 20, 100, 100, 40, { day: 0 }),
          spot("photo", 320, 20, 200, 150, { photo: "a" }),
          spot("caption", 320, 170, 200, 8, { photo: "a" }),
        ],
      }),
      part({
        photos: [{ photo: "b", suggested: "b" }],
        texts: [quote(0, true)],
        spots: [spot("photo", 20, 20, 200, 150, { photo: "b" }), spot("caption", 20, 170, 200, 8, { photo: "b" })],
      }),
      part({ layouts: 0 }),
    ],
    ...more,
  };
}

const [photo, middle] = [{ width: 4000, height: 3000 }, { x: 0.5, y: 0.5 }];
const place = { width: 200, height: 100 };
const same = { width: 200, height: 150 };

test("the crop stops at the edge of the photo", () => {
  // The place shows two thirds of the height: the centre stays a third away from the edges.
  const lowest = moveCrop(middle, 0, 9999, photo, place);
  assert.equal(lowest.x, 0.5);
  near(lowest.y, 1 / 3);
  near(moveCrop(middle, 0, -9999, photo, place).y, 2 / 3);
});
test("the photo follows the mouse", () => {
  // It is 150 high there: 15 down shows a tenth more of what lies above.
  near(moveCrop(middle, 0, 15, photo, place).y, 0.4);
  // Upright places cut off the sides.
  near(moveCrop(middle, 30, 0, photo, { width: 100, height: 150 }).x, 0.35);
});
test("a photo that fits cannot be moved", () => {
  assert.deepEqual(moveCrop(middle, 20, 20, photo, same), middle);
  assert.equal(canMove(photo, same), false);
  assert.equal(canMove(photo, { width: 200, height: 149.9 }), false);
  assert.equal(canMove(photo, place), true);
});
test("a crop nearer to the edge than can be shown moves at once", () => {
  near(moveCrop({ x: 0.5, y: 0 }, 0, -15, photo, place).y, 1 / 3 + 0.1);
});
test("the preview shows what the page will show", () => {
  assert.deepEqual(cropPosition(middle, photo, place), { x: 50, y: 50 });
  near(cropPosition({ x: 0.5, y: 0.1 }, photo, place).y, 0);
  near(cropPosition({ x: 0.5, y: 2 / 3 }, photo, place).y, 100);
  near(cropPosition({ x: 0.5, y: 0.4 }, photo, place).y, 20);
});

test("a cleared quote can be brought back", () => {
  const book = bookWith();
  book.days[0].second = form("Und der See ist zu.", "");
  const found = changes(book, 2);
  assert.deepEqual(found[0].undo, { Quote: { day: 0, second: true, text: null } });
  assert.equal(found[0].text, "Zweites Zitat zu Freitag, 15. Januar geleert");
});
test("nothing changed, nothing to bring back", () => {
  for (const i of [0, 1, 2, 3]) assert.deepEqual(changes(bookWith(), i), []);
});
test("every change of a spread can be brought back", () => {
  const book = bookWith();
  book.parts[1] = { ...book.parts[1], layout_edited: true, photos: [{ photo: "a", suggested: "c" }, { photo: "b", suggested: "b" }] };
  book.photos.a = photoForm(12, { crop_edited: true, caption: form("Am Steg", "Am Ufer", true) });
  book.photos.b = photoForm(20, { left_out: true, crop_edited: true, caption: form("x", "y") });
  book.days[0].text = form("Früh los.", "Spät los.");
  assert.deepEqual(changes(book, 1).map(({ text, undo }) => [text, undo]), [
    ["Andere Aufteilung gewählt", { Layout: { spread: 0, next: false } }],
    ["Text zu Freitag, 15. Januar geändert", { DayText: { day: 0, text: null } }],
    ["Foto um 10:12 ausgetauscht", { Replace: { spread: 0, photo: "a", with: null } }],
    ["Ausschnitt verschoben: Foto um 10:12", { Crop: { photo: "a", crop: null } }],
    ["Bildunterschrift zum Foto um 10:12 neu geschrieben", { Caption: { photo: "a", text: null } }],
    // Of what is not seen, only that it is left out.
    ["Foto um 10:20 weggelassen", { LeaveOut: { spread: 0, photo: "b", out: false } }],
  ]);
});
test("the cover has its own changes", () => {
  const book = bookWith({ title: form("Rund um den See", ""), cover: { photo: "b", suggested: "a" } });
  book.photos.b = photoForm(20, { crop_edited: true });
  assert.deepEqual(changes(book, 0).map(({ text, undo }) => [text, undo]), [
    ["Titel geleert", { Title: null }],
    ["Titelfoto ausgetauscht", { Cover: null }],
    ["Ausschnitt verschoben: Titelfoto", { Crop: { photo: "b", crop: null } }],
  ]);
});
test("a changed quote without a place says so", () => {
  const book = bookWith();
  book.days[0].second = form("", "Oben war es kalt.");
  assert.equal(changes(book, 2)[0].text, "Zweites Zitat zu Freitag, 15. Januar geändert, hat auf dieser Seite aber keinen Platz");
});
test("a change belongs to the place that is chosen", () => {
  const book = bookWith();
  book.photos.a = photoForm(12, { crop_edited: true, caption: form("Am Steg", "") });
  const [crop, caption] = changes(book, 1);
  assert.equal(crop.place, "photo:a");
  assert.equal(caption.place, "caption:a");
});

test("Tab goes along the left page, then the right one, each photo before its caption", () => {
  const spots = [
    spot("photo", 460, 21, 100, 75, { photo: "d" }), spot("caption", 460, 96, 100, 8, { photo: "d" }),
    spot("photo", 320, 20, 100, 75, { photo: "c" }), spot("caption", 320, 95, 100, 8, { photo: "c" }),
    spot("photo", 20, 90, 200, 90, { photo: "a" }), spot("caption", 20, 180, 200, 8, { photo: "a" }),
    spot("day_text", 20, 20, 100, 60, { day: 0 }),
  ];
  assert.deepEqual(inOrder(spots).map((s) => placeOf(s).key), [
    "day:0", "photo:a", "caption:a", "photo:c", "caption:c", "photo:d", "caption:d",
  ]);
});
test("a place says what it is", () => {
  const book = bookWith();
  const names = book.parts[1].spots.map((s) => spotLabel(book, placeOf(s)));
  assert.deepEqual(names, [
    "Text zu Freitag, 15. Januar: Früh los.",
    "Zitat zu Freitag, 15. Januar: Der Weg ist zu.",
    "Foto um 10:12",
    "Bildunterschrift zum Foto um 10:12: Am Steg",
  ]);
  book.photos.a = photoForm(12, { taken: null, caption: form("Am Steg", "") });
  assert.equal(placeName(book, placeOf(book.parts[1].spots[2])), "Foto");
  assert.equal(spotLabel(book, placeOf(book.parts[1].spots[3])), "Bildunterschrift zum Foto: leer");
});
test("a text stays chosen without a place, a photo does not", () => {
  const book = bookWith();
  assert.equal(isThere(book, 2, textPlace(quote(0, true))), true);
  assert.equal(isThere(book, 1, textPlace({ Caption: "a" })), true);
  assert.equal(isThere(book, 1, { key: "photo:b", what: "photo", photo: "b" }), false);
  assert.equal(isThere(book, 0, { key: "cover", what: "cover", photo: "gone before" }), true);
  assert.equal(isThere(book, 9, textPlace("Title")), false);
  book.parts[1].left_out = true;
  assert.equal(isThere(book, 1, textPlace({ Caption: "a" })), false);
});
test("the part of a text is found again", () => {
  const book = bookWith();
  assert.equal(partOf(book, textPlace("Title")), 0);
  assert.equal(partOf(book, textPlace({ Caption: "b" })), 2);
  assert.equal(partOf(book, textPlace({ Caption: "c" })), null);
});

test("the counter counts as the core does", () => {
  assert.deepEqual(counter(bookWith(), "Title", "  Am See 🏔  "), { text: "8 von 80 Zeichen", over: false });
  assert.equal(counter(bookWith(), "Title", "x".repeat(81)).over, true);
  assert.equal(counter(bookWith(), quote(0), "🏔".repeat(240)).over, false);
});
test("a title and a caption are one line, other texts keep theirs", () => {
  assert.equal(typedText("Title", " Am\nSee "), "Am See");
  assert.equal(typedText({ DayText: 0 }, " Früh.\nSpät. "), "Früh.\nSpät.");
});
test("texts are read and set by their name", () => {
  const book = bookWith();
  assert.equal(textOf(book, { Caption: "a" }).suggested, "Am Steg");
  assert.equal(textOf(book, quote(0)).suggested, "Der Weg ist zu.");
  assert.equal(textOf(book, { Caption: "nobody" }), null);
  assert.deepEqual(setText("Title", ""), { Title: "" });
  assert.deepEqual(setText({ Caption: "a" }, "x"), { Caption: { photo: "a", text: "x" } });
  assert.deepEqual(setText({ DayText: 1 }, null), { DayText: { day: 1, text: null } });
  assert.deepEqual(setText(quote(0, true), "x"), { Quote: { day: 0, second: true, text: "x" } });
  for (const which of ["Title", { Caption: "a" }, { DayText: 1 }, quote(0, true)]) {
    assert.deepEqual(textEdited(setText(which, "x")), which);
    assert.deepEqual(textEdited({ Take: { which, text: "x" } }), which);
  }
  assert.equal(textEdited({ Cover: null }), null);
});

test("the cover offers the photos of the pages first, a spread the unused ones", () => {
  const candidate = (photo, used) => ({ photo, used, taken: null, in_book: true });
  const found = { photos: [candidate("a", false), candidate("b", false), candidate("c", true), candidate("d", true)], gone: 0 };
  const ids = (cover) => tilesOf(found, cover).map(({ photo }) => photo).join("");
  assert.equal(ids(false), "abcd");
  assert.equal(ids(true), "cdab");
});
test("a search leaves out photos, but not their order", () => {
  const candidate = (photo, used) => ({ photo, used, taken: null, in_book: true });
  const found = { photos: [candidate("a", false), candidate("b", false), candidate("c", true), candidate("d", true)], gone: 0 };
  const ids = (cover, hits) => tilesOf(found, cover, hits).map(({ photo }) => photo).join("");
  // The search has its own order, and may know photos that are no choice here.
  assert.equal(ids(false, new Set(["d", "x", "b", "a"])), "abd");
  assert.equal(ids(true, new Set(["d", "x", "b", "a"])), "dab");
  assert.equal(ids(false, new Set()), "");
  assert.equal(ids(false, null), "abcd");
});
test("what is unfit for a book is shown only when a search finds it", () => {
  const candidate = (photo, unfit) => ({ photo, used: false, taken: null, in_book: true, unfit });
  const found = { photos: [candidate("a", false), candidate("b", true), candidate("c", true)], gone: 0 };
  const ids = (hits) => tilesOf(found, false, hits).map(({ photo }) => photo).join("");
  assert.equal(ids(null), "a");
  assert.equal(ids(new Set(["a", "c"])), "ac");
});
test("if nobody can tell what is unfit, that is said, and not that there is no other photo", () => {
  const candidate = (used, unfit) => ({ photo: "a", used, taken: null, in_book: true, unfit });
  const notes = (photos, more, cover = false, hits = null) => offerNotes({ photos, gone: 0, unread: null, ...more }, cover, hits);
  const [none, hint, unread] = ["books.photo.none", "books.photo.used.hint", "books.photo.unread"].map((key) => de[key]);
  assert.deepEqual(notes([], {}), { note: none, rest: "" });
  assert.deepEqual(notes([candidate(false, true)], {}), { note: none, rest: "" });
  assert.deepEqual(notes([candidate(false, true)], { unread: "book_damaged" }), { note: "", rest: unread });
  assert.deepEqual(notes([candidate(true, false)], { unread: "book_damaged", gone: 1 }), { note: hint, rest: `${unread} 1 Foto gibt es nicht mehr.` });
  assert.deepEqual(notes([candidate(true, false)], {}, true), { note: "", rest: "" });
  // A search shows what it finds, whatever it is.
  assert.deepEqual(notes([candidate(false, true)], { unread: "book_damaged" }, false, new Set(["a"])), { note: "", rest: "" });
});
test("the labels of the photos to choose from are counted among themselves", () => {
  const labels = (all, labelled, unlabelled) => tileLabels(all, { found: Array(labelled), unlabelled });
  assert.deepEqual(labels(8, 5, 3), { all: 8, unlabelled: 3, can: true, searchable: true });
  // Two whose tour is deleted: they have no label, and never get one.
  assert.deepEqual(labels(8, 5, 1), { all: 8, unlabelled: 3, can: true, searchable: true });
  assert.deepEqual(labels(8, 5, 0), { all: 8, unlabelled: 3, can: false, searchable: true });
  assert.deepEqual(labels(8, 0, 8), { all: 8, unlabelled: 8, can: true, searchable: false });
  // With one there is nothing to search for.
  assert.equal(labels(1, 1, 0), null);
  assert.equal(labels(0, 0, 0), null);
});
test("with somebody named the photos to choose from can be searched without any label", () => {
  const none = { found: [], unlabelled: 8 };
  assert.deepEqual(tileLabels(8, none, true), { all: 8, unlabelled: 8, can: true, searchable: true });
  assert.deepEqual(tileLabels(8, none, false), { all: 8, unlabelled: 8, can: true, searchable: false });
  assert.equal(tileLabels(1, none, true), null);
});
test("photos that are gone are told", () => {
  assert.equal(goneLine(0), "");
  assert.equal(goneLine(1), "1 Foto gibt es nicht mehr.");
  assert.equal(goneLine(3), "3 Fotos gibt es nicht mehr.");
});

test("why a change did not work depends on what was tried", () => {
  const swap = { Replace: { spread: 0, photo: "a", with: "b" } };
  assert.equal(editError({ code: "book_no_other" }, swap), de["books.edit.error.no_swap"]);
  assert.equal(editError({ code: "book_no_other" }, { Layout: { spread: 0, next: true } }), de["books.edit.error.no_layout"]);
  assert.equal(editError({ code: "book_too_long", most: 120 }, { Caption: { photo: "a", text: "x" } }), "Der Text ist zu lang: höchstens 120 Zeichen.");
  assert.equal(editError({ code: "io" }, swap), null);
});
test("why no text was written is said without technical words", () => {
  for (const code of ["book_busy", "book_rewriting", "model_gone", "no_model", "ollama_silent", "ollama_old", "ollama_error", "not_here", "book_not_here", "wish_too_long"]) {
    assert.ok(writeError(code), code);
  }
  assert.equal(writeError("io"), null);
});
test("a wish is one line, and none if nothing is typed", () => {
  assert.equal(typedWish("  Wetter weg,\n\n dafür die  Hütte "), "Wetter weg, dafür die Hütte");
  assert.equal(typedWish(""), null);
  assert.equal(typedWish(" \n "), null);
});
test("a wish stays until another text is chosen", () => {
  const of = { book: "a", key: "day:0" };
  assert.equal(wishStays(of, "a", "day:0"), true);
  assert.equal(wishStays(of, "a", "title"), false);
  assert.equal(wishStays(of, "b", "day:0"), false);
  // Forgotten, or none yet.
  assert.equal(wishStays(null, "a", "day:0"), false);
});
test("writing anew is locked with a reason", () => {
  const models = (writer, problem = null) => ({ used: { judge: null, writer }, problem });
  assert.equal(writeLock(false, models("pen:1"), false), "");
  // Not known yet: the core knows.
  assert.equal(writeLock(false, null, false), "");
  assert.equal(writeLock(true, models("pen:1"), false), de["books.write.making"]);
  assert.equal(writeLock(false, models(null, "no_model"), false), de["books.write.no_model"]);
  // It may have been started meanwhile: a click asks it.
  assert.equal(writeLock(false, models(null, "ollama_silent"), false), "");
  assert.equal(writeLock(false, models("pen:1"), true), de["books.write.other"]);
});

test("moving a photo again goes on from where it was let go", () => {
  const here = { book: "b", key: "photo:a", photo: "a" };
  const last = { ...here, told: { x: 0.5, y: 0.367 } };
  assert.deepEqual(cropToStart(last, here, middle), { x: 0.5, y: 0.367 });
  // Another place, another photo on it, or the same photo in another book.
  assert.deepEqual(cropToStart(last, { ...here, key: "cover" }, middle), middle);
  assert.deepEqual(cropToStart(last, { ...here, photo: "b" }, middle), middle);
  assert.deepEqual(cropToStart(last, { ...here, book: "c" }, middle), middle);
  assert.deepEqual(cropToStart(null, here, middle), middle);
});
test("moving a photo waits until the suggested crop is back", () => {
  const book = bookWith();
  book.photos.a = photoForm(12, { crop_edited: true });
  assert.equal(cropWaits(book, "a", "a"), true);
  assert.equal(cropWaits(book, "b", "a"), false);
  assert.equal(cropWaits(book, "a", null), false);
  assert.equal(cropWaits(bookWith(), "a", "a"), false);
});
test("a text is printed if its place is on a page that is", () => {
  const book = bookWith();
  const caption = setText({ Caption: "b" }, "x");
  assert.equal(isPrinted(book, caption), true);
  assert.equal(isPrinted(book, setText(quote(0), "x")), true);
  assert.equal(isPrinted(book, setText({ DayText: 0 }, "x")), true);
  // The photo was replaced: it is on no page.
  assert.equal(isPrinted(book, setText({ Caption: "c" }, "x")), false);
  // Another layout has no place for the quote and the text of the day: they can be chosen, but are not printed.
  const { spots } = book.parts[1];
  book.parts[1].spots = spots.filter(({ kind }) => kind !== "quote" && kind !== "day_text");
  for (const which of [quote(0), { DayText: 0 }, quote(0, true)]) {
    assert.equal(partOf(book, textPlace(which)) !== null, true);
    assert.equal(isPrinted(book, setText(which, "x")), false);
  }
  assert.equal(leftOutPartOf(book, textPlace({ Caption: "c" })), null);
  assert.equal(leftOutPartOf(book, textPlace({ Caption: "b" })), null);
  // A left out part has no spots any more, but still its photos and texts.
  book.parts[2] = { ...book.parts[2], left_out: true, spots: [] };
  assert.equal(isPrinted(book, caption), false);
  assert.equal(leftOutPartOf(book, textPlace({ Caption: "b" })), 2);
  assert.equal(leftOutPartOf(book, textPlace(quote(0, true))), 2);
  book.photos.b.left_out = true;
  assert.equal(leftOutPartOf(book, textPlace({ Caption: "b" })), null);
});
test("emojis are found, letters and signs are not taken for some", () => {
  for (const text of ["Am See 🏔", "👍🏽", "🇩🇪", "👨‍👩‍👧", "❤️", "❤", "☀", "1️⃣", "🏴󠁧󠁢󠁥󠁮󠁧󠁿", "🥾 los"]) assert.equal(hasEmoji(text), true, text);
  for (const text of ["", "Früh über 1.200 m – „los“ … 5 €, 20 °C", "ä ö ü ß é", "#1 * 2", "© ® ™", "→ ½ ² ′", "山"]) {
    assert.equal(hasEmoji(text), false, text);
  }
});
test("why a photo cannot be moved is said only when its page is in sight", () => {
  assert.equal(cropNote(true, true, true), de["books.photo.crop.hint"]);
  assert.equal(cropNote(false, true, true), "");
  assert.equal(cropNote(false, false, true), de["books.photo.crop.lock"]);
  assert.equal(cropNote(false, false, false), "");
});
test("photos of the same minute are told apart, and only they", () => {
  const book = bookWith();
  book.photos.b = photoForm(12, { taken: at(12) + 30_000, caption: form("x", "y") });
  const named = (id) => placeName(book, { key: `photo:${id}`, what: "photo", photo: id });
  assert.deepEqual(["a", "b", "c"].map(named), ["Foto um 10:12", "Foto um 10:12 (2)", "Foto um 10:30"]);
  assert.equal(changes(book, 2)[0].text, "Bildunterschrift zum Foto um 10:12 (2) geändert");
  // The same time of another day is another photo to anyone.
  book.photos.c = photoForm(12, { taken: at(12) + 86_400_000 });
  assert.equal(named("c"), "Foto um 10:12");
  book.photos.a = photoForm(0, { taken: null });
  book.photos.c = photoForm(0, { taken: null });
  assert.deepEqual(["a", "c"].map(named), ["Foto", "Foto (2)"]);
});
test("a quote without a place that nobody changed is told", () => {
  const book = bookWith();
  assert.equal(quotesLost(book, 1), "");
  book.days[0].second = form("Und der See ist zu.");
  assert.equal(quotesLost(book, 2), "Ein Zitat hat neben diesen Fotos keinen Platz. Vielleicht passt es, wenn du ein Foto weglässt.");
  book.parts[2].texts = [quote(0), quote(0, true)];
  assert.equal(quotesLost(book, 2), "2 Zitate haben neben diesen Fotos keinen Platz. Vielleicht passt eins, wenn du ein Foto weglässt.");
  book.parts[2].left_out = true;
  assert.equal(quotesLost(book, 2), "");
  // A changed one is in the list of changes.
  book.parts[2] = { ...book.parts[2], left_out: false, texts: [quote(0, true)] };
  book.days[0].second = form("Und der See ist zu.", "Zu.");
  assert.equal(quotesLost(book, 2), "");
});
test("whether a book has the text of an edit", () => {
  const book = bookWith({ title: form("Rund um den See", "Am See") });
  assert.equal(hasText(book, { Title: "Am See" }), true);
  assert.equal(hasText(book, { Title: "Am Berg" }), false);
  assert.equal(hasText(book, { Title: null }), false);
  assert.equal(hasText(book, { Take: { which: { DayText: 0 }, text: "Früh los." } }), true);
  assert.equal(hasText(book, setText(quote(0), null)), true);
  assert.equal(hasText(book, setText({ Caption: "nobody" }, null)), false);
  assert.equal(hasText(book, { Cover: null }), false);
});
test("a failure names what is not in sight", () => {
  const book = bookWith();
  const edit = setText({ DayText: 0 }, "x");
  const layout = { Layout: { spread: 0, next: true } };
  assert.equal(failureLine("Zu lang.", edit, book, true, "day:0"), "Zu lang.");
  assert.equal(failureLine("Zu lang.", edit, book, true, null), "Text zu Freitag, 15. Januar ist nicht gespeichert. Zu lang.");
  assert.equal(failureLine("Zu lang.", edit, book, false, null), "„Rund um den See“: Text zu Freitag, 15. Januar ist nicht gespeichert. Zu lang.");
  assert.equal(failureLine("Geht nicht.", layout, book, true, null), "Geht nicht.");
  assert.equal(failureLine("Geht nicht.", layout, book, false, null), "„Rund um den See“: Geht nicht.");
  assert.equal(failureLine("Geht nicht.", edit, undefined, false, null), "Geht nicht.");
});
