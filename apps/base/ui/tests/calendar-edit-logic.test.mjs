import test from "node:test";
import assert from "node:assert/strict";

const { calendarKind, copyTitle, countTo, listsOf, sheetActions, speakWith } = await import("../src/calendar-edit-logic.ts");
const pages = await import("../src/page-edit-logic.ts");
const { monthShort, takenName, takenText, tileName, undoneText } = pages;
const { de } = await import("../src/i18n/de.ts");

const say = (key, values = {}) => de[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? ""));
speakWith(say, () => "de");
pages.speakWith(say, () => "de");

// What the calendar shares with the review, with what it has of its own.
const placesOn = (made, at) => pages.placesOn(calendarKind, made, at);
const followed = (before, after, at, key, wanted) => pages.followed(calendarKind, before, after, { at, key }, wanted)?.key ?? null;
const photoActions = (made, at, key) => pages.photoActions(calendarKind, made, at, key);
const exchange = (made, at, key, photo) => pages.exchange(calendarKind, made, at, key, photo);
const leaveOut = (made, at, key) => pages.leaveOut(calendarKind, made, at, key);
const whatChanged = (before, after, at) => pages.whatChanged(calendarKind, before, after, at);
const tilesOf = (offer, at, before) => pages.tilesOf(listsOf(offer, at), before);
const markOf = (made, photo, at, key) => pages.markOf(calendarKind, made, photo, at, key);

const NAMES = ["Deckblatt", "Januar 2028", "Februar 2028", "März 2028"];

const shown = (crop_edited = false, x = 0.5) => ({ width: 3000, height: 2000, crop: { x, y: 0.5 }, crop_edited });
/** Fields side by side, each with a photo or `null`. */
const page = (at, photos, more = {}) => ({
  name: NAMES[at],
  key: `key of ${JSON.stringify([at, photos, more])}`,
  month: at === 0 ? null : [2028, at],
  as_proposed: true,
  other_cut: photos.length > 1,
  other_colour: true,
  fields: photos.map((photo, i) => ({ x: i * 100, y: 0, w: 99, h: 168, photo, shown: photo && shown(), from: null })),
  entries: [],
  coarse: [],
  no_room: [],
  ...more,
});
const made = (pages, more = {}) => ({
  title: "2028",
  below: "Unser Jahr",
  title_at: { x: 215, y: 80, w: 72, h: 25 },
  below_at: { x: 215, y: 110, w: 72, h: 8 },
  holidays: { land: "bayern", regional: [] },
  own: [],
  hidden: [],
  pages,
  ...more,
});
const usual = () => made([page(0, ["c"]), page(1, ["a", "b"]), page(2, ["d", "e", null]), page(3, ["f"])]);

test("the photos of a sheet are read in rows and counted", () => {
  const sheet = page(1, ["a", "b", null, "d"]);
  // As the core tells them: the large one, then the others from top to bottom.
  const at = [[100, 0], [0, 84.6], [200, 0], [0, 0]];
  sheet.fields = sheet.fields.map((field, i) => ({ ...field, x: at[i][0], y: at[i][1] }));
  const places = placesOn(made([page(0, ["c"]), sheet]), 1);
  assert.deepEqual(places.map(({ key }) => key), ["photo:d", "photo:a", "empty:2", "photo:b"]);
  assert.deepEqual(places.map(({ label }) => label), ["Foto 1 von 4", "Foto 2 von 4", "Feld 3 von 4, leer: Foto wählen", "Foto 4 von 4"]);
  assert.deepEqual(places.map(({ text }) => text), [undefined, undefined, "Foto wählen", undefined]);
});

test("the only photo of a sheet is not counted", () => {
  assert.deepEqual(placesOn(usual(), 3).map(({ label }) => label), ["Foto"]);
  assert.deepEqual(placesOn(made([page(0, [null]), page(1, [null])]), 1).map(({ label }) => label), ["Leeres Feld: Foto wählen"]);
});

test("on the cover there are the photo, the title and the line below", () => {
  const places = placesOn(usual(), 0);
  assert.deepEqual(places.map(({ key }) => key), ["photo:c", "title", "below"]);
  assert.deepEqual(places.map(({ label }) => label), ["Foto auf dem Deckblatt", "Titel: 2028", "Zeile darunter: Unser Jahr"]);
  const bare = made([page(0, [null])], { title: "", title_at: null, below: "", below_at: null });
  assert.deepEqual(placesOn(bare, 0).map(({ key }) => key), ["empty:0"]);
  assert.deepEqual(placesOn(usual(), 9), []);
});

test("a sheet offers only what does something", () => {
  const calendar = { undo: false, made: usual() };
  assert.deepEqual(sheetActions(calendar, 1), { cut: true, count: 2, colour: true, proposed: false });
  assert.deepEqual(sheetActions(calendar, 3), { cut: false, count: 1, colour: true, proposed: false });
  // The cover has one photo, in one place.
  assert.deepEqual(sheetActions(calendar, 0), { cut: false, count: null, colour: true, proposed: false });
  calendar.made.pages[1] = page(1, ["a", "b"], { as_proposed: false, other_colour: false });
  assert.deepEqual(sheetActions(calendar, 1), { cut: true, count: 2, colour: false, proposed: true });
  // Nobody knows how it was made.
  calendar.made.pages[1].as_proposed = null;
  assert.equal(sheetActions(calendar, 1).proposed, false);
});

test("a photo offers only what does something", () => {
  const calendar = usual();
  assert.deepEqual(photoActions(calendar, 1, "photo:a"), { other: "other", crop: true, automatic: false, out: true });
  assert.deepEqual(photoActions(calendar, 0, "photo:c"), { other: "other", crop: true, automatic: false, out: false });
  assert.deepEqual(photoActions(calendar, 2, "empty:2"), { other: "choose", crop: false, automatic: false, out: true });
  calendar.pages[1].fields[0].shown = shown(true);
  assert.equal(photoActions(calendar, 1, "photo:a").automatic, true);
  assert.equal(photoActions(calendar, 1, "photo:gone"), null);
  assert.equal(photoActions(calendar, 0, "title"), null);
});

test("an empty field of a sheet with nothing else cannot be left out", () => {
  const calendar = made([page(0, ["c"]), page(1, [null])]);
  assert.equal(photoActions(calendar, 1, "empty:0").out, false);
});

test("an edit names the photo that is there now", () => {
  const calendar = usual();
  assert.deepEqual(exchange(calendar, 1, "photo:b", "x"), { photo: { sheet: 0, field: 1, with: "x", seen: "b" } });
  assert.deepEqual(exchange(calendar, 2, "empty:2", "x"), { photo: { sheet: 1, field: 2, with: "x", seen: null } });
  assert.deepEqual(exchange(calendar, 0, "photo:c", "x"), { cover_photo: { with: "x", seen: "c" } });
  assert.deepEqual(leaveOut(calendar, 2, "photo:e"), { leave_out: { sheet: 1, field: 1, seen: "e" } });
  assert.deepEqual(leaveOut(calendar, 2, "empty:2"), { leave_out: { sheet: 1, field: 2, seen: null } });
  // It stands in another field since.
  calendar.pages[1] = page(1, ["b", "a"]);
  assert.deepEqual(exchange(calendar, 1, "photo:b", "x"), { photo: { sheet: 0, field: 0, with: "x", seen: "b" } });
});

test("a photo that is gone from its page is not exchanged for another one", () => {
  const changed = (e) => e.code === "calendar_changed";
  assert.throws(() => exchange(usual(), 1, "photo:gone", "x"), changed);
  assert.throws(() => leaveOut(usual(), 1, "photo:gone"), changed);
  assert.throws(() => exchange(usual(), 2, "empty:0", "x"), changed);
  assert.throws(() => leaveOut(usual(), 9, "photo:a"), changed);
});

test("what is so already is not asked for", () => {
  assert.equal(exchange(usual(), 1, "photo:b", "b"), null);
  assert.equal(countTo(usual(), 1, 2), null);
  assert.deepEqual(countTo(usual(), 1, 4), { count: { sheet: 0, count: 4 } });
  assert.equal(countTo(usual(), 0, 2), null);
});

test("the photo that came into a field is the chosen one", () => {
  const before = usual();
  const now = made([page(0, ["c"]), page(1, ["x", "a"]), page(2, ["d", "e", null]), page(3, ["f"])]);
  assert.equal(followed(before, now, 1, "photo:b", "x"), "photo:x");
  // The calendar has it under another id.
  assert.equal(followed(before, now, 1, "photo:b", "x under another id"), "photo:x");
  assert.equal(followed(before, now, 1, "photo:a"), "photo:a");
  // Taken back, whatever was asked for.
  assert.equal(followed(now, before, 1, "photo:x"), "photo:b");
});

test("a field that is empty again stays the chosen one", () => {
  const before = usual();
  const filled = made([page(0, ["c"]), page(1, ["a", "b"]), page(2, ["d", "e", "x"]), page(3, ["f"])]);
  assert.equal(followed(filled, before, 2, "photo:x"), "empty:2");
});

test("what is gone is not chosen any more", () => {
  const before = usual();
  const fewer = made([page(0, ["c"]), page(1, ["a"]), page(2, ["d", "e", "x"]), page(3, ["f"])]);
  assert.equal(followed(before, fewer, 1, "photo:b"), null);
  assert.equal(followed(before, fewer, 2, "empty:2"), "photo:x");
  assert.equal(followed(before, before, 2, "empty:2"), "empty:2");
  // Two came at once: nobody knows which one is meant.
  const others = made([page(0, ["c"]), page(1, ["x", "y"]), page(2, ["d", "e", null]), page(3, ["f"])]);
  assert.equal(followed(before, others, 1, "photo:b"), null);
  assert.equal(followed(before, others, 0, "title"), "title");
  assert.equal(followed(before, { ...others, title_at: null }, 0, "title"), null);
});

const change = (alter) => {
  const [before, after] = [usual(), usual()];
  alter(after);
  return (at) => whatChanged(before, after, at);
};

test("what was taken back is told, with the page it is on", () => {
  assert.deepEqual(change(() => undefined)(2), null);
  const colour = change((now) => (now.pages[2].key = "another colour"));
  assert.deepEqual(colour(2), { what: "Farbe", at: 2 });
  assert.deepEqual(colour(1), { what: "Farbe", at: 2 });
  assert.deepEqual(change((now) => (now.pages[1] = page(1, ["a", "x"])))(1), { what: "Foto", at: 1 });
  assert.deepEqual(change((now) => (now.pages[1] = page(1, ["x", "y"])))(1), { what: "Fotos", at: 1 });
  assert.deepEqual(change((now) => (now.pages[1] = page(1, ["a", "b", "x"])))(1), { what: "Zahl der Fotos", at: 1 });
  assert.deepEqual(change((now) => (now.pages[1] = page(1, ["b", "a"])))(1), { what: "Plätze der Fotos", at: 1 });
  assert.deepEqual(change((now) => (now.pages[1].fields[0].w = 120))(1), { what: "Aufteilung", at: 1 });
  assert.deepEqual(change((now) => (now.pages[1].fields[0].shown = shown(true, 0.7)))(1), { what: "Ausschnitt", at: 1 });
});

test("the crop is told also if the page looks the same", () => {
  assert.deepEqual(change((now) => (now.pages[3].fields[0].shown = shown(true)))(0), { what: "Ausschnitt", at: 3 });
});

test("two pages that exchanged a photo are told from where the user is", () => {
  const swap = change((now) => {
    now.pages[1] = page(1, ["a", "f"]);
    now.pages[3] = page(3, ["b"]);
  });
  assert.deepEqual(swap(1), { what: "Tausch mit März 2028", at: 1 });
  assert.deepEqual(swap(3), { what: "Tausch mit Januar 2028", at: 3 });
  assert.deepEqual(swap(0), { what: "Tausch mit März 2028", at: 1 });
  const cover = change((now) => {
    now.pages[0] = page(0, ["f"]);
    now.pages[3] = page(3, ["c"]);
  });
  assert.deepEqual(cover(3), { what: "Tausch mit dem Deckblatt", at: 3 });
  const many = change((now) => {
    now.pages[1] = page(1, ["d", "f"]);
    now.pages[2] = page(2, ["a", "e", null]);
    now.pages[3] = page(3, ["b"]);
  });
  assert.deepEqual(many(2), { what: "Fotos auf mehreren Blättern", at: 2 });
});

test("titles and days are told by what they are", () => {
  const cover = (more) => (now) => Object.assign(now, more, { pages: [{ ...now.pages[0], key: "another cover" }, ...now.pages.slice(1)] });
  assert.deepEqual(change(cover({ title: "2029" }))(2), { what: "Titel", at: 0 });
  assert.deepEqual(change(cover({ below: "" }))(0), { what: "Zeile darunter", at: 0 });
  assert.deepEqual(change((now) => (now.holidays = { land: null, regional: [] }))(2), { what: "Feiertage", at: 2 });
  const hidden = change((now) => {
    now.hidden = ["emma"];
    now.pages[3].key = "without Emma";
  });
  assert.deepEqual(hidden(1), { what: "ausgeblendete Einträge", at: 3 });
  assert.deepEqual(change((now) => (now.own = [{ id: "emma" }]))(1), { what: "Geburtstage", at: 1 });
});

test("a copy gets a title that says so and is not too long", () => {
  assert.equal(copyTitle("2027", 80), "2027 Kopie");
  assert.equal(copyTitle("2027 Kopie", 80), "2027 Kopie 2");
  assert.equal(copyTitle("2027 Kopie 9", 80), "2027 Kopie 10");
  assert.equal(copyTitle("", 80), "Fotokalender Kopie");
  const long = copyTitle("🎄".repeat(80), 80);
  assert.equal([...long].length, 80);
  assert.match(long, /^(🎄)+ Kopie$/u);
});

// --- the photos to choose from --------------------------------------------------

const candidate = (photo, at = null, taken = Date.UTC(2026, 7, 12, 14, 5)) => ({ photo, taken, at, picture: { scheme: "media", path: photo } });
const on = (month, field = 0) => ({ page: { month }, field });
const offered = (kept, month) => ({ kept, month, away: [], unread: null });
const names = (tiles, group) => tiles.filter((tile) => tile.group === group).map(({ photo }) => photo);

test("the spare photos come first, then those of the sheet, then the month", () => {
  const tiles = tilesOf(offered([candidate("a", on(0)), candidate("s"), candidate("b", on(0, 1)), candidate("t")], [candidate("m"), candidate("f", on(2))]), 1, []);
  assert.deepEqual(names(tiles, "kept"), ["s", "t", "a", "b"]);
  assert.deepEqual(names(tiles, "month"), ["m", "f"]);
});

test("for the cover the photos stay in the order of the year", () => {
  const tiles = tilesOf(offered([candidate("a", on(0)), candidate("s"), candidate("b", on(1))], []), 0, []);
  assert.deepEqual(names(tiles, "kept"), ["a", "s", "b"]);
});

test("a photo that was chosen stays where it is, so that the next one is easy to try", () => {
  const first = tilesOf(offered([candidate("a", on(0)), candidate("s"), candidate("t")], [candidate("m"), candidate("n")]), 1, []);
  // "m" is on the sheet now, "a" is a spare one, and "z" was found by the search before.
  const now = tilesOf(offered([candidate("a"), candidate("m", on(0)), candidate("s"), candidate("t"), candidate("z", on(0, 1))], [candidate("n")]), 1, first);
  assert.deepEqual(names(now, "kept"), ["s", "t", "a", "z"]);
  assert.deepEqual(names(now, "month"), ["m", "n"]);
  // What is not offered any more goes.
  assert.deepEqual(names(tilesOf(offered([candidate("s")], []), 1, now), "month"), []);
});

test("photos in the calendar are marked with their sheet", () => {
  const calendar = usual();
  assert.deepEqual(markOf(calendar, "f", 1, "photo:a"), { short: "März", long: "steht auf März 2028" });
  assert.deepEqual(markOf(calendar, "c", 1, "photo:a"), { short: "Deckblatt", long: "steht auf dem Deckblatt" });
  assert.deepEqual(markOf(calendar, "b", 1, "photo:a"), { short: "dieses Blatt", long: "steht auf diesem Blatt" });
  assert.deepEqual(markOf(calendar, "a", 1, "photo:a"), { short: "gewählt", long: "" });
  assert.equal(markOf(calendar, "s", 1, "photo:a"), null);
});

test("a photo is named by when it was taken", () => {
  assert.equal(takenText(Date.UTC(2026, 7, 12, 14, 5)), "12.8.2026");
  assert.equal(takenText(null), "");
  assert.equal(takenName(Date.UTC(2026, 7, 12, 14, 5)), "Foto vom 12. August 2026, 14:05");
  // Midnight stands for a photo of which only the day is known.
  assert.equal(takenName(Date.UTC(2026, 7, 12)), "Foto vom 12. August 2026");
  assert.equal(takenName(null), "Foto ohne Datum");
});

test("a photo that was found has its month", () => {
  assert.equal(monthShort("2026-08"), "Aug. 2026");
  assert.equal(monthShort(null), "");
});

test("what was taken back elsewhere is told with its page", () => {
  const calendar = usual();
  assert.equal(undoneText(calendar, { what: "Farbe", at: 2 }, 2), "Zurückgenommen: Farbe");
  assert.equal(undoneText(calendar, { what: "Farbe", at: 2 }, 1), "Zurückgenommen: Farbe (Februar 2028)");
  assert.equal(undoneText(calendar, null, 1), "Zurückgenommen.");
});

test("the name of a tile says where the photo stands, and that its file is gone", () => {
  assert.equal(tileName("Foto vom 12. August 2026", null, false), "Foto vom 12. August 2026");
  assert.equal(tileName("Foto", { short: "gewählt", long: "" }, true), "Foto, Datei fehlt");
  const mark = markOf(usual(), "c", 1, "photo:a");
  assert.equal(tileName("Foto", mark, false), "Foto, steht auf dem Deckblatt, tauscht den Platz");
  assert.equal(tileName("Foto", mark, true), "Foto, steht auf dem Deckblatt, tauscht den Platz, Datei fehlt");
});
