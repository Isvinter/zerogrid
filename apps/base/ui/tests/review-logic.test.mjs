import test from "node:test";
import assert from "node:assert/strict";

const {
  awayLine,
  hasSources,
  listFacts,
  orderOf,
  pageHints,
  periodOf,
  periodText,
  printNotes,
  progressText,
  reviewFacts,
  reviewTitle,
  sentence,
  speakWith,
  tickedOf,
  titleFor,
  yearChoices,
  yearOfNew,
} = await import("../src/review-logic.ts");
const books = await import("../src/books-logic.ts");
const { newestFirst } = await import("../src/calendar-logic.ts");
const { folderName } = await import("../src/folders-logic.ts");
const { de } = await import("../src/i18n/de.ts");

const t = (key, values = {}) => de[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? ""));
speakWith(t, () => "de");
books.speakWith(t);

// --- the form ---------------------------------------------------------------------

test("a review is of this year, in January and February of the last one", () => {
  assert.equal(yearOfNew(new Date(2027, 11, 31, 23, 59)), 2027);
  assert.equal(yearOfNew(new Date(2028, 0, 1)), 2027);
  assert.equal(yearOfNew(new Date(2028, 1, 29)), 2027);
  assert.equal(yearOfNew(new Date(2028, 2, 1)), 2028);
});

test("the years to choose are those with something, the latest first, and the one that is chosen", () => {
  assert.deepEqual(yearChoices([2027, 2025], 2027), [2027, 2025]);
  assert.deepEqual(yearChoices([2024, 2027, 2025], 2026), [2027, 2026, 2025, 2024]);
  assert.deepEqual(yearChoices([], 2026), [2026]);
});

test("the period is a year or days, twelve months at most", () => {
  const days = (from, to) => periodOf({ span: "days", year: 2020, from, to });
  assert.deepEqual(periodOf({ span: "year", year: 2027, from: "x", to: "" }), { from: "2027-01-01", to: "2027-12-31" });
  assert.deepEqual(days("2026-07-01", "2027-06-30"), { from: "2026-07-01", to: "2027-06-30" });
  assert.deepEqual(days("2026-07-01", "2026-07-01"), { from: "2026-07-01", to: "2026-07-01" });
  // As the core has it: the same day of the next year is one too many.
  assert.deepEqual(days("2026-07-01", "2027-07-01"), { problem: "long" });
  assert.deepEqual(days("2028-02-29", "2029-02-28"), { from: "2028-02-29", to: "2029-02-28" });
  assert.deepEqual(days("2028-02-29", "2029-03-01"), { problem: "long" });
  assert.deepEqual(days("2027-01-01", "2026-12-31"), { problem: "order" });
  assert.deepEqual(days("", "2026-12-31"), { problem: "from" });
  assert.deepEqual(days("2026-01-01", ""), { problem: "to" });
  assert.deepEqual(days("1899-12-31", "1900-02-01"), { problem: "from" });
  assert.deepEqual(days("2100-06-01", "2101-01-01"), { problem: "to" });
});

test("the title is the year, or both", () => {
  assert.equal(titleFor({ from: "2027-01-01", to: "2027-12-31" }), "2027");
  assert.equal(titleFor({ from: "2026-07-01", to: "2027-06-30" }), "2026/27");
  assert.equal(titleFor({ from: "2099-07-01", to: "2100-06-30" }), "2099/00");
});

const folder = (id, more = {}) => ({ id, path: `/home/emma/${id}`, photos: 6, away: false, always_outdoor: false, ...more });
const form = { years: [2027], persons: [{ id: "o", name: "Oma" }, { id: "p", name: "Paul" }], folders: [folder("Familie"), folder("Draußen")] };
const fields = { period: { from: "2027-01-01", to: "2027-12-31" }, kind: "outdoor", extent: "normal", title: " Unser Jahr ", below: " Unterwegs " };

test("a new review is of everything and prefers nobody", () => {
  const ticked = tickedOf(form);
  assert.deepEqual(ticked, { tours: true, flights: true, folders: new Set(["Familie", "Draußen"]), persons: new Set() });
  assert.deepEqual(orderOf(fields, ticked, form), {
    order: { from: "2027-01-01", to: "2027-12-31", kind: "outdoor", extent: "normal", persons: [], title: "Unser Jahr", below: "Unterwegs" },
    tours: true,
    flights: true,
    folders: null,
  });
  // Without a title it gets the one of its days.
  assert.equal(orderOf({ ...fields, title: "  " }, ticked, form).order.title, "2027");
});

test("what the core says ends as a sentence", () => {
  assert.equal(sentence("In diesem Zeitraum gibt es nicht genug für ein Kapitel"), "In diesem Zeitraum gibt es nicht genug für ein Kapitel.");
  for (const whole of ["Fertig.", "Fertig?", "Fertig …", ""]) assert.equal(sentence(whole), whole);
});

test("what is ticked is what is ordered", () => {
  const ticked = tickedOf(form);
  ticked.flights = false;
  ticked.folders.delete("Familie");
  ticked.persons.add("p");
  const asked = orderOf(fields, ticked, form);
  assert.deepEqual([asked.tours, asked.flights, asked.folders, asked.order.persons], [true, false, ["Draußen"], ["p"]]);
  ticked.folders.clear();
  assert.deepEqual(orderOf(fields, ticked, form).folders, []);
});

test("folders and persons that could not be read do not count as chosen", () => {
  const asked = orderOf(fields, tickedOf(null), null);
  assert.deepEqual([asked.folders, asked.order.persons], [null, []]);
});

test("without a source there is no review", () => {
  const none = { tours: false, flights: false, folders: new Set(), persons: new Set() };
  assert.equal(hasSources(none, form), false);
  assert.equal(hasSources({ ...none, flights: true }, form), true);
  assert.equal(hasSources({ ...none, tours: true }, { ...form, folders: [] }), true);
  assert.equal(hasSources({ ...none, folders: new Set(["Familie"]) }, form), true);
  // Nobody knows whether there are folders: the core says it.
  assert.equal(hasSources(none, null), true);
});

test("only ticked folders that are not connected are told", () => {
  const away = { ...form, folders: [folder("Familie", { away: true }), folder("Draußen", { away: true }), folder("Handy")] };
  const ticked = tickedOf(away);
  assert.equal(awayLine(form, tickedOf(form), folderName), "");
  assert.equal(awayLine(null, ticked, folderName), "");
  assert.equal(awayLine(away, ticked, folderName), "Nicht angeschlossen: „Familie“ und „Draußen“. Fotos von dort fehlen im Rückblick.");
  ticked.folders.delete("Draußen");
  assert.equal(awayLine(away, ticked, folderName), "Nicht angeschlossen: „Familie“. Fotos von dort fehlen im Rückblick.");
});

// --- the list of "Kreativ" and the run ------------------------------------------------

const entry = { id: "r", title: "2027", from: "2027-01-01", to: "2027-12-31", kind: "outdoor", cover: null, pages: 0, stage: "draft", created_ms: 1, unread: null };

test("books, calendars and reviews are one list, the newest first", () => {
  const of = (...times) => times.map((created_ms) => ({ created_ms }));
  const times = newestFirst([...of(20, 5, null), ...of(30, 10), ...of(25, 1)]).map(({ created_ms }) => created_ms);
  assert.deepEqual(times, [30, 25, 20, 10, 5, 1, null]);
});

test("a review is a draft, is being made, waits, is finished or cannot be read", () => {
  const { kindOf } = books;
  const running = { review: "r", stage: "photos", done: 0, total: 0 };
  assert.equal(kindOf(entry, null), "draft");
  assert.equal(kindOf(entry, { ...running, review: "other" }), "draft");
  assert.equal(kindOf(entry, running), "running");
  assert.equal(kindOf({ ...entry, stage: "stopped" }, running), "running");
  for (const stage of ["stopped", "model_gone", "failed"]) assert.equal(kindOf({ ...entry, stage }, null), "halted");
  assert.equal(kindOf({ ...entry, stage: "finished" }, null), "finished");
  assert.equal(kindOf({ ...entry, stage: null, unread: "damaged" }, null), "unreadable");
  assert.equal(kindOf({ ...entry, unread: "damaged" }, null), "unreadable");
  assert.equal(kindOf({ ...entry, stage: null, unread: "newer" }, null), "newer");
});

test("a review that waits says why", () => {
  assert.equal(books.haltText("failed", [], "reviews"), "Der Rückblick ließ sich nicht fertigstellen.");
  assert.equal(books.haltText("failed", ["Für einen Rückblick ist nichts mehr da."], "reviews"), "Für einen Rückblick ist nichts mehr da.");
  assert.equal(books.haltText("stopped", ["x"], "reviews"), "Angehalten. Was fertig ist, bleibt erhalten.");
});

test("an overview read before does not turn the progress of a review back", () => {
  const at = (done, review = "r") => ({ review, stage: "judge", done, total: 9 });
  assert.deepEqual(books.newerRunning(at(3), at(5), true), at(5));
  assert.deepEqual(books.newerRunning(at(3, "s"), at(5), true), at(3, "s"));
});

test("a period is told as a year or by its days", () => {
  assert.equal(periodText("2027-01-01", "2027-12-31"), "2027");
  assert.equal(periodText("2026-07-01", "2027-06-30"), "1. Juli 2026 bis 30. Juni 2027");
  assert.equal(periodText("2027-08-03", "2027-08-08"), "3. August 2027 bis 8. August 2027");
  assert.equal(periodText("2027-08-03", "2027-08-03"), "3. August 2027");
  assert.equal(periodText(null, null), "");
});

test("the row tells what it is, of when and how long", () => {
  assert.equal(reviewFacts(entry, "draft"), "Entwurf · Outdoor · 2027");
  // Its stage is still that of before.
  assert.equal(reviewFacts(entry, "running"), "Outdoor · 2027");
  assert.equal(reviewFacts({ ...entry, stage: "finished", kind: "family", pages: 38 }, "finished"), "Familie · 2027 · 38 Seiten");
  assert.equal(reviewFacts({ ...entry, stage: "finished", kind: "mixed", pages: 1 }, "finished"), "Gemischt · 2027 · 1 Seite");
  assert.equal(reviewFacts({ ...entry, stage: null, unread: "damaged", kind: null, from: null, to: null }, "unreadable"), "");
  assert.equal(reviewTitle(entry), "2027");
  assert.equal(reviewTitle({ ...entry, title: "" }), "Rückblick ohne Titel");
});

test("every stage has its words", () => {
  assert.equal(progressText("photos", 0, 0), "Base sucht zusammen …");
  assert.equal(progressText("photos", 24, 77), "Sieht 24 von 77 Fotos an …");
  assert.equal(progressText("judge", 0, 0), "Bewertet …");
  assert.equal(progressText("judge", 3, 9), "Bewertet 3 von 9 Fotos …");
  assert.equal(progressText("texts", 1, 4), "Schreibt Texte …");
  assert.equal(progressText("pages", 0, 1), "Setzt die Seiten …");
  assert.equal(progressText("other", 0, 0), "Der Rückblick entsteht …");
});

test("what is being made can be any of the three", () => {
  for (const key of ["error.book_busy", "books.write.making", "books.empty"]) {
    for (const word of [/[Bb]uch/, /Kalender/, /Rückblick/]) assert.match(de[key], word, key);
  }
  for (const many of ["books", "calendars", "reviews"]) assert.match(de[`${many}.busy`], /^Es entsteht gerade ein /);
});

// --- the list of one, and its pages ------------------------------------------------------

test("the list is counted, with one and with many", () => {
  const list = (chapters, pages) => ({ chapters: Array(chapters), pages });
  assert.equal(listFacts(list(6, 38)), "6 Kapitel · etwa 38 Seiten");
  assert.equal(listFacts(list(1, 1)), "1 Kapitel · etwa 1 Seite");
  // Only what lies in between.
  assert.equal(listFacts(list(0, 4)), "etwa 4 Seiten");
});

const page = (coarse = [], more = {}) => ({ name: "Deckblatt", page: "cover", key: "k", fields: [], texts: [], empty: false, coarse, ...more });

test("a page tells which photos are too coarse for print", () => {
  assert.deepEqual(pageHints(page()), []);
  assert.deepEqual(pageHints(page([96])), ["1 Foto ist zu grob für einen guten Druck (96 dpi)."]);
  assert.deepEqual(pageHints(page([120, 96])), ["2 Fotos sind zu grob für einen guten Druck (ab 96 dpi)."]);
});

test("a page tells what is empty on it, one and many", () => {
  const fields = (...photos) => photos.map((photo) => ({ photo }));
  const of = (...photos) => page([], { page: { photos: [0, 0] }, fields: fields(...photos), empty: photos.every((photo) => photo === null) });
  assert.deepEqual(pageHints(of("a", null)), ["Ein Feld ist leer."]);
  assert.deepEqual(pageHints(of("a", null, null)), ["2 Felder sind leer."]);
  assert.deepEqual(pageHints(of("a", "b")), []);
  // All of it is empty: that is the one thing to know.
  assert.deepEqual(pageHints(of(null)), ["Auf dieser Seite ist kein Foto. So kommt sie nicht ins PDF."]);
  assert.deepEqual(pageHints(of(null, null)), ["Auf dieser Seite ist kein Foto. So kommt sie nicht ins PDF."]);
});

test("a page tells which of its texts is too long for it", () => {
  const text = (what, cut_off = true) => ({ what, text: "x", own: true, proposed: null, cut_off });
  assert.deepEqual(pageHints(page([], { texts: [text("title"), text("below")] })), [
    "Der Titel ist zu lang für die Seite und endet mit\u00a0„…“.",
    "Die „Zeile darunter“ ist zu lang für die Seite und endet mit\u00a0„…“.",
  ]);
  const hints = pageHints(page([90], { page: { photos: [0, 0] }, texts: [text("text"), text("place"), text("title", false)] }));
  assert.deepEqual(hints.slice(0, 2), ["Der Text ist zu lang für die Seite und endet mit\u00a0„…“.", "Der Ort ist zu lang für die Seite und endet mit\u00a0„…“."]);
  assert.match(hints[2], /zu grob/);
});

test("before a print the empty pages and the coarse photos are told", () => {
  const made = (blank_pages, ...pages) => ({ blank_pages, pages, size: { width: 297, height: 210 } });
  assert.deepEqual(printNotes(made(0, page())), { blank: "", coarse: "" });
  assert.deepEqual(printNotes(made(1, page([96]), page())), {
    blank: "Für die Druckerei kommt am Ende 1 leere Seite dazu.",
    coarse: "1 Foto ist zu grob für einen guten Druck.",
  });
  assert.deepEqual(printNotes(made(3, page([96, 80]), page([100]))), {
    blank: "Für die Druckerei kommen am Ende 3 leere Seiten dazu.",
    coarse: "3 Fotos sind zu grob für einen guten Druck.",
  });
});
