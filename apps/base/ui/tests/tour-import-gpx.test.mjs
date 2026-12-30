import test from "node:test";
import assert from "node:assert/strict";

const { GpxFiles, gpxLines, ImportProgress, speakWith } = await import("../src/tour-import-gpx.ts");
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
      const { imported = [], known = [], deleted = 0 } = answers[mode] ?? {};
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
  const { gpx } = filesOf({ "a.gpx": { default: { deleted: 1 } }, "b.gpx": { default: { imported: ["b1"], deleted: 2 } } });
  await gpx.take("a.gpx", "default");
  assert.equal(gpx.question(), "Diese Tour wurde in Base gelöscht. Wieder anlegen?");
  await gpx.take("b.gpx", "default");
  assert.equal(gpx.question(), "3 dieser Touren wurden in Base gelöscht. Wieder anlegen?");
  assert.deepEqual(gpx.counts.deleted, ["a.gpx", "b.gpx"]);
});

test("the second run counts only what it made again", async () => {
  const { gpx } = filesOf({
    "b.gpx": { default: { imported: ["b1"], deleted: 1 }, recreate: { imported: ["b2"], known: ["b1"] } },
  });
  await gpx.take("b.gpx", "default");
  assert.deepEqual((await gpx.take("b.gpx", "recreate")).map(({ id }) => id), ["b2"]);
  assert.deepEqual(gpx.lines(), ["2 Touren importiert"]);
});

test("a file without a sport takes the chosen one, also on the second run", async () => {
  const { gpx, calls } = filesOf({ "a.gpx": { untyped: true, default: { deleted: 1 }, recreate: { imported: ["a1"] } } }, "bike");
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
      return { imported: [{ id: "x" }], known: [], deleted: 0 };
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
