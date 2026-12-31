import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const { DEFAULT_ADDRESS, addressToStore, belowNames, bestRegion, bookTitle, coarseLines, defaultPath, fitPart, haltText, holds, kindOf, modelOptions, modelsLine, modelsToStore, newerRunning, partLabel, pdfError, pixelsWide, progressText, shiftInto, speakWith, startState, titleHint, turned } =
  await import("../src/books-logic.ts");
const { de } = await import("../src/i18n/de.ts");

speakWith((key, values = {}) => de[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? "")));

const models = {
  address: DEFAULT_ADDRESS,
  chosen: { judge: null, writer: null },
  suggested: { judge: "eye:1", writer: "pen:1" },
  used: { judge: "eye:1", writer: "pen:1" },
  choices: { judge: [{ name: "eye:1", size: 19e9 }], writer: [{ name: "pen:1", size: 5e8 }] },
  problem: null,
};
const silent = {
  ...models,
  suggested: { judge: null, writer: null },
  used: { judge: null, writer: null },
  choices: { judge: [], writer: [] },
  problem: "ollama_silent",
};
const check = { photos: 15, other_days: 0, notes: 3, untranscribed: 0, speech_ready: true, title: "Rund um den See", models };

test("progress says what is done", () => assert.equal(progressText("photos", 24, 77), "Sieht 24 von 77 Fotos an …"));

test("every stage has its words", () => {
  assert.equal(progressText("speech", 0, 2), "Wandelt 1 von 2 Sprachnotizen in Text um …");
  assert.equal(progressText("speech", 1, 2), "Wandelt 2 von 2 Sprachnotizen in Text um …");
  assert.equal(progressText("speech", 0, 1), "Wandelt eine Sprachnotiz in Text um …");
  assert.equal(progressText("photos", 0, 0), "Liest die Touren …");
  assert.equal(progressText("judge", 3, 9), "Bewertet …");
  assert.equal(progressText("captions", 3, 9), "Schreibt Unterschriften …");
  assert.equal(progressText("texts", 1, 2), "Schreibt Texte …");
  assert.equal(progressText("pages", 0, 1), "Setzt die Seiten …");
  // One of a later version is no reason to show nothing.
  assert.equal(progressText("other", 0, 0), "Das Buch entsteht …");
});

test("a title becomes a file name", () => assert.equal(defaultPath("Hütte: Tag 1/2"), "Hütte Tag 1 2.pdf"));
test("an empty title still gives a name", () => assert.equal(defaultPath(" / "), "Fotobuch.pdf"));
test("a file name is neither hidden nor endless", () => {
  assert.equal(defaultPath("../.See"), "See.pdf");
  assert.equal(defaultPath("Zum See ..."), "Zum See.pdf");
  assert.equal(defaultPath("ä".repeat(300)), `${"ä".repeat(80)}.pdf`);
});

test("nothing to show, nothing to start", () => {
  assert.equal(startState({ ...check, photos: 0, notes: 0 }).can, false);
  assert.deepEqual(startState({ ...check, photos: 0, notes: 0 }).hints, [de["books.new.nothing"]]);
});
test("a voice note that will be heard is something to show", () => {
  const voice = { ...check, photos: 0, notes: 0, untranscribed: 1 };
  assert.equal(startState(voice).can, true);
  assert.equal(startState({ ...voice, speech_ready: false }).can, false);
});
test("without Ollama the plain book is offered", () => {
  const state = startState({ ...check, models: silent });
  assert.equal(state.offerPlain, true);
  assert.equal(state.can, true);
  assert.deepEqual(state.hints, ["Ollama antwortet nicht. Das Buch entsteht ohne geschriebene Texte."]);
});
test("with everything there nothing is hinted at", () =>
  assert.deepEqual(startState(check), { can: true, hints: [], offerPlain: false }));
test("one model alone still helps, and what lacks is said", () => {
  const noWriter = { ...models, used: { judge: "eye:1", writer: null }, problem: "no_model" };
  const state = startState({ ...check, models: noWriter });
  assert.equal(state.offerPlain, false);
  assert.deepEqual(state.hints, [de["books.models.no_writer"]]);
  const none = { ...silent, problem: "no_model" };
  assert.equal(startState({ ...check, models: none }).offerPlain, true);
});
test("missing speech recognition is one line", () => {
  const hints = (untranscribed) => startState({ ...check, untranscribed, speech_ready: false }).hints;
  assert.equal(hints(1).length, 1);
  assert.match(hints(2)[0], /^2 Sprachnotizen/);
  assert.deepEqual(startState({ ...check, untranscribed: 2 }).hints, []);
});

test("an empty title says who fills it", () => {
  assert.equal(titleHint(check, ["Rund um den See"]), "Leer: dieser Titel");
  assert.equal(titleHint(check, ["Rund um den See", "Zur Hütte"]), "Leer: Das Modell schreibt einen Titel.");
  // A tour without a name of its own.
  assert.equal(titleHint({ ...check, title: "Wandern am 3. Mai 2027" }, ["2027-05-03 10:05 Wandern"]), "Leer: Das Modell schreibt einen Titel.");
  assert.equal(titleHint({ ...check, models: silent }, ["A", "B"]), "Leer: dieser Titel");
});

test("a book is one of five kinds in the list", () => {
  const entry = (stage, unread = null) => ({ id: "a", stage, unread });
  const running = { book: "a", stage: "photos", done: 0, total: 0 };
  assert.equal(kindOf(entry("stopped"), running), "running");
  assert.equal(kindOf(entry("stopped"), { ...running, book: "b" }), "halted");
  assert.equal(kindOf(entry("finished"), null), "finished");
  assert.equal(kindOf(entry("finished", "damaged"), null), "unreadable");
  assert.equal(kindOf(entry(null, "damaged"), null), "unreadable");
  // Healthy: only this Base is too old for it.
  assert.equal(kindOf(entry("finished", "newer"), null), "newer");
  assert.equal(kindOf(entry(null, "newer"), null), "newer");
});

test("a book that waits says why", () => {
  assert.equal(haltText("stopped", []), "Angehalten. Was fertig ist, bleibt erhalten.");
  assert.equal(haltText("failed", ["Ein Foto fehlt.", "Mehr."]), "Ein Foto fehlt.");
  assert.equal(haltText("model_gone", []), "Das Modell antwortet nicht mehr.");
});

test("the choice begins with what Base takes by itself", () => {
  assert.deepEqual(modelOptions(models, "judge"), [
    { value: "", label: "Automatisch (eye:1)" },
    { value: "eye:1", label: "eye:1" },
  ]);
  assert.deepEqual(modelOptions(silent, "writer"), [{ value: "", label: "Automatisch" }]);
});
test("a chosen model that is gone stays in sight", () => {
  const gone = { ...models, chosen: { judge: "old:1", writer: null }, problem: "model_missing" };
  assert.deepEqual(modelOptions(gone, "judge").at(-1), { value: "old:1", label: "old:1 (nicht da)" });
  assert.equal(modelsLine(gone).ok, true);
  assert.match(modelsLine(gone).text, /gibt es nicht mehr/);
});
test("the state of the models in a line", () => {
  assert.deepEqual(modelsLine(models), { ok: true, text: "Fotos beurteilt eye:1, Texte schreibt pen:1." });
  assert.deepEqual(modelsLine(silent), { ok: false, text: "Ollama antwortet nicht. Das Buch entsteht ohne geschriebene Texte." });
});

test("the usual address is not stored", () => {
  assert.equal(addressToStore(` ${DEFAULT_ADDRESS}/ `), null);
  assert.equal(addressToStore(""), null);
  assert.equal(addressToStore("http://127.0.0.1:9 "), "http://127.0.0.1:9");
});

test("only what was edited is stored anew", () => {
  const known = { ...models, address: "http://127.0.0.1:9", chosen: { judge: "eye:1", writer: null } };
  const stored = { address: "http://127.0.0.1:9", judge: "eye:1", writer: null };
  assert.deepEqual(modelsToStore(known, {}), stored);
  assert.deepEqual(modelsToStore(known, { writer: "pen:1" }), { ...stored, writer: "pen:1" });
  assert.deepEqual(modelsToStore(known, { judge: "" }), { ...stored, judge: null });
  assert.deepEqual(modelsToStore(known, { address: " " }), { ...stored, address: null });
  // The usual address stays Base's own choice.
  assert.equal(modelsToStore(models, { judge: "eye:1" }).address, null);
});

test("an overview read before does not turn the progress back", () => {
  const at = (done, book = "a") => ({ book, stage: "photos", done, total: 9 });
  assert.deepEqual(newerRunning(at(3), at(5), true), at(5));
  assert.deepEqual(newerRunning(at(3), at(5), false), at(3));
  assert.deepEqual(newerRunning(at(3, "b"), at(5), true), at(3, "b"));
  assert.equal(newerRunning(null, at(5), true), null);
  assert.deepEqual(newerRunning(at(3), null, true), at(3));
});

test("a way over the edge of the region has no map", () => assert.equal(holds([[11, 47, 12, 48]], [[[11.9, 47.5], [12.1, 47.5]]]), false));
test("one region has to hold all of the way", () => {
  const way = [[[11.9, 47.5], [11.95, 47.5]], [[12.1, 47.5]]];
  assert.equal(holds([[11, 47, 12, 48], [12, 47, 13, 48]], way), false);
  assert.equal(holds([[11, 47, 12, 48], [11, 47, 13, 48]], way), true);
  assert.equal(holds([], way), false);
  assert.equal(holds([[11, 47, 12, 48]], []), false);
});

test("of the regions that hold the way, the one that fills most of the map counts", () => {
  const way = [[[11.4, 47.4], [11.6, 47.6]]];
  const frame = [11.2, 47.2, 11.8, 47.8];
  const [small, whole, beside] = [[11.3, 47.3, 11.7, 47.7], [11, 47, 12, 48], [11.5, 47, 13, 48]];
  assert.deepEqual(bestRegion([small, beside, whole], way, frame), whole);
  assert.deepEqual(bestRegion([beside, small], way, frame), small);
  assert.equal(bestRegion([beside], way, frame), null);
});

test("what went wrong with a PDF is told without the words of the core", () => {
  assert.equal(pdfError({ code: "not_found", message: "x" }), null);
  assert.equal(pdfError({ code: "not_signed_in", message: "x" }), null);
  for (const code of ["exists", "calendar_pages", "review_pages", "review_damaged", "review_newer"]) {
    assert.deepEqual(pdfError({ code, message: "x" }), { code, message: "x" });
  }
  // Others show their text to the user, so they become the one of the PDF; the log needs no folder.
  assert.deepEqual(pdfError({ code: "io", message: 'the PDF: denied at path "/home/x"' }), { code: "book_pdf", message: "io: the PDF: denied" });
  assert.deepEqual(pdfError(new Error("no dialog")), { code: "book_pdf", message: "Error: no dialog" });
});

const near = (is, want) => assert.ok(Math.abs(is - want) < 1e-9, `${is} is not ${want}`);
test("the frame of a map moves into the region, but keeps the way with its margin", () => {
  // The frame [0, 10] around the way [4, 6]; a margin of a tenth is 1.
  near(shiftInto([4, 6], [0, 10], [-5, 20], 0.1), 0);
  near(shiftInto([4, 6], [0, 10], [2, 20], 0.1), 2);
  near(shiftInto([4, 6], [0, 10], [3.9, 20], 0.1), 3);
  near(shiftInto([4, 6], [0, 10], [-5, 8], 0.1), -2);
  near(shiftInto([4, 6], [0, 10], [-5, 6.1], 0.1), -3);
});

const parts = [false, false, true, false, false].map((left_out, i) => ({ key: String(i), left_out, spots: [] }));
test("leafing goes through what is left out too and stops at the ends", () => {
  assert.equal(turned(parts, 0, 1), 1);
  assert.equal(turned(parts, 1, 1), 2);
  assert.equal(turned(parts, 3, -1), 2);
  assert.equal(turned(parts, 0, -1), 0);
  assert.equal(turned(parts, 4, 1), 4);
  assert.equal(turned(parts, 4, -Infinity), 0);
  assert.equal(turned(parts, 0, Infinity), 4);
  // The book has fewer parts now.
  assert.equal(turned(parts, 9, 0), 4);
  assert.equal(turned([], 0, 1), 0);
});
test("a book without a title has a stand-in", () => {
  const entry = { id: "a", title: "", stage: "finished" };
  assert.equal(bookTitle({ ...entry, title: "Am See" }), "Am See");
  assert.equal(bookTitle(entry), "Fotobuch ohne Titel");
  // It gets its title only at the end.
  assert.equal(bookTitle({ ...entry, stage: "stopped" }), "Neues Fotobuch");
});
test("a spread is named by its pages, as the PDF counts them", () => {
  assert.equal(partLabel(parts, 0), "Einband");
  assert.equal(partLabel(parts, 1), "Seiten 2 und 3 von 6");
  // Not in the PDF, so it has no numbers.
  assert.equal(partLabel(parts, 2), "Weggelassene Doppelseite");
  assert.equal(partLabel(parts, 3), "Seiten 4 und 5 von 6");
  assert.equal(partLabel(parts, 4), "Rückseite");
});

test("a page keeps its shape and takes the room there is", () => {
  assert.deepEqual(fitPart(false, 1188, 900), { width: 1188, height: 420 });
  assert.deepEqual(fitPart(true, 1188, 420), { width: 594, height: 420 });
  assert.deepEqual(fitPart(true, 0, 420), { width: 0, height: 0 });
});
test("pictures are asked for in steps, never too small", () => {
  assert.equal(pixelsWide(801, 1), 1200);
  assert.equal(pixelsWide(800, 1), 800);
  assert.equal(pixelsWide(800, 2), 1600);
  assert.equal(pixelsWide(390, 1), 800);
  assert.equal(pixelsWide(2000, 2), 3000);
});

test("coarse photos are told by day", () => {
  assert.deepEqual(coarseLines([["Einband", 120], ["Montag, 3. Mai", 110], ["Montag, 3. Mai", 90]]), [
    "Einband: 1 Foto (120 dpi)",
    "Montag, 3. Mai: 2 Fotos (ab 90 dpi)",
  ]);
});

test("the way in a book lies above roads and contours and below the names", () => {
  const layers = ["fill", "hillshade", "line", "symbol", "line", "symbol"].map((type, id) => ({ id, type }));
  const way = [{ id: "casing", type: "line" }, { id: "way", type: "line" }];
  const ids = (list) => belowNames(list, way).map(({ id }) => id);
  assert.deepEqual(ids(layers), [0, 1, 2, "casing", "way", 3, 4, 5]);
  assert.deepEqual(ids(layers.slice(0, 3)), [0, 1, 2, "casing", "way"]);
  assert.deepEqual(ids([]), ["casing", "way"]);
});

test("in the real style no road or contour lies above the way", () => {
  const { layers } = JSON.parse(readFileSync(new URL("../../../../styles/topo-summer.json", import.meta.url), "utf8"));
  const list = belowNames(layers, [{ id: "way", type: "line" }]);
  const above = list.slice(list.findIndex(({ id }) => id === "way") + 1);
  assert.ok(above.length > 0 && above.every(({ type }) => type === "symbol"));
});
