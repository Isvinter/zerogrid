import test from "node:test";
import assert from "node:assert/strict";

const {
  FacesWatch, introOf, groupLine, ignoredLine, leftLine, nameProblem, peopleProblem, personNamed, rowLine, saidIgnored, saidNamed, sideOf, speakWith, suggest,
  tabAfter,
} = await import("../src/people-logic.ts");
const { de } = await import("../src/i18n/de.ts");

speakWith((key, values = {}) => {
  assert.ok(key in de, key);
  return de[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? ""));
}, () => "de");

const settle = () => new Promise((resolve) => setTimeout(resolve, 2));
const persons = ["Emma", "Oma", "Opa", "Tante Emma-Ólga", "emmanuel"].map((name, i) => ({ id: `${i}`, name, photos: 9 - i, face: null }));
const found = (typed) => suggest(persons, typed).map(({ name }) => name);

test("names are suggested from the beginning of any of their words", () => {
  assert.deepEqual(found("em"), ["Emma", "emmanuel", "Tante Emma-Ólga"]);
  assert.deepEqual(found("EMMA"), ["Emma", "emmanuel", "Tante Emma-Ólga"]);
  assert.deepEqual(found("ma"), []);
  assert.deepEqual(found("ól"), ["Tante Emma-Ólga"]);
  // Typed with an accent of its own.
  assert.deepEqual(found("o\u0301l"), ["Tante Emma-Ólga"]);
  assert.deepEqual(found("  tante   em"), ["Tante Emma-Ólga"]);
  assert.deepEqual(found("x"), []);
});

test("nothing typed suggests nothing, but asked for there are all", () => {
  assert.deepEqual(found("  "), []);
  assert.equal(suggest(persons, "", true).length, persons.length);
  const many = Array.from({ length: 30 }, (_, i) => ({ id: `${i}`, name: `Emma ${i}` }));
  assert.equal(suggest(many, "emma").length, 8);
});

test("a name is known however it is written", () => {
  assert.equal(personNamed(persons, " emma ")?.id, "0");
  assert.equal(personNamed(persons, "Emma\u200b")?.id, "0");
  assert.equal(personNamed(persons, "Emm"), null);
  assert.equal(personNamed(persons, "EMMA", "0"), null);
});

test("what is no name", () => {
  assert.equal(nameProblem("  \u200b "), "people.name.empty");
  assert.equal(nameProblem("x".repeat(61)), "people.name.long");
  assert.equal(nameProblem("x".repeat(60)), null);
  assert.equal(nameProblem("  Oma "), null);
});

test("how many are confirmed, and how many Base sorts in by itself", () => {
  assert.equal(groupLine(12, 1188), "12 Gesichter ausgewählt. 1.188 weitere, ähnliche ordnet Base selbst zu.");
  assert.equal(groupLine(1, 1), "1 Gesicht ausgewählt. 1 weiteres, ähnliches ordnet Base selbst zu.");
  assert.equal(groupLine(5, 0), "5 Gesichter ausgewählt.");
  assert.equal(groupLine(0, 4), "Kein Gesicht ausgewählt.");
});

test("what an answer says", () => {
  assert.equal(saidNamed("Emma", 1), "Emma: 1 Gesicht bestätigt.");
  assert.equal(saidNamed("Emma", 1200), "Emma: 1.200 Gesichter bestätigt.");
  assert.equal(saidIgnored(3), "3 Gesichter ausgeblendet.");
  assert.equal(ignoredLine(1), "1 Gesicht ausgeblendet");
  assert.equal(leftLine(1400), "noch 1.400");
});

const state = (more = {}) => ({ model: "ready", fraction: null, on: true, paused: false, running: null, open: 0, problem: null, ...more });

test("the first time it says what happens, and offers the model", () => {
  const { text, act } = introOf(state({ model: "missing", on: false }), false);
  assert.match(text, /auf diesem Rechner/);
  assert.equal(act, "load");
  assert.equal(de["people.act.load"], "Gesichtsmodell laden (261 MB)");
  assert.equal(introOf(null, false), null);
});

test("without any person the page says what it waits for", () => {
  assert.equal(introOf(state({ on: false }), false).act, "on");
  assert.equal(introOf(state({ model: "loading", fraction: 0.4 }), false).act, null);
  const texts = [state({ model: "loading" }), state({ running: { done: 0, total: 0 } }), state({ paused: true }), state()].map((s) => introOf(s, false).text);
  assert.equal(new Set(texts).size, 4);
});

test("where persons are known there is no introduction, whatever the model is", () => {
  for (const model of ["missing", "loading", "ready", "broken"]) assert.equal(introOf(state({ model }), true), null);
});

test("the sidebar tells how far the run is", () => {
  assert.deepEqual(sideOf(state({ running: { done: 1200, total: 28410 } }), true), {
    text: "Sucht Gesichter: 1.200 von 28.410 Fotos", bar: { done: 1200, total: 28410 }, act: "stop", problem: "", hasSwitch: true,
  });
  assert.deepEqual(sideOf(state({ running: { done: 0, total: 0 } }), true).bar, { done: 0, total: 0 });
  assert.equal(sideOf(state({ paused: true }), true).act, "go_on");
  assert.equal(sideOf(state(), true).act, null);
});

test("the sidebar tells how far the model is", () => {
  const side = sideOf(state({ model: "loading", fraction: 0.437, on: true }), false);
  assert.equal(side.text, "Lädt das Gesichtsmodell: 43 %");
  assert.equal(side.act, "cancel");
  assert.equal(side.bar.done, 0.437);
  assert.equal(side.hasSwitch, false);
});

test("without the model only the search for new faces says why", () => {
  const missing = sideOf(state({ model: "missing" }), true);
  assert.equal(missing.act, "load");
  assert.match(missing.text, /Neue Gesichter/);
  const broken = sideOf(state({ model: "broken" }), true);
  assert.equal(broken.act, "load");
  assert.match(broken.problem, /beschädigt/);
  // The button stands in the introduction then.
  assert.equal(sideOf(state({ model: "missing", on: false }), false).act, null);
  // Turned off, it is not missed.
  assert.deepEqual([sideOf(state({ model: "missing", on: false }), true).act, sideOf(state({ model: "missing", on: false }), true).problem], [null, ""]);
});

test("a problem of the run is told, and it can go on", () => {
  const side = sideOf(state({ problem: "faces_failed" }), true);
  assert.equal(side.act, "go_on");
  assert.notEqual(side.problem, "");
  // All else is searched: there is nothing to go on with.
  assert.equal(sideOf(state({ problem: "folder_away" }), true).act, null);
  assert.match(peopleProblem("folder_away"), /angeschlossen/);
  assert.equal(sideOf(state({ problem: "faces_failed", running: { done: 1, total: 2 } }), true).problem, "");
  assert.match(peopleProblem("library_newer"), /neueren Version/);
  assert.equal(peopleProblem("something"), de["people.problem.other"]);
  assert.equal(peopleProblem("storage", "error.unknown"), de["error.storage"]);
});

test("a refused download is told also before the first time", () => {
  assert.match(sideOf(state({ model: "missing", problem: "faces_model_download" }), false).problem, /laden/);
});

test("a state that cannot be read is told, with or without an older one", () => {
  assert.equal(sideOf(null, true), null);
  assert.equal(sideOf(null, true, "unknown").problem, de["people.problem.state"]);
  assert.equal(sideOf(null, true, "unknown").hasSwitch, false);
  // "Datenbankfehler" alone does not say of what.
  assert.equal(sideOf(null, true, "storage").problem, de["people.problem.state"]);
  assert.match(sideOf(state(), true, "library_newer").problem, /neueren Version/);
  assert.equal(sideOf(state(), true, "library_newer").hasSwitch, true);
  // The sign-in page covers it.
  assert.equal(sideOf(null, true, "not_signed_in"), null);
  assert.equal(rowLine(null, "unknown"), "Nicht lesbar");
  assert.equal(rowLine(null, "not_signed_in"), "");
});

test("the row of the settings", () => {
  assert.equal(rowLine(null), "");
  assert.equal(rowLine(state({ on: false })), "Ausgeschaltet");
  assert.equal(rowLine(state()), "Eingeschaltet");
  assert.equal(rowLine(state({ model: "missing" })), "Gesichtsmodell fehlt");
});

test("the arrows move among the tabs, around the ends", () => {
  assert.equal(tabAfter("ArrowRight", 0, 2), 1);
  assert.equal(tabAfter("ArrowRight", 1, 2), 0);
  assert.equal(tabAfter("ArrowLeft", 0, 2), 1);
  assert.equal(tabAfter("Home", 1, 2), 0);
  assert.equal(tabAfter("End", 0, 2), 1);
  assert.equal(tabAfter("ArrowDown", 0, 2), null);
});

test("what is told of the run counts more than an answer that is older", async () => {
  let answer;
  let changed = 0;
  const watch = new FacesWatch(() => new Promise((resolve, reject) => (answer = { resolve, reject })), () => changed++);
  void watch.refresh();
  watch.told(state({ running: { done: 5, total: 9 } }));
  answer.resolve(state());
  await settle();
  assert.equal(watch.state.running.done, 5);
  void watch.refresh();
  watch.reset();
  answer.resolve(state());
  await settle();
  assert.equal(watch.state, null);
  void watch.refresh();
  answer.reject({ code: "library_broken", message: "" });
  await settle();
  assert.equal(watch.failed, "library_broken");
  assert.ok(changed > 0);
});

test("what is wrong with a photo somebody chose is said", () => {
  for (const code of ["photo_large", "look_again", "too_many_photos", "faces_photo", "file_away", "picture_tool", "no_picture"]) {
    assert.notEqual(peopleProblem(code, "error.unknown"), de["error.unknown"], code);
  }
});
