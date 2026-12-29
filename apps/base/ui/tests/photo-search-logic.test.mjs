import test from "node:test";
import assert from "node:assert/strict";

const { countLine, finderLine, HITS_STEP, KINDS, shownHits, looksFor, NamedPersons, openLine, problemLine, shownProblem, readKnown, runLine, speakWith, spoken, ShownLabel, Typed } = await import("../src/photo-search-logic.ts");
const { de } = await import("../src/i18n/de.ts");

speakWith((key, values = {}) => de[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? "")));

const settle = () => new Promise((resolve) => setTimeout(resolve, 2));

test("the line below the photos counts what was found and what has no label", () => {
  assert.equal(countLine(6, 24, 0), "6 von 24");
  assert.equal(countLine(6, 24, 3), "6 von 24 · 3 noch nicht eingeordnet");
  assert.equal(countLine(1200, 24000, 3400), "1.200 von 24.000 · 3.400 noch nicht eingeordnet");
  assert.equal(countLine(1, 1, 0), "1 von 1");
  assert.equal(countLine(0, 24, 0), "Kein Foto passt.");
  assert.equal(countLine(0, 24, 1), "Kein Foto passt. 1 noch nicht eingeordnet");
});

test("without a search only the photos without a label are counted", () => {
  assert.equal(countLine(null, 24, 3), "3 noch nicht eingeordnet");
  assert.equal(countLine(null, 24, 1), "1 noch nicht eingeordnet");
  assert.equal(countLine(null, 24, 0), "");
  assert.equal(openLine({ labelled: 1312, unlabelled: 0 }), "Fotos einordnen: 1.312 von 1.312");
  assert.equal(openLine({ labelled: 312, unlabelled: 68 }), "Fotos einordnen: 312 von 380");
});

test("signs alone look for nothing", () => {
  for (const text of ["", "  ", "…", "-?!", "\u{1f600}"]) assert.equal(looksFor({ text, shows: null }), false, text);
  for (const text of ["Berg", " ö ", "3", "山"]) assert.equal(looksFor({ text, shows: null }), true, text);
  assert.equal(looksFor({ text: "", shows: "people" }), true);
});

test("the kinds are those of the drawing, all of them first", () => {
  assert.deepEqual(KINDS.map(({ shows }) => shows), [null, "landscape", "people", "lodging", "building", "detail"]);
  assert.equal(KINDS.map(({ label }) => de[label]).join(" · "), "Alle · Landschaft · Menschen · Unterkunft · Bauwerk · Detail");
});

test("a run says how far it is, and what it waits for", () => {
  assert.equal(runLine({ done: 3, total: 24, waiting: false }), "Ordnet Fotos ein: 3 von 24");
  assert.equal(runLine({ done: 3, total: 24, waiting: true }), "Wartet, bis das Modell frei ist: 3 von 24");
  assert.equal(runLine({ done: 1200, total: 31000, waiting: false }), "Ordnet Fotos ein: 1.200 von 31.000");
  assert.equal(runLine(null), "Sucht das Modell …");
});

test("why no photo is labelled is told in the words of the models of the books", () => {
  // Only what becomes of a book is another matter here.
  for (const [code, key] of [
    ["ollama_silent", "books.models.ollama_silent"],
    ["ollama_old", "books.models.ollama_old"],
    ["ollama_error", "books.models.ollama_error"],
    ["not_here", "books.models.not_here"],
    ["no_model", "books.models.none"],
  ]) {
    assert.equal(`${problemLine(code)} Das Buch entsteht ohne geschriebene Texte.`, de[key]);
  }
  assert.equal(problemLine("model_gone"), de["books.halted.model_gone"]);
  for (const code of ["io", "storage", "unknown"]) assert.equal(problemLine(code), "Das Einordnen ist abgebrochen. Was fertig ist, bleibt erhalten.");
});

test("a photo folder that went is told, also when only its photos are left", () => {
  assert.equal(
    problemLine("folder_away"),
    "Ein Fotoordner ist nicht mehr angeschlossen. Schließ ihn an, lies ihn neu ein und starte noch einmal.",
  );
  const all = { problem: "folder_away", runs: false, start: "Einordnen", away: true, library: true };
  assert.equal(shownProblem(all), "folder_away");
  assert.equal(shownProblem({ ...all, start: null }), "folder_away");
  assert.equal(shownProblem({ ...all, runs: true }), null);
  // It is connected again and read, whether its photos are labelled or not.
  assert.equal(shownProblem({ ...all, away: false }), null);
  assert.equal(shownProblem({ ...all, start: null, away: false }), null);
  // A tour has nothing to do with folders.
  assert.equal(shownProblem({ ...all, library: false }), null);
  // Other problems only where there is something to start.
  assert.equal(shownProblem({ ...all, problem: "model_gone", library: false }), "model_gone");
  assert.equal(shownProblem({ ...all, problem: "model_gone", start: null }), null);
  assert.equal(shownProblem({ ...all, problem: null }), null);
});

test("a search begins once nothing was typed for a while, and at once with a kind", async () => {
  const seen = [];
  const typed = new Typed(20, () => seen.push("x"));
  typed.later();
  typed.later();
  assert.equal(seen.length, 0);
  await new Promise((resolve) => setTimeout(resolve, 60));
  assert.equal(seen.length, 1);
  typed.later();
  typed.now();
  assert.equal(seen.length, 2);
  typed.later();
  typed.drop();
  await new Promise((resolve) => setTimeout(resolve, 60));
  assert.equal(seen.length, 2);
});

/** The label below the large photo, whose answers come when the test says so. */
function shownLabel() {
  const seen = { asked: [], shown: [], others: [] };
  const answers = [];
  const label = new ShownLabel({
    ask: (id) => (seen.asked.push(id), new Promise((resolve, reject) => answers.push({ resolve, reject }))),
    wait: () => seen.shown.push("…"),
    show: (told, other) => (seen.shown.push(told?.sentence ?? null), seen.others.push(other)),
  });
  return { label, seen, answers };
}

test("a photo never has the label of another one, however fast the pages turn", async () => {
  const { label, seen, answers } = shownLabel();
  label.of("a");
  label.of("b");
  label.of("c");
  assert.deepEqual(seen.asked, ["a", "b", "c"]);
  answers[2].resolve({ sentence: "C" });
  await settle();
  answers[0].resolve({ sentence: "A" });
  answers[1].reject(new Error("gone"));
  await settle();
  assert.deepEqual(seen.shown, ["…", "…", "…", "C"]);
});

test("the same photo keeps its label until the new one is there", async () => {
  const { label, seen, answers } = shownLabel();
  label.of("a");
  answers[0].resolve(null);
  await settle();
  label.again();
  assert.deepEqual(seen.shown, ["…", null]);
  answers[1].resolve({ sentence: "A" });
  await settle();
  assert.deepEqual(seen.shown, ["…", null, "A"]);
  label.of(null);
  label.again();
  assert.deepEqual(seen.shown, ["…", null, "A", null]);
  assert.equal(seen.asked.length, 2);
});

test("a label that cannot be read is none", async () => {
  const { label, seen, answers } = shownLabel();
  label.of("a");
  answers[0].reject({ code: "storage", message: "" });
  await settle();
  assert.deepEqual(seen.shown, ["…", null]);
});

test("the same label is not shown again, and only another photo begins at its top", async () => {
  const { label, seen, answers } = shownLabel();
  const answer = async (sentence) => (answers.at(-1).resolve({ shows: "detail", people: 0, words: ["Moos"], sentence }), await settle());
  label.of("a");
  await answer("A");
  label.again();
  await answer("A");
  assert.deepEqual(seen.shown, ["…", "A"]);
  label.again();
  await answer("B");
  label.of("b");
  await answer("B");
  assert.deepEqual(seen.shown, ["…", "A", "B", "…", "B"]);
  assert.deepEqual(seen.others, [true, false, true]);
});

const shown = (more) => ({ query: "", text: "", problem: null, runs: false, open: true, ...more });

test("a run is silent until it ends, however much it finds", () => {
  const runs = shown({ query: "berg", text: "1 von 24", runs: true });
  assert.equal(spoken(shown({ query: "berg", text: "1 von 24" }), runs), null);
  assert.equal(spoken(runs, { ...runs, text: "5 von 24" }), null);
  assert.equal(spoken(runs, shown({ query: "berg", text: "6 von 24 · 3 noch nicht eingeordnet" })), "Einordnen beendet. 6 von 24 · 3 noch nicht eingeordnet");
  assert.equal(spoken(runs, shown({ query: "berg", text: "6 von 24", open: false })), "Alle Fotos sind eingeordnet.");
});

test("what was found is said once for each search, also during a run", () => {
  const before = shown({ runs: true });
  const now = shown({ query: "berg", text: "6 von 24", runs: true });
  assert.equal(spoken(before, now), "6 von 24");
  assert.equal(spoken(now, now), null);
  assert.equal(spoken(now, before), null);
});

test("a problem is said when it comes, and nothing when the line comes into sight", () => {
  const silent = shown({ problem: "ollama_silent" });
  assert.equal(spoken(null, silent), null);
  assert.equal(spoken(null, shown({ text: "3 noch nicht eingeordnet" })), null);
  assert.equal(spoken(shown({ runs: true }), silent), "Ollama antwortet nicht.");
  assert.equal(spoken(silent, silent), null);
  assert.equal(spoken(silent, shown({})), null);
});

test("a search is said before the end of a run that is no longer looked at", () => {
  const now = shown({ query: "*", text: "Gib ein Suchwort ein oder wähle eine Art.", open: false });
  assert.equal(spoken(shown({ runs: true }), now), now.text);
});

test("over all tours nothing is shown until something is looked for", () => {
  const all = { all: 380, unlabelled: 68, can: true, searchable: true, everywhere: true };
  assert.deepEqual(finderLine({ ...all, found: null }), { text: "Gib ein Suchwort ein oder wähle eine Art.", start: null });
  assert.deepEqual(finderLine({ ...all, found: 31 }), { text: "31 von 380 · 68 noch nicht eingeordnet", start: "Alle Fotos einordnen" });
  assert.deepEqual(finderLine({ ...all, found: 0, unlabelled: 0, can: false }), { text: "Kein Foto passt.", start: null });
});

test("one tour offers the rest, and without any label only the button", () => {
  const tour = { all: 24, unlabelled: 3, can: true, searchable: true, everywhere: false };
  assert.deepEqual(finderLine({ ...tour, found: null }), { text: "3 noch nicht eingeordnet", start: "Einordnen" });
  assert.deepEqual(finderLine({ ...tour, found: null, unlabelled: 24, searchable: false }), { text: "", start: "Fotos einordnen" });
  assert.deepEqual(finderLine({ ...tour, found: 2, can: false }), { text: "2 von 24 · 3 noch nicht eingeordnet", start: null });
});

test("while all tours are searched it does not ask for a word that is there", () => {
  const all = { all: 380, unlabelled: 68, can: true, searchable: true, everywhere: true, found: null };
  assert.deepEqual(finderLine({ ...all, asked: true }), { text: "", start: null });
  assert.equal(finderLine({ ...all, asked: false }).text, "Gib ein Suchwort ein oder wähle eine Art.");
});

test("of many hits the first ones are shown, and more on request", () => {
  const found = Array.from({ length: 130 }, (_, i) => i);
  assert.equal(HITS_STEP, 60);
  assert.deepEqual(shownHits(found, 60), { hits: found.slice(0, 60), more: true });
  assert.deepEqual(shownHits(found, 120).more, true);
  assert.deepEqual(shownHits(found, 180), { hits: found, more: false });
  assert.deepEqual(shownHits(found.slice(0, 60), 60).more, false);
});

/** Reads of the labels that are answered by hand; `on` is the switch "alle Touren". */
function labelReads() {
  const reads = [];
  const at = { on: false, newest: true, elsewhere: null, named: false };
  const host = {
    everywhere: () => at.on,
    newest: () => at.newest,
    read: (all) => new Promise((resolve) => reads.push({ all, resolve: (labelled) => resolve({ labelled, all: 24, missing_files: 0, running: null, problem: null }) })),
    named: async () => at.named,
    others: at,
  };
  return { host, at, reads };
}

test("a late answer for all tours does not count once the switch is off", async () => {
  const { host, at, reads } = labelReads();
  at.on = true;
  const known = readKnown(host);
  at.on = false;
  reads[0].resolve(300);
  await settle();
  assert.deepEqual(reads.map(({ all }) => all), [true, false]);
  reads[1].resolve(5);
  const { everywhere, labelled, searchable } = await known;
  assert.deepEqual({ everywhere, labelled, searchable }, { everywhere: false, labelled: 5, searchable: true });
});

test("nor does one for the open tour once the switch is on, not even the second", async () => {
  const { host, at, reads } = labelReads();
  const known = readKnown(host);
  reads[0].resolve(0);
  await settle();
  at.on = true;
  reads[1].resolve(300);
  await settle();
  assert.deepEqual(reads.map(({ all }) => all), [false, true, true]);
  assert.equal(at.elsewhere, true);
  reads[2].resolve(301);
  const { everywhere, labelled } = await known;
  assert.deepEqual({ everywhere, labelled }, { everywhere: true, labelled: 301 });
});

test("labels elsewhere are asked for once, and an older look ends without an answer", async () => {
  const { host, at, reads } = labelReads();
  const first = readKnown(host);
  reads[0].resolve(0);
  await settle();
  reads[1].resolve(0);
  assert.equal((await first).searchable, false);
  const second = readKnown(host);
  reads[2].resolve(0);
  assert.equal((await second).searchable, false);
  assert.equal(reads.length, 3);
  const old = readKnown(host);
  at.newest = false;
  at.on = true;
  reads[3].resolve(4);
  assert.equal(await old, null);
  assert.equal(reads.length, 4);
});

test("with somebody named there is a search, though nothing has a label", async () => {
  const { host, at, reads } = labelReads();
  at.named = true;
  const here = readKnown(host);
  reads[0].resolve(0);
  assert.equal((await here).searchable, true);
  // The other tours do not matter then.
  assert.equal(reads.length, 1);
  at.on = true;
  const all = readKnown(host);
  reads[1].resolve(0);
  const { everywhere, searchable } = await all;
  assert.deepEqual({ everywhere, searchable }, { everywhere: true, searchable: true });
});

test("who is named is asked only if nothing has a label", async () => {
  const { host, reads } = labelReads();
  let asked = 0;
  const known = readKnown({ ...host, named: async () => (asked++, true) });
  reads[0].resolve(3);
  assert.equal((await known).searchable, true);
  assert.equal(asked, 0);
});

test("a switch that changed while persons were counted is minded", async () => {
  const { host, at, reads } = labelReads();
  let answer;
  const known = readKnown({ ...host, named: () => new Promise((resolve) => (answer = resolve)) });
  reads[0].resolve(0);
  await settle();
  at.on = true;
  answer(true);
  await settle();
  assert.deepEqual(reads.map(({ all }) => all), [false, true]);
  reads[1].resolve(0);
  assert.equal((await known).everywhere, true);
});

test("persons are counted once, until there may be others", async () => {
  const counts = [];
  const named = new NamedPersons(() => new Promise((resolve, reject) => counts.push({ resolve, reject })));
  const first = named.any();
  counts[0].resolve(0);
  assert.equal(await first, false);
  assert.equal(await named.any(), false);
  assert.equal(counts.length, 1);
  named.forget();
  const second = named.any();
  // Another account opened meanwhile: this number is of the last one.
  named.forget();
  counts[1].resolve(2);
  await second;
  const third = named.any();
  assert.equal(counts.length, 3);
  counts[2].resolve(1);
  assert.equal(await third, true);
});

test("persons that cannot be counted are none, and are counted again the next time", async () => {
  let fails = true;
  const named = new NamedPersons(async () => {
    if (fails) throw { code: "library_broken" };
    return 1;
  });
  assert.equal(await named.any(), false);
  fails = false;
  assert.equal(await named.any(), true);
});
