import test from "node:test";
import assert from "node:assert/strict";

const { ChangeQueue, calendarFacts, calendarTitle, checkLines, choiceOf, firstOfNew, hasSources, missingLines, newestFirst, orderOf, periodOf, presetsOf, progressText, sheetHints, spanText, speakWith, textProblem, thinText, tickedOf, titleFor, yearChoices } =
  await import("../src/calendar-logic.ts");
const { de } = await import("../src/i18n/de.ts");

speakWith((key, values = {}) => de[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? "")), () => "de");

test("a calendar begins next January, in December and in January too", () => {
  assert.deepEqual(firstOfNew(new Date(2027, 11, 31, 23, 59)), [2028, 1]);
  assert.deepEqual(firstOfNew(new Date(2028, 0, 1)), [2029, 1]);
  assert.deepEqual(firstOfNew(new Date(2027, 5, 15)), [2028, 1]);
});

test("the years to choose hold the one that was asked for", () => {
  const today = new Date(2027, 5, 15);
  assert.deepEqual(yearChoices(today, 2028), [2027, 2028, 2029, 2030, 2031, 2032]);
  assert.deepEqual(yearChoices(today, 2025), [2025, 2027, 2028, 2029, 2030, 2031, 2032]);
});

test("the title follows the start", () => {
  assert.equal(titleFor([2028, 1]), "2028");
  assert.equal(titleFor([2027, 7]), "2027/28");
  assert.equal(titleFor([2099, 2]), "2099/00");
});

test("twelve months are named by the first and the last", () => {
  assert.equal(spanText([2028, 1]), "Januar bis Dezember 2028");
  assert.equal(spanText([2027, 7]), "Juli 2027 bis Juni 2028");
  assert.equal(spanText([2027, 2]), "Februar 2027 bis Januar 2028");
});

test("the period is what was chosen, and back", () => {
  assert.deepEqual(periodOf("year", "", ""), { period: { months: 12 } });
  assert.deepEqual(periodOf("three", "", ""), { period: { months: 36 } });
  assert.deepEqual(periodOf("all", "x", ""), { period: "all" });
  assert.deepEqual(periodOf("years", " 2024", "2026 "), { period: { years: [2024, 2026] } });
  // Typed the wrong way round, it is clear what was meant.
  assert.deepEqual(periodOf("years", "2026", "2024"), { period: { years: [2024, 2026] } });
  for (const wrong of ["", "24", "1899", "2101", "zwei", "2024.5"]) {
    assert.deepEqual(periodOf("years", wrong, "2026"), { problem: "from" });
    assert.deepEqual(periodOf("years", "2024", wrong), { problem: "to" });
  }
  assert.deepEqual(choiceOf({ months: 12 }), { choice: "year", years: null });
  assert.deepEqual(choiceOf({ months: 36 }), { choice: "three", years: null });
  assert.deepEqual(choiceOf("all"), { choice: "all", years: null });
  assert.deepEqual(choiceOf({ years: [2020, 2022] }), { choice: "years", years: [2020, 2022] });
});

test("the title and the line below have 80 characters at most", () => {
  assert.equal(textProblem("ä".repeat(80), ""), null);
  assert.equal(textProblem(` ${"🎄".repeat(80)} `, ""), null);
  assert.equal(textProblem("x".repeat(81), ""), "title");
  assert.equal(textProblem("2028", "x".repeat(81)), "below");
});

test("months with few photos are named", () => {
  assert.equal(thinText([]), "");
  assert.equal(thinText([[3, 2]]), "Für März gibt es nur 2.");
  assert.equal(thinText([[3, 1]]), "Für März gibt es nur 1.");
  assert.equal(thinText([[3, 0]]), "Für März gibt es keine.");
  assert.equal(thinText([[11, 0], [3, 2]]), "Wenig Fotos gibt es für November (keine) und März (2).");
  assert.equal(
    thinText([[1, 3], [2, 1], [12, 0]]),
    "Wenig Fotos gibt es für Januar (3), Februar (1) und Dezember (keine).",
  );
  const all = Array.from({ length: 12 }, (_, i) => [i + 1, 3]);
  assert.equal(thinText(all), "Für keinen Monat gibt es mehr als 3.");
});

// --- a new one, and one that is made again ----------------------------------------

const PAUL = { id: "p", name: "Paul" };
const OMA = { id: "o", name: "Oma" };
const offer = { folders: new Map([["a", "Familienfotos"], ["b", "Handy"]]), persons: [PAUL, OMA] };
const again = {
  order: { first: [2027, 7], title: "Für Oma", below: "Unser Jahr", persons: ["p"], holidays: { land: "bayern", regional: ["augsburg"] } },
  period: { years: [2020, 2022] },
  sources: { tours: false, folders: ["b"] },
};
const fields = { first: [2028, 1], title: " Für Opa ", below: " Alles Gute ", holidays: { land: null, regional: [] }, period: "all" };
const order = (asked, offered) => orderOf(fields, tickedOf(asked, offered), offered, asked);

test("the fields begin with presets, or with what was asked for", () => {
  const today = new Date(2027, 5, 15);
  assert.deepEqual(presetsOf(null, today), { first: [2028, 1], choice: "year", years: [2025, 2027], title: "2028", typed: false, below: null });
  assert.deepEqual(presetsOf(again, today), { first: [2027, 7], choice: "years", years: [2020, 2022], title: "Für Oma", typed: true, below: "Unser Jahr" });
  // A title Base gave goes on following the start; a line that was left empty stays empty.
  const plain = { ...again, period: { months: 36 }, order: { ...again.order, title: "2027/28", below: "" } };
  assert.deepEqual(presetsOf(plain, today), { first: [2027, 7], choice: "three", years: [2025, 2027], title: "2027/28", typed: false, below: "" });
});

test("a new calendar is of all sources and prefers nobody", () => {
  assert.deepEqual(tickedOf(null, offer), { tours: true, folders: new Set(["a", "b"]), persons: new Set() });
  assert.deepEqual(order(null, offer), {
    order: { first: [2028, 1], title: "Für Opa", below: "Alles Gute", persons: [], holidays: { land: null, regional: [] } },
    period: "all",
    sources: { tours: true, folders: null },
  });
  assert.equal(orderOf({ ...fields, title: " " }, tickedOf(null, offer), offer, null).order.title, "2028");
});

test("one that is made again has the persons and folders it had", () => {
  assert.deepEqual(tickedOf(again, offer), { tours: false, folders: new Set(["b"]), persons: new Set(["p"]) });
  const { order: ordered, sources } = order(again, offer);
  assert.deepEqual([ordered.persons, sources], [["p"], { tours: false, folders: ["b"] }]);
  assert.deepEqual(missingLines(again, offer), []);
});

test("what is ticked is what is ordered", () => {
  const ticked = tickedOf(again, offer);
  ticked.tours = true;
  ticked.folders.add("a");
  ticked.persons.delete("p");
  ticked.persons.add("o");
  const { order: ordered, sources } = orderOf(fields, ticked, offer, again);
  // All of them: one that is added later counts too.
  assert.deepEqual([ordered.persons, sources], [["o"], { tours: true, folders: null }]);
});

test("persons and folders that could not be read stay as they were asked for", () => {
  const { order: ordered, sources } = order(again, { folders: null, persons: null });
  assert.deepEqual([ordered.persons, sources], [["p"], { tours: false, folders: ["b"] }]);
  // Each for itself.
  assert.deepEqual(order(again, { ...offer, folders: null }).sources, { tours: false, folders: ["b"] });
  assert.deepEqual(order(again, { ...offer, persons: null }).order.persons, ["p"]);
  assert.deepEqual(order(null, { folders: null, persons: null }).sources, { tours: true, folders: null });
  assert.deepEqual(missingLines(again, { folders: null, persons: null }), [
    "Die Fotoordner lassen sich gerade nicht lesen. Es gelten die des alten Kalenders.",
    "Die Personen lassen sich gerade nicht lesen. Es gelten die des alten Kalenders.",
  ]);
  assert.deepEqual(missingLines(null, { folders: null, persons: null }), [
    "Die Fotoordner lassen sich gerade nicht lesen. Es gelten alle.",
    "Die Personen lassen sich gerade nicht lesen. Alle gelten gleich.",
  ]);
  const everyone = { ...again, order: { ...again.order, persons: [] }, sources: { tours: true, folders: null } };
  assert.deepEqual(missingLines(everyone, { folders: null, persons: null }), missingLines(null, { folders: null, persons: null }));
});

test("persons and folders that are gone are told, and not ordered", () => {
  const asked = { ...again, order: { ...again.order, persons: ["p", "x"] }, sources: { tours: false, folders: ["b", "y", "z"] } };
  const { order: ordered, sources } = order(asked, offer);
  assert.deepEqual([ordered.persons, sources.folders], [["p"], ["b"]]);
  assert.deepEqual(missingLines(asked, offer), [
    "2 Fotoordner des alten Kalenders gibt es nicht mehr.",
    "Eine Person des alten Kalenders gibt es nicht mehr.",
  ]);
  const one = { ...again, order: { ...again.order, persons: ["x", "y"] }, sources: { tours: true, folders: ["z"] } };
  assert.deepEqual(missingLines(one, offer), ["Einen Fotoordner des alten Kalenders gibt es nicht mehr.", "2 Personen des alten Kalenders gibt es nicht mehr."]);
});

test("without a source there is no calendar", () => {
  const can = (sources, offered = offer) => {
    const asked = { ...again, sources };
    return hasSources(order(asked, offered).sources, offered);
  };
  assert.equal(can({ tours: false, folders: ["b"] }), true);
  assert.equal(can({ tours: true, folders: [] }), true);
  assert.equal(can({ tours: false, folders: [] }), false);
  // The only one of them is gone: not "all", which would be another choice.
  assert.equal(can({ tours: false, folders: ["x"] }), false);
  assert.equal(can({ tours: false, folders: null }, { ...offer, folders: new Map() }), false);
  assert.equal(can({ tours: false, folders: null }, { ...offer, folders: null }), true);
  assert.equal(can({ tours: false, folders: [] }, { ...offer, folders: null }), false);
});

const models = { used: { judge: "eye:1", writer: null }, problem: null };
const check = { photos: 1240, with_people: 860, thin: [[3, 2]], unlabelled: 0, away: [], models };
const names = new Map([["a", "Familienfotos"], ["b", "Handy"]]);

test("the line says how much there is", () => {
  const line = (more) => checkLines({ ...check, ...more }, names).line;
  assert.equal(line({}), "1.240 Fotos, 860 davon mit Menschen. Für März gibt es nur 2.");
  assert.equal(line({ thin: [] }), "1.240 Fotos, 860 davon mit Menschen.");
  assert.equal(line({ thin: [], with_people: 0 }), "1.240 Fotos.");
  assert.equal(line({ thin: [], photos: 5, with_people: 5 }), "5 Fotos, alle mit Menschen.");
  assert.equal(line({ thin: [], photos: 1, with_people: 1 }), "1 Foto, darauf sind Menschen.");
  assert.equal(line({ thin: [], photos: 1, with_people: 0 }), "1 Foto.");
  assert.equal(line({ photos: 0, with_people: 0 }), "Aus dieser Auswahl gibt es keine Fotos.");
});

test("without photos there is no calendar", () => {
  assert.equal(checkLines(check, names).can, true);
  assert.equal(checkLines({ ...check, photos: 0 }, names).can, false);
});

test("what is missing is told below the line", () => {
  const hints = (more) => checkLines({ ...check, ...more }, names).hints;
  assert.deepEqual(hints({}), []);
  assert.deepEqual(hints({ away: ["a"] }), ["Nicht angeschlossen: „Familienfotos“. Von dort kommen keine Fotos in den Kalender."]);
  assert.deepEqual(hints({ away: ["b", "a"] }), ["Nicht angeschlossen: „Handy“ und „Familienfotos“. Von dort kommen keine Fotos in den Kalender."]);
  // Removed a moment ago.
  assert.deepEqual(hints({ away: ["x"] }), []);
  assert.deepEqual(hints({ unlabelled: 124 }), []);
  assert.deepEqual(hints({ unlabelled: 1125 }), ["1.125 Fotos sind noch nicht eingeordnet. Danach wird die Auswahl besser."]);
  assert.deepEqual(hints({ photos: 5, unlabelled: 1 }), ["1 Foto ist noch nicht eingeordnet. Danach wird die Auswahl besser."]);
  assert.deepEqual(hints({ models: { used: { judge: null, writer: "pen:1" }, problem: "no_model" } }), [
    "Kein Modell kann Fotos beurteilen. Ausgewählt wird nach Schärfe und Belichtung.",
  ]);
  assert.deepEqual(hints({ models: { used: { judge: null, writer: null }, problem: "ollama_silent" } }), [
    "Ollama antwortet nicht. Ausgewählt wird nach Schärfe und Belichtung.",
  ]);
  // Without photos nothing is chosen, whatever chooses.
  assert.deepEqual(hints({ photos: 0, unlabelled: 0, models: { used: { judge: null, writer: null }, problem: "no_model" } }), []);
});

test("books and calendars are one list, the newest first", () => {
  const books = [{ id: "b2", created_ms: 20 }, { id: "b1", created_ms: 5 }, { id: "b0", created_ms: null }];
  const calendars = [{ id: "c2", created_ms: 30 }, { id: "c1", created_ms: 10 }, { id: "c0", created_ms: null }];
  assert.deepEqual(newestFirst([...books, ...calendars]).map(({ id }) => id), ["c2", "b2", "c1", "b1", "b0", "c0"]);
  // Of the same moment the order of before stays.
  assert.deepEqual(newestFirst([{ id: "x", created_ms: 1 }, { id: "y", created_ms: 1 }]).map(({ id }) => id), ["x", "y"]);
});

test("every stage has its words", () => {
  assert.equal(progressText("photos", 0, 0), "Sucht die Fotos zusammen …");
  assert.equal(progressText("photos", 24, 77), "Sieht 24 von 77 Fotos an …");
  assert.equal(progressText("judge", 0, 0), "Bewertet …");
  assert.equal(progressText("judge", 3, 9), "Bewertet 3 von 9 Fotos …");
  assert.equal(progressText("pages", 0, 1), "Setzt die Blätter …");
  // One of a later version is no reason to show nothing.
  assert.equal(progressText("other", 0, 0), "Der Kalender entsteht …");
});

test("a calendar without a title has a stand-in", () => {
  const entry = { title: "", stage: "finished", first: [2028, 1] };
  assert.equal(calendarTitle({ ...entry, title: "Wir" }), "Wir");
  assert.equal(calendarTitle(entry), "Fotokalender ohne Titel");
  assert.equal(calendarTitle({ ...entry, stage: "stopped" }), "Neuer Fotokalender");
  assert.equal(calendarFacts(entry), "Januar bis Dezember 2028");
  assert.equal(calendarFacts({ ...entry, first: null }), "");
});

const field = (photo = "p", from = null) => ({ x: 0, y: 0, w: 1, h: 1, photo, from });
const page = { name: "August 2028", key: "k", month: [2028, 8], fields: [field()], entries: [], coarse: [], no_room: [] };
const made = { title_cut_off: true, below_cut_off: true };

test("a sheet with nothing to say has no hints, and those of the cover stay there", () => {
  assert.deepEqual(sheetHints(made, page), []);
});

test("the cover tells that its lines are cut off", () => {
  const cover = { ...page, name: "Deckblatt", month: null };
  assert.deepEqual(sheetHints(made, cover), [
    "Der Titel ist zu lang für das Deckblatt und endet mit „…“.",
    "Die Zeile unter dem Titel ist zu lang für das Deckblatt und endet mit „…“.",
  ]);
  assert.deepEqual(sheetHints({ title_cut_off: false, below_cut_off: false }, cover), []);
});

test("photos of other months are told, all or some", () => {
  const hints = (...fields) => sheetHints(made, { ...page, fields });
  assert.deepEqual(hints(field("p", [2026, 6])), ["Aus Juni 2026"]);
  assert.deepEqual(hints(field("p", [2026, 6]), field("q", [2026, 6])), ["Aus Juni 2026"]);
  assert.deepEqual(hints(field("p", [2026, 6]), field("q")), ["1 Foto aus Juni 2026"]);
  assert.deepEqual(hints(field("p", [2026, 6]), field("q", [2026, 6]), field("r")), ["2 Fotos aus Juni 2026"]);
  assert.deepEqual(hints(field("p", [2026, 6]), field("q", [2025, 7])), ["1 Foto aus Juni 2026", "1 Foto aus Juli 2025"]);
});

test("empty fields and coarse photos are counted", () => {
  assert.deepEqual(sheetHints(made, { ...page, fields: [field(null)] }), ["Ein Feld ist leer: Dafür gibt es kein passendes Foto."]);
  assert.deepEqual(sheetHints(made, { ...page, fields: [field(null), field(null), field("p", [2026, 6])] }), [
    "Aus Juni 2026",
    "2 Felder sind leer: Dafür gibt es keine passenden Fotos.",
  ]);
  assert.deepEqual(sheetHints(made, { ...page, coarse: [96] }), ["1 Foto ist zu grob für einen guten Druck (96 dpi)."]);
  assert.deepEqual(sheetHints(made, { ...page, coarse: [120, 96] }), ["2 Fotos sind zu grob für einen guten Druck (ab 96 dpi)."]);
});

test("an entry that is not on the sheet is told with the reason", () => {
  const left = (day, text, why) => ({ day, text, own: "o", why });
  assert.deepEqual(sheetHints(made, { ...page, no_room: [left(3, "Emma wird 3", "no_room")] }), ["Kein Platz für: 3. Emma wird 3"]);
  assert.deepEqual(
    sheetHints(made, { ...page, no_room: [left(3, "Emma wird 3", "no_room"), left(5, "🎄", "no_letters"), left(9, "Fest", "no_room")] }),
    ["Kein Platz für: 3. Emma wird 3, 9. Fest", "Die Schrift hat nicht alle Zeichen für: 5. 🎄"],
  );
});

/** A promise to be settled from outside. */
function later() {
  const it = {};
  it.promise = new Promise((resolve, reject) => Object.assign(it, { resolve, reject }));
  return it;
}
const settle = () => new Promise((resolve) => setTimeout(resolve, 2));

/** A queue whose answers come when the test wants. */
function queue() {
  const seen = { sent: [], shown: [], failed: [] };
  const answers = [];
  const changes = new ChangeQueue({
    send: (value) => (seen.sent.push(value), answers.push(later()), answers.at(-1).promise),
    done: (answer) => seen.shown.push(answer),
    failed: (e) => seen.failed.push(e),
  });
  return { changes, seen, answers };
}

test("one change is stored after the other, and of those that wait only the last", async () => {
  const { changes, seen, answers } = queue();
  changes.push("a");
  changes.push("b");
  changes.push("c");
  assert.deepEqual(seen.sent, ["a"]);
  answers[0].resolve("A");
  await settle();
  // What was answered is older than what is still to be stored.
  assert.deepEqual(seen, { sent: ["a", "c"], shown: [], failed: [] });
  answers[1].resolve("C");
  await settle();
  assert.deepEqual(seen.shown, ["C"]);
  assert.equal(changes.busy, false);
});

test("a change that fails is told, and the next one goes on", async () => {
  const { changes, seen, answers } = queue();
  changes.push("a");
  answers[0].reject("no");
  await settle();
  assert.deepEqual(seen.failed, ["no"]);
  changes.push("b");
  answers[1].resolve("B");
  await settle();
  assert.deepEqual(seen.shown, ["B"]);
});

test("after another calendar or account a late answer is dropped, and what waited is not sent", async () => {
  for (const settled of ["resolve", "reject"]) {
    const { changes, seen, answers } = queue();
    changes.push("a");
    changes.push("b");
    changes.drop();
    changes.push("other");
    answers[0][settled]("A");
    await settle();
    assert.deepEqual(seen, { sent: ["a", "other"], shown: [], failed: [] });
    answers[1].resolve("O");
    await settle();
    assert.deepEqual(seen.shown, ["O"]);
  }
});
