import test from "node:test";
import assert from "node:assert/strict";

const { GpxFiles, gpxLines, ImportProgress, ImportRun, ProgressLine, stoppedLines, speakWith } = await import("../src/tour-import-gpx.ts");
const { de } = await import("../src/i18n/de.ts");

speakWith((key, values = {}) => de[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? "")));

/** The files of an import whose core answers with `files`: by path, then by mode. */
function filesOf(files, sport = "hike") {
  const calls = [];
  const gpx = new GpxFiles({
    take: async (path, activity, mode) => {
      calls.push([path, activity, mode].join());
      const { untyped = false, ...answers } = files[path];
      if (untyped && activity === null) throw { code: "activity_required", message: "" };
      const { imported = [], known = [], deleted = [] } = answers[mode] ?? {};
      return { imported: imported.map((id) => ({ id })), known, deleted };
    },
    activity: () => sport,
  });
  return { gpx, calls };
}

test("progress only for ten files or more", () => {
  let now = 1000;
  const few = new ImportProgress(9, () => now);
  for (let done = 1; done <= 9; done++, now += 1000) assert.equal(few.step(done), null);

  const many = new ImportProgress(429, () => now);
  assert.equal(many.step(1), "Importiert 1 von 429 …");
  now += 249;
  assert.equal(many.step(2), null);
  now += 1;
  assert.equal(many.step(3), "Importiert 3 von 429 …");
  // The last one always: a question may follow, or a long read of the list.
  assert.equal(many.step(429), "Importiert 429 von 429 …");
  assert.equal(few.step(9), null);
  assert.equal(new ImportProgress(10, () => now).step(1), "Importiert 1 von 10 …");
});

test("the last line names imported and known", () => {
  assert.deepEqual(gpxLines({ imported: 429, known: 3, deleted: [] }, 0), ["429 Touren importiert", "3 waren schon da"]);
  assert.deepEqual(gpxLines({ imported: 0, known: 1, deleted: [] }, 0), ["1 war schon da"]);
  assert.deepEqual(gpxLines({ imported: 1, known: 0, deleted: [] }, 0), ["1 Tour importiert"]);
  assert.deepEqual(gpxLines({ imported: 0, known: 0, deleted: ["a.gpx"] }, 0), []);
});

test("restored ones count as imported", () => {
  assert.deepEqual(gpxLines({ imported: 2, known: 0, deleted: [] }, 3), ["5 Touren importiert"]);
  assert.deepEqual(gpxLines({ imported: 0, known: 0, deleted: ["a.gpx"] }, 1), ["1 Tour importiert"]);
});

test("tours are counted, not files", async () => {
  const { gpx } = filesOf({ "a.gpx": { default: { imported: ["a1", "a2"], known: ["a3"] } }, "b.gpx": { default: { known: ["b1", "b2"] } } });
  assert.deepEqual((await gpx.take("a.gpx", "default")).map(({ id }) => id), ["a1", "a2"]);
  assert.deepEqual(await gpx.take("b.gpx", "default"), []);
  assert.deepEqual(gpx.counts, { imported: 2, known: 3, deleted: [] });
  assert.equal(gpx.lastKnown, "b2");
  assert.equal(gpx.question(), null);
});

test("the question names the number of deleted tours", async () => {
  const { gpx } = filesOf({
    "a.gpx": { default: { deleted: ["x"] } },
    "b.gpx": { default: { imported: ["b1"], deleted: ["y", "z"] } },
    // The recording of the first one again.
    "a (1).gpx": { default: { deleted: ["x"] } },
  });
  await gpx.take("a.gpx", "default");
  assert.equal(gpx.question(), "Diese Tour wurde in Base gelöscht. Wieder anlegen?");
  await gpx.take("a (1).gpx", "default");
  assert.equal(gpx.question(), "Diese Tour wurde in Base gelöscht. Wieder anlegen?");
  await gpx.take("b.gpx", "default");
  assert.equal(gpx.question(), "3 dieser Touren wurden in Base gelöscht. Wieder anlegen?");
  assert.deepEqual(gpx.counts.deleted, ["a.gpx", "a (1).gpx", "b.gpx"]);
});

test("the second run counts only what it made again", async () => {
  const { gpx } = filesOf({
    "b.gpx": { default: { imported: ["b1"], deleted: ["b2"] }, recreate: { imported: ["b2"], known: ["b1"] } },
  });
  await gpx.take("b.gpx", "default");
  assert.deepEqual((await gpx.take("b.gpx", "recreate")).map(({ id }) => id), ["b2"]);
  assert.deepEqual(gpx.lines(), ["2 Touren importiert"]);
});

test("a file without a sport takes the chosen one, also on the second run", async () => {
  const { gpx, calls } = filesOf({ "a.gpx": { untyped: true, default: { deleted: ["a1"] }, recreate: { imported: ["a1"] } } }, "bike");
  await gpx.take("a.gpx", "default");
  // Nothing was imported as anything yet.
  assert.equal(gpx.importedAs, null);
  await gpx.take("a.gpx", "recreate");
  assert.equal(gpx.importedAs, "bike");
  assert.deepEqual(calls, ["a.gpx,,default", "a.gpx,bike,default", "a.gpx,,recreate", "a.gpx,bike,recreate"]);
  assert.deepEqual(gpx.lines(), ["1 Tour importiert", "Datei nennt keine Aktivität – importiert als Rad"]);
});

test("the sport chosen first is that of the whole import", async () => {
  let sport = "hike";
  const taken = [];
  const gpx = new GpxFiles({
    take: async (_path, activity) => {
      if (activity === null) throw { code: "activity_required", message: "" };
      taken.push(activity);
      return { imported: [{ id: "x" }], known: [], deleted: [] };
    },
    activity: () => sport,
  });
  await gpx.take("a.gpx", "default");
  sport = "bike";
  await gpx.take("b.gpx", "default");
  assert.deepEqual(taken, ["hike", "hike"]);
});

test("another error goes to the caller and counts nothing", async () => {
  const gpx = new GpxFiles({ take: () => Promise.reject({ code: "gpx", message: "" }), activity: () => "hike" });
  await assert.rejects(gpx.take("a.gpx", "default"), { code: "gpx" });
  assert.deepEqual(gpx.counts, { imported: 0, known: 0, deleted: [] });
});

/** A run over files, with what it told and what failed; `at.moved` as the page hears of the account. */
function runOf() {
  const at = { moved: false };
  const seen = { told: [], failed: [], done: [] };
  const run = new ImportRun({
    moved: () => at.moved,
    failed: (path) => void seen.failed.push(path),
    tell: (text) => void seen.told.push(text),
  });
  return { run, at, seen };
}

const TWELVE = Array.from({ length: 12 }, (_, i) => `${i + 1}.gpx`);

test("a file that fails does not stop the others", async () => {
  const { run, seen } = runOf();
  await run.each(TWELVE, async (path) => {
    if (path === "2.gpx") throw { code: "gpx", message: "" };
    seen.done.push(path);
  });
  assert.deepEqual(seen.failed, ["2.gpx"]);
  assert.equal(seen.done.length, 11);
  assert.deepEqual(seen.told, ["Importiert 1 von 12 …", "Importiert 12 von 12 …"]);
  assert.equal(run.stopped, false);
});

test("the account changes between two files and the page hears of it first", async () => {
  const { run, at, seen } = runOf();
  await run.each(TWELVE, async (path) => {
    seen.done.push(path);
    at.moved = path === "3.gpx";
  });
  assert.deepEqual(seen.done, ["1.gpx", "2.gpx", "3.gpx"]);
  assert.deepEqual([run.stopped, run.left, seen.failed.length], [true, 9, 0]);
});

test("the account changes between two files and only the command knows", async () => {
  const { run, seen } = runOf();
  const asked = [];
  await run.each(TWELVE, async (path) => {
    asked.push(path);
    if (path === "4.gpx") throw { code: "account_changed", message: "" };
  });
  assert.deepEqual(asked, ["1.gpx", "2.gpx", "3.gpx", "4.gpx"]);
  assert.deepEqual([run.stopped, run.left, seen.failed.length], [true, 9, 0]);
  // Nothing of this import goes on afterwards, whoever is signed in by then.
  await run.each(["5.gpx"], async () => assert.fail("went on"));
  assert.equal(run.goesOn(2), false);
  assert.equal(run.left, 12);
});

test("the account changes while the question is open", async () => {
  const { run, at } = runOf();
  assert.equal(run.goesOn(3), true);
  at.moved = true;
  await run.each(["1.gpx", "2.gpx", "3.gpx"], async () => assert.fail("made again"));
  assert.deepEqual([run.stopped, run.left], [true, 3]);
});

test("progress does not take away what somebody else told", () => {
  let line = "";
  const progress = new ProgressLine({ text: () => line, show: (text) => void (line = text) });
  progress.tell("Importiert 1 von 12 …");
  progress.tell("Importiert 2 von 12 …");
  assert.equal(line, "Importiert 2 von 12 …");
  line = "Der Server ist nicht erreichbar.";
  progress.tell("Importiert 3 von 12 …");
  assert.equal(line, "Der Server ist nicht erreichbar.");
  // Taken away by the user: free again.
  line = "";
  progress.tell("Importiert 4 von 12 …");
  assert.equal(line, "Importiert 4 von 12 …");
  line = "Der Server ist nicht erreichbar.";
  progress.show("12 Touren importiert");
  assert.equal(line, "12 Touren importiert");
  // The summary of the import before stands there: that is no stranger's.
  progress.tell("12 Touren importiert · Importiert 1 von 10 …");
  assert.equal(line, "12 Touren importiert · Importiert 1 von 10 …");
});

test("a stopped import also names how many failed and were not added", () => {
  assert.deepEqual(stoppedLines({ left: 9, failed: 1, skipped: 1 }), [
    "1 Datei fehlgeschlagen",
    "1 Datei nicht hinzugefügt",
    "Import beendet, weil das Konto gewechselt hat: 9 Dateien nicht importiert",
  ]);
  // Nothing left over: they are told all the same.
  assert.deepEqual(stoppedLines({ left: 0, failed: 3, skipped: 2 }), ["3 Dateien fehlgeschlagen", "2 Dateien nicht hinzugefügt"]);
  assert.deepEqual(stoppedLines({ left: 1, failed: 0, skipped: 0 }), [
    "Import beendet, weil das Konto gewechselt hat: 1 Datei nicht importiert",
  ]);
  assert.deepEqual(stoppedLines({ left: 0, failed: 0, skipped: 0 }), []);
});
