import test from "node:test";
import assert from "node:assert/strict";

const logic = await import("../src/review-list-logic.ts");
const {
  KINDS, callKind, chapterKey, chapterOf, dayKey, focusAfter, groupsOf, heldRow, isClosedAtFirst, join, leaveOut, move, nextToJoin, offersOf, placeRows,
  photosLabel, photosText, plainText, rowPhotos, speakWith, split, sportQuestion, sportsOf, suspectsText, takeBack, takePhoto, targetsOf, tick, typedTitle, whereNow,
} = logic;
const { de } = await import("../src/i18n/de.ts");
speakWith((key, values = {}) => de[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? "")));

const day = (date, more = {}) => ({
  date, when: `am ${date}`, what: "outdoors", name: "Tag draußen", recorded: false, unrecorded: true, tours: [], values: "ohne Aufzeichnung", until: null, goes_on: false, photos: 2,
  photos_key: `photos of ${date}`, photos_without: [], ticked: true, ...more,
});
const tour = (date, more = {}) => day(date, { what: { tour: "hike" }, name: "Wanderung", recorded: true, unrecorded: false, tours: [`t-${date}`], values: "4 km", ...more });
const chapter = (id, days, more = {}) => ({
  id, kind: "group", title: `Kapitel ${id}`, own_title: false, keywords: "", ticked: true, when: "Mai", values: "8 km", photos: days.reduce((sum, one) => sum + one.photos, 0), days, ...more,
});
const month = (n) => ({ month: { year: 2027, month: n } });
const list = (chapters, more = {}) => ({ chapters, between: null, loose: [], left_out: [], hints: [], pages: 12, suspects: 0, outdated: false, ...more });

const MAY = ["2027-05-01", "2027-05-02", "2027-05-03"];
const sport = () => "hike";
/** Two chapters, a month, something in between, a loose day and two that are left out. */
const full = () =>
  list(
    [
      chapter("a", [tour(MAY[0]), day(MAY[1]), tour(MAY[2])]),
      chapter("b", [tour("2027-06-01")], { keywords: "Regen" }),
      chapter("m", [day("2027-07-04", { what: "home", unrecorded: false }), day("2027-07-05")], { kind: month(7) }),
    ],
    {
      between: { ticked: true, values: "3 Touren", recordings: [{ ...tour("2027-05-20"), id: "r" }] },
      loose: [day("2027-07-20", { ticked: false })],
      left_out: [
        { ...day("2027-08-01"), chapter: null },
        { ...tour("2027-08-01"), chapter: null },
      ],
    },
  );

// --- rows ---------------------------------------------------------------------------

test("the rows stand as in the core, with a key each", () => {
  const groups = groupsOf(full());
  assert.deepEqual(groups.map(({ key }) => key), ["chapter a", "chapter b", "chapter m", "between", "loose", "left"]);
  const keys = groups.flatMap(({ days }) => days.map(({ key }) => key));
  assert.deepEqual(keys.slice(-4), ["recording r", "loose 2027-07-20", "left - 2027-08-01 0", "left - 2027-08-01 t-2027-08-01"]);
  assert.equal(new Set(keys).size, keys.length);
  assert.equal(groups[0].facts, "Mai · 8 km · 6 Fotos");
  assert.deepEqual(groups.map(({ ticked }) => ticked), [true, true, true, true, null, null]);
  assert.deepEqual([groups[4].facts, groups[5].facts], ["1 Tag", "2 Einträge"]);
  assert.deepEqual(groups.map(({ key }) => isClosedAtFirst(key)), [false, false, false, true, true, true]);
  assert.deepEqual(groupsOf(list([])), []);
});

test("only a chapter that gets a text has keywords", () => {
  assert.deepEqual(groupsOf(full()).map(({ keywords }) => keywords), ["", "Regen", null, null, null, null]);
});

test("a tour of several days says so on each of them", () => {
  const { days } = groupsOf(list([chapter("a", [tour(MAY[0], { until: "3. Mai" }), tour(MAY[1], { goes_on: true, tours: [] }), day(MAY[2])])]))[0];
  assert.deepEqual(days.map(({ lasts }) => lasts), ["bis 3. Mai", "geht weiter", ""]);
});

test("a row says how many of its photos can be in the book", () => {
  const of = (photos, ...without) => rowPhotos(day(MAY[0], { photos, photos_without: without }));
  assert.deepEqual([of(0), of(1), of(12)], ["", "1 Foto", "12 Fotos"]);
  assert.deepEqual([of(12, "x"), of(12, "x", "y"), of(1, "x"), of(2, "x", "y")], ["11 von 12 Fotos", "10 von 12 Fotos", "0 von 1 Foto", "0 von 2 Fotos"]);
  assert.equal(photosLabel(day(MAY[0], { photos: 3, photos_without: ["x"] })), `2 von 3 Fotos vom am ${MAY[0]}, Tag draußen`);
  assert.equal(photosText(1), "1 Foto");
});

// --- menus ----------------------------------------------------------------------------

test("a chapter is joined only with one below that is no month", () => {
  assert.deepEqual(offersOf(full(), "chapter a", sport), ["rename", "join", "leave_out"]);
  assert.deepEqual(offersOf(full(), "chapter b", sport), ["rename", "leave_out"]);
  assert.deepEqual(offersOf(full(), "chapter m", sport), ["rename", "leave_out"]);
  assert.deepEqual(offersOf(list([chapter("a", [day(MAY[0])])]), "chapter a", sport), ["rename", "leave_out"]);
});

test("keywords that are too long together keep two chapters apart", () => {
  const two = (n) => list([chapter("a", [day(MAY[0])], { keywords: "ä".repeat(150) }), chapter("b", [day(MAY[1])], { keywords: "🚲".repeat(n) })]);
  assert.deepEqual([nextToJoin(two(148), "a").fits, nextToJoin(two(149), "a").fits], [true, false]);
  assert.equal(join("a", "b")(two(149), two(149)), null);
});

test("a day offers what the core allows", () => {
  const now = full();
  assert.deepEqual(offersOf(now, dayKey("a", MAY[0]), sport), ["move", "sport", "leave_out"]);
  assert.deepEqual(offersOf(now, dayKey("a", MAY[1]), sport), ["move", "split", "kind", "leave_out"]);
  assert.deepEqual(offersOf(now, dayKey("a", MAY[2]), sport), ["move", "split", "sport", "leave_out"]);
  // Of a month: no part of it is a chapter.
  assert.deepEqual(offersOf(now, dayKey("m", "2027-07-05"), sport), ["move", "kind", "leave_out"]);
  assert.deepEqual(offersOf(now, "recording r", sport), ["move", "sport", "leave_out"]);
  assert.deepEqual(offersOf(now, "loose 2027-07-20", sport), ["move", "leave_out"]);
  for (const none of ["left - 2027-08-01 0", "between", "loose", "left", dayKey("a", "2027-01-01")]) assert.deepEqual(offersOf(now, none, sport), [], none);
});

test("the only day of the only chapter goes nowhere", () => {
  assert.deepEqual(offersOf(list([chapter("a", [day(MAY[0])])]), dayKey("a", MAY[0]), sport), ["kind", "leave_out"]);
});

test("a tour of several days is left out on its first one only", () => {
  const now = list([chapter("a", [tour(MAY[0], { until: "2. Mai" }), tour(MAY[1], { goes_on: true, tours: [] })])]);
  assert.ok(offersOf(now, dayKey("a", MAY[0]), sport).includes("leave_out"));
  assert.ok(!offersOf(now, dayKey("a", MAY[1]), sport).includes("leave_out"));
  assert.equal(leaveOut(dayKey("a", MAY[1]))(now, now), null);
});

test("a flight, and a tour the page does not know, keep their sport", () => {
  const known = { one: "bike", two: "flight" };
  assert.deepEqual(sportsOf(tour(MAY[0], { tours: ["one", "two", "gone"] }), (id) => known[id] ?? null), ["one"]);
  assert.ok(!offersOf(full(), dayKey("a", MAY[0]), () => "flight").includes("sport"));
});

test("days go into other chapters, and into a month only its own", () => {
  const now = full();
  const ids = (key) => targetsOf(now, key).chapters.map(({ id }) => id);
  assert.deepEqual(ids(dayKey("a", MAY[1])), ["b"]);
  assert.deepEqual(ids("loose 2027-07-20"), ["a", "b", "m"]);
  assert.deepEqual(ids(dayKey("m", "2027-07-04")), ["a", "b"]);
  assert.equal(targetsOf(now, dayKey("b", "2027-06-01")).own, false);
  const over = list([chapter("m", [day("2027-07-04")], { kind: month(7) }), chapter("a", [day(MAY[0])])], {
    between: { ticked: true, values: "", recordings: [{ ...tour("2027-07-31", { until: "1. August" }), id: "r" }] },
  });
  assert.deepEqual(targetsOf(over, "recording r").chapters.map(({ id }) => id), ["a"]);
  // It would be a month without a day.
  assert.deepEqual(targetsOf(over, dayKey("m", "2027-07-04")), { chapters: [], own: false });
});

test("all kinds the core takes have a name", () => {
  assert.equal(KINDS.length, 7);
  for (const kind of KINDS) assert.ok(de[`reviews.list.kind.${kind}`], kind);
});

// --- changes -----------------------------------------------------------------------------

test("each action is one change of the core", () => {
  const now = full();
  assert.deepEqual(tick("chapter a", false)(now, now), { tick_chapter: { chapter: "a", on: false } });
  assert.deepEqual(tick(dayKey("a", MAY[0]), false)(now, now), { tick_day: { chapter: "a", date: MAY[0], on: false } });
  assert.deepEqual(tick("between", false)(now, now), { tick_between: false });
  assert.deepEqual(callKind(dayKey("a", MAY[1]), "ski")(now, now), { kind: { chapter: "a", date: MAY[1], what: "ski" } });
  assert.deepEqual(move(dayKey("a", MAY[1]), "b")(now, now), { move: { from: { day: { chapter: "a", date: MAY[1] } }, to: "b" } });
  assert.deepEqual(move("recording r", null)(now, now), { move: { from: { between: "r" }, to: null } });
  assert.deepEqual(move("loose 2027-07-20", "m")(now, now), { move: { from: { loose: "2027-07-20" }, to: "m" } });
  assert.deepEqual(join("a", "b")(now, now), { join: { chapter: "a" } });
  assert.deepEqual(split(dayKey("a", MAY[1]))(now, now), { split: { chapter: "a", from: MAY[1] } });
  assert.deepEqual(leaveOut("chapter m")(now, now), { leave_out_chapter: { chapter: "m" } });
  assert.deepEqual(leaveOut("recording r")(now, now), { leave_out: { between: "r" } });
  assert.deepEqual(takeBack("left - 2027-08-01 t-2027-08-01")(now, now), { take_back: { at: 1 } });
});

test("what is so already is not asked for", () => {
  const now = full();
  const nothing = [
    tick("chapter a", true), tick(dayKey("a", MAY[0]), true), tick("between", true), tick("loose 2027-07-20", true), callKind(dayKey("a", MAY[1]), "outdoors"),
    move(dayKey("a", MAY[1]), "a"), split(dayKey("a", MAY[0])),
  ];
  nothing.forEach((step, i) => assert.equal(step(now, now), null, String(i)));
});

test("what does not fit any more is not asked for", () => {
  const now = full();
  const nothing = [
    callKind(dayKey("a", MAY[0]), "ski"), move(dayKey("a", MAY[1]), "m"), move(dayKey("a", MAY[1]), "gone"), move(dayKey("b", "2027-06-01"), null), join("a", "m"), join("b", "m"),
    split(dayKey("m", "2027-07-05")), leaveOut("chapter gone"), takeBack("left - 2027-08-01 2"),
  ];
  nothing.forEach((step, i) => assert.equal(step(now, now), null, String(i)));
});

test("a title is the user's own as soon as the text was changed", () => {
  assert.equal(typedTitle("Am Meer", " Am Meer "), null);
  assert.equal(typedTitle("Am Meer", " Am See"), "Am See");
  assert.equal(typedTitle("Am Meer", "  "), "");
});

test("a click meant for a day finds it where it went meanwhile", () => {
  const clicked = list([chapter("a", [day(MAY[0]), day(MAY[1])]), chapter("b", [day(MAY[2])])]);
  const now = list([chapter("a", [day(MAY[0])]), chapter("b", [day(MAY[1]), day(MAY[2])])]);
  assert.equal(whereNow(now, dayKey("a", MAY[1]), clicked), dayKey("b", MAY[1]));
  assert.deepEqual(tick(dayKey("a", MAY[1]), false)(now, clicked), { tick_day: { chapter: "b", date: MAY[1], on: false } });
  // Of two it is not known which one was meant.
  const two = list([chapter("x", [day(MAY[1])]), chapter("y", [day(MAY[1])])]);
  assert.equal(whereNow(two, dayKey("a", MAY[1]), clicked), null);
  assert.equal(whereNow(now, "loose 2027-01-01", clicked), null);
});

test("a second click on a day that went is not for another one of that date", () => {
  const [trip, aug] = [chapter("trip", [day("2027-08-02"), day("2027-08-03"), day("2027-08-04")], { kind: "journey" }), chapter("aug", [day("2027-08-01"), day("2027-08-03")], { kind: month(8) })];
  const clicked = list([trip, aug, chapter("b", [day(MAY[0])])]);
  const without = { ...trip, days: [trip.days[0], trip.days[2]] };
  const gone = list([without, aug, clicked.chapters[2]]);
  const key = dayKey("trip", "2027-08-03");
  const steps = { leaveOut: leaveOut(key), tick: tick(key, false), callKind: callKind(key, "ski"), move: move(key, "b"), own: move(key, null), split: split(key) };
  for (const [name, step] of Object.entries(steps)) {
    assert.notEqual(step(clicked, clicked), null, name);
    assert.equal(step(gone, clicked), null, name);
  }
  // It has a chapter of its own now: that one is meant, not the month.
  const own = list([without, aug, chapter("new", [trip.days[1]])]);
  assert.deepEqual(leaveOut(key)(own, clicked), { leave_out: { day: { chapter: "new", date: "2027-08-03" } } });
});

test("a day that came into a chapter meanwhile is only followed if it is the one clicked on", () => {
  const date = "2027-08-03";
  const mine = tour(date, { photos: 4 });
  const clicked = list([chapter("trip", [day("2027-08-02"), mine]), chapter("aug", [day(date)], { kind: month(8) }), chapter("b", [day(MAY[0])])]);
  const into = (found) => list([chapter("trip", [day("2027-08-02")]), chapter("b", [day(MAY[0]), found])]);
  const key = dayKey("trip", date);
  assert.equal(whereNow(into({ ...mine, ticked: false }), key, clicked), dayKey("b", date));
  // The one of August was moved there, and the one of the journey left out: again is not for that of August.
  assert.equal(whereNow(into(day(date)), key, clicked), null);
  for (const other of [{ tours: ["t"] }, { recorded: false }, { what: { tour: "ski" } }, { what: "home" }, { photos: 5 }]) {
    assert.equal(whereNow(into({ ...mine, ...other }), key, clicked), null, JSON.stringify(other));
  }
});

// --- focus and scroll --------------------------------------------------------------------------

/** The keys in their order; `?` before those that count only in sight. */
const next = (before, after, key) => focusAfter(before, after, key).map((one) => `${one.inSight ? "? " : ""}${one.key}`);

test("the focus stays with its row, also when the chapter moves", () => {
  const before = full();
  const after = list([...before.chapters].reverse(), before);
  after.chapters = [...before.chapters].reverse();
  assert.equal(next(before, after, dayKey("a", MAY[1]))[0], dayKey("a", MAY[1]));
  assert.equal(next(before, after, "chapter b")[0], "chapter b");
});

test("of a day that left the next one gets it, unless the day is in sight", () => {
  const before = full();
  const [a, b, m] = before.chapters;
  const without = { ...a, days: [a.days[0], a.days[2]] };
  const moved = { ...before, chapters: [without, { ...b, days: [a.days[1], ...b.days] }, m] };
  assert.deepEqual(next(before, moved, dayKey("a", MAY[1])).slice(0, 4), [`? ${dayKey("b", MAY[1])}`, dayKey("a", MAY[2]), dayKey("a", MAY[0]), "chapter a"]);
  const left = { ...before, chapters: [without, b, m] };
  assert.equal(next(before, left, dayKey("a", MAY[1]))[0], dayKey("a", MAY[2]));
  assert.equal(next(before, { ...before, chapters: [{ ...a, days: a.days.slice(0, 2) }, b, m] }, dayKey("a", MAY[2]))[0], dayKey("a", MAY[1]));
});

test("when a chapter goes the one below gets it, else the one above", () => {
  const before = full();
  const [a, b, m] = before.chapters;
  assert.equal(next(before, { ...before, chapters: [a, m] }, "chapter b")[0], "chapter m");
  assert.equal(next(before, { ...before, chapters: [a, m] }, dayKey("b", "2027-06-01"))[0], "chapter m");
  const two = list([a, b]);
  assert.equal(next(two, list([a]), "chapter b")[0], "chapter a");
  assert.deepEqual(next(two, list([]), "chapter b"), []);
});

test("the last one taken back leads out of its group", () => {
  const before = full();
  assert.equal(next(before, { ...before, left_out: before.left_out.slice(0, 1) }, "left - 2027-08-01 t-2027-08-01")[0], "left - 2027-08-01 0");
  assert.equal(next(before, { ...before, left_out: [] }, "left - 2027-08-01 0")[0], "loose");
});

test("the row worked on stays in its place, else the first in sight", () => {
  const now = new Set(["chapter a", "x", "y"]);
  assert.equal(heldRow(["gone", "x", "y"], "y", now), "y");
  assert.equal(heldRow(["gone", "x", "y"], "gone", now), "x");
  // Out of sight it would drag the page along.
  assert.equal(heldRow(["gone", "x"], "y", now), "x");
  assert.equal(heldRow(["gone"], null, now), null);
});

// --- texts ----------------------------------------------------------------------------------------

test("singular and plural", () => {
  assert.equal(suspectsText(0), "");
  assert.match(suspectsText(1), /^1 Tour fällt auf/);
  assert.match(suspectsText(2), /^2 Touren fallen auf/);
  assert.match(sportQuestion(1, "bike", ["Seeweg"]), /^Die Sportart dieser Tour zu „Rad“ ändern\?/);
  assert.match(sportQuestion(2, "bike", ["Seeweg", "Runde"]), /^Die Sportart dieser 2 Touren zu „Rad“/);
  assert.match(sportQuestion(1, "other", ["Seeweg"]), /^Die Sportart dieser Tour entfernen\?/);
});

test("the question about the sport of several tours names them", () => {
  const begin = (names, sport = "bike") => sportQuestion(names.length, sport, names).split("?")[0];
  assert.equal(begin(["Seeweg"]), "Die Sportart dieser Tour zu „Rad“ ändern");
  assert.equal(begin(["Seeweg", "Runde"]), "Die Sportart dieser 2 Touren zu „Rad“ ändern: „Seeweg“ und „Runde“");
  assert.equal(begin(["A", "B", "C"]), "Die Sportart dieser 3 Touren zu „Rad“ ändern: „A“, „B“ und „C“");
  assert.equal(begin(["A", "B", "C", "D"]), "Die Sportart dieser 4 Touren zu „Rad“ ändern: „A“, „B“, „C“ und 1 weitere");
  assert.equal(begin(["A", "B", "C", "D", "E"], "other"), "Die Sportart dieser 5 Touren entfernen: „A“, „B“, „C“ und 2 weitere");
});

test("what stays plain is told before", () => {
  const models = (judge, writer, writers, problem = null) => ({ used: { judge, writer }, choices: { judge: [], writer: writers.map((name) => ({ name, size: 1 })) }, problem });
  assert.equal(plainText(models("g", "g", ["g"])), "");
  assert.equal(plainText(models(null, null, [], "ollama_silent")), de["reviews.list.plain.silent"]);
  assert.equal(plainText(models(null, "g", ["g"], "no_model")), de["reviews.list.plain.all"]);
  assert.equal(plainText(models("g", null, [], "no_model")), de["reviews.list.plain.texts"]);
  // It only decides: nobody can read the texts against the facts.
  assert.equal(plainText(models("clef", "g", ["g"])), de["reviews.list.plain.texts"]);
});

test("no text says du", () => {
  for (const [key, text] of Object.entries(de)) if (key.startsWith("reviews.")) assert.doesNotMatch(text, /\b(du|dein\w*|dich|dir)\b/i, key);
});

test("keys tell their chapter", () => {
  assert.deepEqual([chapterOf(chapterKey("a")), chapterOf(dayKey("a", MAY[0])), chapterOf("loose 2027-07-20"), chapterOf("between")], ["a", "a", null, null]);
});

test("a day that is left out can come back as two", () => {
  // Its photos got other dates since.
  const left = [{ ...day("2027-06-10"), chapter: "b" }, { ...day("2027-06-12"), chapter: "b" }];
  const before = list([chapter("a", [day(MAY[0])]), chapter("b", [tour("2027-06-01")])], { left_out: left });
  const key = "left b 2027-06-10 0";
  const back = [tour("2027-06-01"), day("2027-06-09"), day("2027-06-11")];
  const after = list([before.chapters[0], chapter("b", back)], { left_out: left.slice(1) });
  assert.deepEqual(takeBack(key)(before, before), { take_back: { at: 0 } });
  // A second click while the first was on its way is for a row that is gone, not for the one in its place.
  assert.equal(takeBack(key)(after, before), null);
  const keys = groupsOf(after).flatMap(({ days }) => days.map((one) => one.key));
  assert.deepEqual(keys.slice(1), ["day b 2027-06-01", "day b 2027-06-09", "day b 2027-06-11", "left b 2027-06-12 0"]);
  assert.equal(focusAfter(before, after, key)[0].key, "left b 2027-06-12 0");
  const none = { ...after, left_out: [] };
  assert.equal(focusAfter({ ...before, left_out: left.slice(0, 1) }, none, key)[0].key, "chapter b");
  assert.equal(heldRow(["day b 2027-06-01", key], key, new Set(keys)), "day b 2027-06-01");
});

test("each of two that were left out of one day is taken back by its own row", () => {
  const two = (...days) => list([chapter("a", [day(MAY[0])])], { left_out: days.map((one) => ({ ...one, chapter: "a" })) });
  const [early, late] = [tour(MAY[1], { tours: ["t1", "t2"] }), tour(MAY[1], { tours: ["t3"] })];
  const clicked = two(early, late);
  const keys = (now) => groupsOf(now).at(-1).days.map(({ key }) => key);
  assert.deepEqual(keys(clicked), [`left a ${MAY[1]} t1+t2`, `left a ${MAY[1]} t3`]);
  const [first, second] = keys(clicked).map((key) => takeBack(key));
  assert.deepEqual(first(clicked, clicked), { take_back: { at: 0 } });
  // The first is back: the other row still is the other one, and a second click on the first is for none.
  assert.deepEqual(second(two(late), clicked), { take_back: { at: 0 } });
  assert.equal(first(two(late), clicked), null);
  // Without tours only their number tells them apart, and that is another one's now.
  const photos = [day(MAY[1], { photos: 1 }), day(MAY[1], { photos: 5 })];
  assert.deepEqual(keys(two(...photos)), [`left a ${MAY[1]} 0`, `left a ${MAY[1]} 1`]);
  assert.equal(takeBack(`left a ${MAY[1]} 0`)(two(photos[1]), two(...photos)), null);
  assert.deepEqual(takeBack(`left a ${MAY[1]} 1`)(two(...photos), two(...photos)), { take_back: { at: 1 } });
  // One with tours that is back does not count for that.
  assert.deepEqual(takeBack(`left a ${MAY[1]} 0`)(two(photos[0]), two(early, photos[0])), { take_back: { at: 0 } });
  // A flight has no tours, and never do two rows have the same key.
  assert.equal(new Set(keys(two(early, early, day(MAY[1]), late))).size, 4);
});

/** So much of an element as `placeRows` needs; one that moves loses the focus. */
function page(...names) {
  const parent = { children: [], insertBefore: (row, next) => {
    if (next !== null && !parent.children.includes(next)) throw new Error("NotFoundError");
    row.moved++;
    parent.children = parent.children.filter((one) => one !== row);
    parent.children.splice(next === null ? parent.children.length : parent.children.indexOf(next), 0, row);
    row.parentElement = parent;
  } };
  const element = (name) => ({
    name, moved: 0, parentElement: null,
    get nextElementSibling() { return parent.children[parent.children.indexOf(this) + 1] ?? null; },
    contains(other) { return other === this; },
    remove() { parent.children = parent.children.filter((one) => one !== this); },
  });
  const rows = Object.fromEntries(names.map((name) => [name, element(name)]));
  return { parent, rows, names: () => parent.children.map(({ name }) => name).join("") };
}

test("rows are put in their order without moving the one with the focus", () => {
  for (const [before, after] of [["abcd", "abcd"], ["abcd", "dabc"], ["abcd", "bcda"], ["abcd", "dcba"], ["abcd", "ad"], ["ad", "abcd"], ["abc", "dcb"], ["", "ab"]]) {
    for (const focus of after) {
      const { parent, rows, names } = page(..."abcd");
      for (const name of before) parent.insertBefore(rows[name], null);
      for (const row of Object.values(rows)) row.moved = 0;
      placeRows(parent, [...after].map((name) => rows[name]), before.includes(focus) ? rows[focus] : null);
      assert.equal(names(), after, `${before} to ${after}, focus on ${focus}`);
      if (before.includes(focus)) assert.equal(rows[focus].moved, 0, `${before} to ${after} moved ${focus}`);
    }
  }
});

// --- single photos ---------------------------------------------------------------------------

test("a photo is taken out of each kind of row, and in again", () => {
  const now = full();
  for (const [key, at] of [
    [dayKey("a", MAY[1]), { day: { chapter: "a", date: MAY[1] } }],
    ["recording r", { between: "r" }],
    ["loose 2027-07-20", { loose: "2027-07-20" }],
    ["left - 2027-08-01 0", { left_out: 0 }],
    ["left - 2027-08-01 t-2027-08-01", { left_out: 1 }],
  ]) {
    const out = { photo: { at, photo: "x", on: false } };
    assert.deepEqual(takePhoto(key, "x", false)(now, now), out, key);
    // It is in the book already.
    assert.equal(takePhoto(key, "x", true)(now, now), null);
  }
  const without = list([chapter("a", [day(MAY[0], { photos_without: ["x"] })])]);
  const [key, at] = [dayKey("a", MAY[0]), { day: { chapter: "a", date: MAY[0] } }];
  assert.deepEqual(takePhoto(key, "x", true)(without, without), { photo: { at, photo: "x", on: true } });
  assert.equal(takePhoto(key, "x", false)(without, without), null);
  assert.equal(takePhoto("chapter a", "x", false)(now, now), null);
});

test("a photo is found where its day is by then", () => {
  const [x, y] = [{ photos_key: "x" }, { photos_key: "y" }];
  const clicked = list([chapter("a", [day(MAY[0], x), day(MAY[1])]), chapter("b", [day("2027-06-01")])]);
  const moved = list([chapter("a", [day(MAY[1])]), chapter("b", [day(MAY[0], x), day("2027-06-01")])]);
  const at = (step, now, before) => step(now, before)?.photo.at ?? null;
  const step = takePhoto(dayKey("a", MAY[0]), "p", false);
  assert.deepEqual(at(step, moved, clicked), { day: { chapter: "b", date: MAY[0] } });
  const out = list([chapter("a", [day(MAY[1])])], { left_out: [{ ...day(MAY[0], x), chapter: "a" }] });
  assert.deepEqual(at(step, out, clicked), { left_out: 0 });
  assert.equal(at(step, list([]), clicked), null);
  // Of two of one date the number changes with the first one.
  const left = (...days) => list([], { left_out: days.map((of) => ({ ...day(MAY[0], of), chapter: null })) });
  const second = takePhoto(`left - ${MAY[0]} 1`, "p", false);
  assert.deepEqual(at(second, left(x, y), left(x, y)), { left_out: 1 });
  assert.deepEqual(at(second, left(y), left(x, y)), { left_out: 0 });
  // The day has more photos now, but is the same.
  const more = list([chapter("a", [day(MAY[0], { photos_key: "z" })])]);
  assert.deepEqual(at(step, more, clicked), { day: { chapter: "a", date: MAY[0] } });
});
