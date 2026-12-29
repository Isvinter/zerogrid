import test from "node:test";
import assert from "node:assert/strict";

const {
  anchorAt, columnsIn, dateLine, durationLine, foundLine, isNarrowed, Latest, LibraryFinds, monthName, neighbour, noteOf, photoName, placeOf, revealed, rowAt, rowsOf, Soon,
  sourceOptions, speakWith, startOf, step, topOf, visible, yearsOf, yearOptions,
} = await import("../src/library-logic.ts");
const { de } = await import("../src/i18n/de.ts");

speakWith((key, values = {}) => de[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? "")), () => "de");

const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const SIZES = { tile: 100, gap: 10, head: 40 };
const hits = (n, begin = 0) => Array.from({ length: n }, (_, i) => ({ id: `p${begin + i}`, tour: false }));
const months = (...counts) => counts.map((n, i) => ({ month: `2026-${String(12 - i).padStart(2, "0")}`, photos: hits(n, i * 1000) }));
const short = (rows) => rows.map(({ month, first, count, top }) => [month, first, count, top]);

test("months become a heading and rows, and an empty one nothing", () => {
  assert.deepEqual(rowsOf([], 3, SIZES), []);
  assert.deepEqual(rowsOf(months(0), 3, SIZES), []);
  assert.deepEqual(short(rowsOf(months(1), 3, SIZES)), [[0, 0, 0, 0], [0, 0, 1, 40]]);
  // Three full ones, an empty month, then four: one full row and one photo.
  assert.deepEqual(short(rowsOf(months(3, 0, 4), 3, SIZES)), [
    [0, 0, 0, 0], [0, 0, 3, 40], [2, 3, 0, 150], [2, 3, 3, 190], [2, 6, 1, 300],
  ]);
});

test("a month of exactly two rows has no third one", () => {
  assert.equal(rowsOf(months(6), 3, SIZES).length, 3);
});

test("the rows in sight, at the beginning, in between and at the end", () => {
  const rows = rowsOf(months(9, 9), 3, SIZES); // tops 0 40 150 260 | 370 410 520 630, end 730
  assert.deepEqual(visible(rows, 0, 100), { from: 0, to: 2 });
  assert.deepEqual(visible(rows, 145, 20), { from: 2, to: 3 });
  assert.deepEqual(visible(rows, 600, 200), { from: 6, to: 8 });
  assert.deepEqual(visible(rows, -50, 60), { from: 0, to: 1 });
  assert.deepEqual(visible(rows, 5000, 100), { from: 8, to: 8 });
  assert.deepEqual(visible([], 0, 100), { from: 0, to: 0 });
});

test("50.000 photos are laid out and looked through in under 5 ms", () => {
  const many = Array.from({ length: 240 }, (_, i) => ({ month: `${i}`, photos: { length: i < 200 ? 208 : 210 } }));
  for (let i = 0; i < 20; i++) rowsOf(many, 6, SIZES);
  let best = Infinity;
  for (let i = 0; i < 10; i++) {
    const begin = performance.now();
    const rows = rowsOf(many, 6, SIZES);
    const { from, to } = visible(rows, rows.at(-1).top / 2, 900);
    best = Math.min(best, performance.now() - begin);
    assert.ok(to - from < 15);
  }
  assert.ok(best < 5, `${best} ms`);
});

test("as many columns as fit, and always one", () => {
  assert.deepEqual(columnsIn(1000, 140, 6), { columns: 6, tile: 161 });
  assert.deepEqual(columnsIn(290, 140, 6), { columns: 2, tile: 142 });
  assert.deepEqual(columnsIn(120, 140, 6), { columns: 1, tile: 120 });
});

test("the row of a photo is never its heading", () => {
  const rows = rowsOf(months(4, 2), 3, SIZES);
  assert.deepEqual([0, 2, 3, 4, 5].map((at) => rowAt(rows, at)), [1, 1, 2, 4, 4]);
});

test("the keys move through the rows", () => {
  const rows = rowsOf(months(4, 2, 5), 3, SIZES); // 0-2 3 | 4 5 | 6-8 9 10
  const go = (at, key, column) => step(rows, at, key, 230, column)?.at;
  assert.deepEqual([go(0, "ArrowRight"), go(2, "ArrowRight"), go(10, "ArrowRight"), go(0, "ArrowLeft")], [1, 3, 10, 0]);
  assert.deepEqual([go(1, "ArrowDown"), go(3, "ArrowDown"), go(3, "ArrowUp"), go(1, "ArrowUp"), go(10, "ArrowDown")], [3, 4, 0, 1, 10]);
  assert.deepEqual([go(5, "Home"), go(5, "End"), go(5, "a")], [0, 10, undefined]);
  // Through short rows it comes back to the column where it began.
  const one = step(rows, 2, "ArrowDown", 230);
  assert.deepEqual(one, { at: 3, column: 2 });
  assert.equal(step(rows, 5, "ArrowDown", 230, one.column).at, 8);
  assert.equal(step([], 0, "End", 230), null);
});

test("a page is what fits, and at least one row", () => {
  const rows = rowsOf(months(30), 3, SIZES); // rows of 110
  assert.equal(step(rows, 1, "PageDown", 330).at, 7);
  assert.equal(step(rows, 7, "PageUp", 330).at, 1);
  assert.equal(step(rows, 1, "PageDown", 50).at, 4);
  assert.equal(step(rows, 4, "PageUp", 50).at, 1);
  assert.equal(step(rows, 28, "PageDown", 330).at, 28);
  assert.equal(step(rows, 1, "PageUp", 330).at, 1);
});

test("a page in a low window leaves a heading behind instead of standing still", () => {
  const rows = rowsOf(months(3, 3, 3), 3, SIZES); // heads 0 150 300, rows 40 190 340
  // From the row at 190 a page of 150 or 180 px ends at the heading beside it.
  for (const height of [100, 140, 150, 180]) {
    assert.equal(step(rows, 4, "PageUp", height).at, 1, `up ${height}`);
    assert.equal(step(rows, 4, "PageDown", height).at, 7, `down ${height}`);
  }
});

test("a row comes into sight with its heading, and one in sight stays", () => {
  const rows = rowsOf(months(9, 9), 3, SIZES);
  assert.equal(revealed(rows, 1, 45, 300), 0);
  assert.equal(revealed(rows, 5, 500, 300), 370);
  assert.equal(revealed(rows, 2, 100, 300), 100);
  assert.equal(revealed(rows, 7, 0, 300), 430);
  // Too low a window for both: the photos matter.
  assert.equal(revealed(rows, 5, 500, 110), 410);
});

test("the photo at the top stays there when the rows get another width", () => {
  const rows = rowsOf(months(9, 9), 3, SIZES);
  for (const top of [0, 20, 40, 60, 145, 380, 700]) assert.equal(topOf(rows, anchorAt(rows, top)), top);
  // Half of the row of the photo 3 is above the edge, and it is still with tiles of another size.
  const anchor = anchorAt(rows, 200);
  assert.equal(anchor.at, 3);
  const narrow = rowsOf(months(9, 9), 2, { ...SIZES, tile: 60 }); // the photo 3 stands in the second row, at 110
  assert.equal(topOf(narrow, anchor), 140);
  assert.equal(topOf([], anchor), 0);
  assert.equal(topOf(rows, anchorAt([], 0)), 0);
});

test("a photo keeps its place in another answer, or the next one there takes it", () => {
  const before = hits(5);
  assert.equal(placeOf(before, 2, [...hits(3, 100), ...before]), 5);
  assert.equal(placeOf(before, 2, [before[0], before[3], before[4]]), 1);
  assert.equal(placeOf(before, 4, [before[0], before[1]]), 1);
  assert.equal(placeOf(before, 2, hits(3, 100)), null);
  assert.equal(placeOf([], 0, before), null);
  // The same id in a folder is another photo.
  assert.equal(placeOf([{ id: "a", tour: true }], 0, [{ id: "a", tour: false }]), null);
});

test("how long labelling takes, in words", () => {
  const line = (photos, each = 2) => durationLine(photos, each);
  assert.equal(line(10), "Dauert weniger als eine Minute, lässt sich jederzeit anhalten.");
  assert.equal(line(30), "Dauert etwa 1 Minute, lässt sich jederzeit anhalten.");
  assert.equal(line(300), "Dauert etwa 10 Minuten, lässt sich jederzeit anhalten.");
  assert.equal(line(2700), "Dauert etwa 90 Minuten, lässt sich jederzeit anhalten.");
  assert.equal(line(3000), "Dauert etwa 2 Stunden, lässt sich jederzeit anhalten.");
  assert.equal(line(9200), "Dauert etwa 5 Stunden, lässt sich jederzeit anhalten.");
  assert.equal(line(0), "");
});

test("the line says what was found and what is open", () => {
  const line = (more) => foundLine({ looks: true, found: 143, total: 28410, unlabelled: 9200, away: 0, ...more });
  assert.equal(line(), "143 von 28.410 · 9.200 noch nicht eingeordnet");
  assert.equal(line({ unlabelled: 0 }), "143 von 28.410");
  assert.equal(line({ looks: false, found: 28410 }), "28.410 Fotos · 9.200 noch nicht eingeordnet");
  assert.equal(line({ looks: false, found: 1, unlabelled: 0 }), "1 Foto");
  assert.equal(line({ found: 0 }), "Kein Foto passt. 9.200 noch nicht eingeordnet");
  assert.equal(line({ looks: false, found: 0, unlabelled: 0 }), "Kein Foto passt.");
  assert.equal(line({ away: 300 }), "143 von 28.410 · 9.200 noch nicht eingeordnet, davon 300 nicht angeschlossen");
  assert.equal(line({ unlabelled: 0, away: 300 }), "143 von 28.410");
});

test("the button says so if it labels more than is shown", () => {
  const all = { text: "", shows: null, source: "all", years: null, month: null, person: null };
  assert.equal(startOf(0, all), null);
  assert.equal(startOf(3, { ...all, text: "schnee" }), "Einordnen");
  assert.equal(startOf(3, { ...all, source: "tours" }), "Alle Fotos einordnen");
  assert.equal(isNarrowed(all), false);
  assert.ok([{ source: { folder: "a" } }, { years: [2020, 2021] }, { month: 7 }, { person: "emma" }].every((more) => isNarrowed({ ...all, ...more })));
});

test("months and photos have names", () => {
  assert.equal(monthName("2026-02"), "Februar 2026");
  assert.equal(monthName(null), "Ohne Datum");
  assert.equal(photoName("2026-02", 11, 1340), "Foto 12 von 1.340, Februar 2026");
  assert.equal(photoName(null, 0, 1), "Foto 1 von 1, ohne Datum");
});

test("a year at one end leaves the other end open", () => {
  assert.equal(yearsOf("", ""), null);
  assert.deepEqual(yearsOf("2020", "2022"), [2020, 2022]);
  assert.deepEqual(yearsOf("2020", ""), [2020, 9999]);
  assert.deepEqual(yearsOf("", "2022"), [1, 2022]);
});

test("the years to choose from are those there are, and the chosen one", () => {
  assert.deepEqual(yearOptions([2024, 2026], ""), [2026, 2025, 2024]);
  assert.deepEqual(yearOptions([2025, 2026], "2019"), [2026, 2025, 2019]);
  assert.deepEqual(yearOptions(null, ""), []);
});

test("the sources are all, tours and each folder by its path", () => {
  const folders = [{ id: "a", path: "/media/platte/Urlaub" }];
  assert.deepEqual(sourceOptions(folders), [["all", "Alle"], ["tours", "Touren"], ["a", "/media/platte/Urlaub"]]);
  assert.deepEqual(sourceOptions(null).length, 2);
});

test("the date of a photo has a time only if one is known", () => {
  assert.equal(dateLine({ day: "2024-05-12", clock: "14:05" }), "12. Mai 2024, 14:05");
  assert.equal(dateLine({ day: "2024-05-12", clock: null }), "12. Mai 2024");
  assert.equal(dateLine({ day: null, clock: null }), "Ohne Datum");
  assert.equal(dateLine({ day: "0099-01-02", clock: null }), "2. Januar 99");
});

test("leafing goes to the photo before or after, and nowhere beyond the ends", () => {
  const all = [{ id: "a", tour: true }, { id: "a", tour: false }, { id: "b", tour: false }];
  assert.equal(neighbour(all, all[1], 1), all[2]);
  assert.equal(neighbour(all, { id: "a", tour: false }, -1), all[0]);
  assert.equal(neighbour(all, all[0], -1), null);
  assert.equal(neighbour(all, all[2], 1), null);
  assert.equal(neighbour(all, { id: "c", tour: false }, 1), null);
  assert.equal(neighbour([], all[0], 1), null);
});

test("the large view says why something is missing", () => {
  const info = (more) => ({ day: null, clock: null, tour: null, path: "/media/platte/Bilder/a/b.jpg", here: true, label: null, ...more });
  const note = (told, full = "there") => {
    const found = noteOf(told, full);
    return found && [de[found.key], found.state];
  };
  assert.equal(note(info()), null);
  assert.equal(note(info(), "asked"), null);
  assert.deepEqual(note(info(), "failed"), ["Dieses Foto lässt sich gerade nicht laden.", "error"]);
  assert.deepEqual(note(null), ["Dieses Foto gibt es nicht mehr, oder seine Datei fehlt.", "error"]);
  for (const full of ["there", "failed"]) assert.deepEqual(note("unknown", full), ["Zu diesem Foto lässt sich gerade nichts lesen.", "error"]);
  assert.deepEqual(note(info({ here: false, folder_here: true }), "failed"), ["Die Datei liegt nicht mehr dort.", "partial"]);
  assert.deepEqual(note(info({ here: false, folder_here: false }), "failed"), ["Ordner nicht angeschlossen", "partial"]);
  assert.deepEqual(note(info({ here: false }), "failed"), ["Ordner nicht angeschlossen", "partial"]);
  assert.deepEqual(note(info({ here: false, path: null, tour: ["t", null] })), ["Datei fehlt auf diesem Rechner", "partial"]);
});

test("one picture is loaded at a time, and of those that wait only the newest", async () => {
  const [begun, ends] = [[], []];
  const load = (name) => () => (begun.push(name), new Promise((resolve, reject) => ends.push({ resolve, reject })));
  const latest = new Latest();
  for (const name of ["a", "b", "c"]) latest.want(load(name));
  assert.deepEqual(begun, ["a"]);
  ends[0].resolve();
  await pause(1);
  assert.deepEqual(begun, ["a", "c"]);
  latest.want(load("d"));
  ends[1].reject(new Error("no"));
  await pause(1);
  assert.deepEqual(begun, ["a", "c", "d"]);
  latest.want(load("e"));
  latest.drop();
  ends[2].resolve();
  await pause(1);
  assert.deepEqual(begun, ["a", "c", "d"]);
  latest.want(load("f"));
  assert.equal(begun.at(-1), "f");
});

function finds() {
  const asked = [];
  const core = (query) => new Promise((resolve, reject) => asked.push({ query, resolve, reject }));
  return { asked, finds: new LibraryFinds(core) };
}
const query = (text) => ({ text, shows: null, source: "all", years: null, month: null, person: null });
const found = (total) => ({ months: [], total, unlabelled: 0, years: null });

test("a late answer of an older search is dropped", async () => {
  const { asked, finds: f } = finds();
  const [old, now] = [f.ask(query("a")), f.ask(query("b"))];
  asked[1].resolve(found(2));
  assert.deepEqual(await now, { fresh: true });
  asked[0].resolve(found(1));
  assert.equal(await old, null);
  assert.equal(f.found.total, 2);
  assert.equal(f.query.text, "b");
  const again = f.ask(query("b"));
  asked[2].resolve(found(3));
  assert.deepEqual(await again, { fresh: false });
});

test("whether something else is looked for is known before the answer", async () => {
  const { asked, finds: f } = finds();
  assert.equal(f.isFresh(query("a")), true);
  const first = f.ask(query("a"));
  asked[0].resolve(found(1));
  await first;
  assert.equal(f.isFresh(query("a")), false);
  assert.equal(f.isFresh({ ...query("a"), person: "emma" }), true);
});

test("the failure of an older search is dropped too, and that of a new one leaves nothing old", async () => {
  const { asked, finds: f } = finds();
  const [old, now] = [f.ask(query("a")), f.ask(query("b"))];
  asked[1].resolve(found(2));
  await now;
  asked[0].reject({ code: "library_broken" });
  assert.equal(await old, null);
  assert.equal(f.failed, null);
  const same = f.ask(query("b"));
  asked[2].reject({ code: "x" });
  await same;
  assert.deepEqual([f.failed, f.found.total], ["x", 2]);
  const other = f.ask(query("c"));
  asked[3].reject(new Error("no"));
  assert.deepEqual(await other, { fresh: true });
  assert.deepEqual([f.failed, f.found], ["unknown", null]);
  const well = f.ask(query("c"));
  asked[4].resolve(found(4));
  await well;
  assert.equal(f.failed, null);
});

test("nothing of another account stays or comes", async () => {
  const { asked, finds: f } = finds();
  const first = f.ask(query("a"));
  asked[0].resolve(found(1));
  await first;
  const late = f.ask(query("a"));
  f.reset();
  assert.deepEqual([f.found, f.query, f.failed], [null, null, null]);
  asked[1].resolve(found(1));
  assert.equal(await late, null);
  assert.equal(f.found, null);
});

test("what is told often is done now and then, one at a time, and once more at the end", async () => {
  let [runs, end] = [0, () => {}];
  const soon = new Soon(30, () => (runs++, new Promise((resolve) => (end = resolve))));
  for (let i = 0; i < 5; i++) soon.soon();
  await pause(5);
  assert.equal(runs, 1);
  soon.soon();
  await pause(60);
  assert.equal(runs, 1, "the first is not over");
  end();
  await pause(5);
  assert.equal(runs, 1, "not at once");
  await pause(50);
  assert.equal(runs, 2);
  end();
  soon.soon();
  soon.drop();
  await pause(50);
  assert.equal(runs, 2);
});
