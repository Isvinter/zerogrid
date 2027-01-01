import test from "node:test";
import assert from "node:assert/strict";

const { UnfoldedDays } = await import("../src/review-day-photos.ts");
const { dayKey, groupsOf, photosAt, photosLabel, speakWith } = await import("../src/review-list-logic.ts");
const { tileAfter } = await import("../src/tile-keys.ts");
const { de } = await import("../src/i18n/de.ts");
speakWith((key, values = {}) => de[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? "")));

/** `photos`: their names, which are the key of the row too. */
const day = (date, photos, more = {}) => ({
  date, when: `am ${date}`, what: "outdoors", name: "Tag draußen", recorded: false, unrecorded: true, tours: [], values: "", until: null, goes_on: false,
  photos: photos.length, photos_key: photos, photos_without: [], ticked: true, ...more,
});
const chapter = (id, ...days) => ({ id, kind: "group", title: id, own_title: false, keywords: "", ticked: true, when: "", values: "", photos: 0, days });
const list = (chapters, more = {}) => ({ chapters, between: null, loose: [], left_out: [], hints: [], pages: 9, suspects: 0, outdated: false, ...more });
const [FIRST, SECOND] = ["2027-05-01", "2027-05-02"];
const A = dayKey("a", FIRST);
const settle = async () => { for (let i = 0; i < 10; i++) await null; };

/** The page with a list in sight; the core answers from its own when `answer` is called. */
function page(shown, isOpen = () => true) {
  const asked = [];
  const failed = [];
  const core = { list: shown };
  let drawn = 0;
  const days = new UnfoldedDays({
    ask: (key) => new Promise((resolve, reject) => asked.push({ key, resolve, reject })),
    changed: () => drawn++,
    failed: (e) => failed.push(e),
  });
  const show = (now) => days.follow(groupsOf(now), isOpen);
  show(shown);
  const answer = async () => {
    const { key, resolve } = asked.shift();
    const row = groupsOf(core.list).flatMap((group) => group.days).find((one) => one.key === key);
    resolve(row === undefined ? null : { photos: [...row.day.photos_key].map((id) => ({ id })), of: row.day.photos_key });
    await settle();
  };
  return {
    days, show, answer, failed, asked, core,
    /** Both know this list. */
    change: (now) => show((core.list = now)),
    of: (key) => days.of(key)?.photos?.map(({ id }) => id).join("") ?? days.of(key),
    waiting: () => asked.map(({ key }) => key),
    drawn: () => drawn,
  };
}

test("a photo that is taken out asks for none again", async () => {
  const p = page(list([chapter("a", day(FIRST, "xyz"))]));
  p.days.toggle(A);
  await p.answer();
  const shown = p.days.of(A);
  p.change(list([chapter("a", day(FIRST, "xyz", { photos_without: ["y"] }))]));
  assert.deepEqual(p.waiting(), []);
  assert.equal(p.days.of(A), shown);
  assert.equal(p.of(A), "xyz");
});

test("a day is unfolded, asked for once, and folded", async () => {
  const p = page(list([chapter("a", day(FIRST, "xyz"), day(SECOND, "u"))]));
  assert.equal(p.of(A), null);
  p.days.toggle(A);
  assert.deepEqual(p.days.of(A), { photos: null });
  p.show(p.core.list);
  assert.deepEqual(p.waiting(), [A]);
  await p.answer();
  assert.deepEqual([p.of(A), p.drawn()], ["xyz", 1]);
  p.show(p.core.list);
  assert.deepEqual(p.waiting(), []);
  // Another one beside it.
  p.days.toggle(dayKey("a", SECOND));
  await p.answer();
  assert.deepEqual([p.of(A), p.of(dayKey("a", SECOND))], ["xyz", "u"]);
  p.days.toggle(A);
  assert.equal(p.days.of(A), null);
});

test("only a row with other photos is asked for again", async () => {
  const two = (first, second) => list([chapter("a", day(FIRST, first), day(SECOND, second))]);
  const p = page(two("xyz", "uvw"));
  for (const date of [FIRST, SECOND]) {
    p.days.toggle(dayKey("a", date));
    await p.answer();
  }
  p.change(two("xyz", "uvt"));
  // What was there stays until the others come.
  assert.deepEqual([p.waiting(), p.of(dayKey("a", SECOND))], [[dayKey("a", SECOND)], "uvw"]);
  await p.answer();
  assert.deepEqual([p.of(A), p.of(dayKey("a", SECOND))], ["xyz", "uvt"]);
  // Its disk is off, and on again.
  p.change(two("", "uvt"));
  assert.deepEqual([p.waiting(), p.of(A)], [[], ""]);
  p.change(two("xyz", "uvt"));
  await p.answer();
  assert.equal(p.of(A), "xyz");
});

test("what is in a closed group is asked for when it opens", async () => {
  let open = true;
  const loose = (photos) => list([chapter("a", day(SECOND, "u"))], { loose: [day(FIRST, photos)] });
  const p = page(loose("xy"), (group) => group === "chapter a" || open);
  p.days.toggle(`loose ${FIRST}`);
  await p.answer();
  open = false;
  p.change(loose("xyz"));
  assert.deepEqual(p.waiting(), []);
  open = true;
  p.show(p.core.list);
  await p.answer();
  assert.equal(p.of(`loose ${FIRST}`), "xyz");
});

test("an answer for another list than the one in sight is dropped", async () => {
  const [old, now] = ["xy", "xyz"].map((photos) => list([chapter("a", day(FIRST, photos))]));
  // The change is stored, and its answer on its way.
  const ahead = page(old);
  ahead.core.list = now;
  ahead.days.toggle(A);
  await ahead.answer();
  assert.deepEqual([ahead.days.of(A), ahead.drawn(), ahead.waiting()], [{ photos: null }, 0, []]);
  ahead.show(now);
  await ahead.answer();
  assert.equal(ahead.of(A), "xyz");
  // The answer for the list before comes after the new one.
  const late = page(old);
  late.days.toggle(A);
  late.show(now);
  assert.deepEqual(late.waiting(), [A, A]);
  await late.answer();
  assert.deepEqual([late.days.of(A), late.drawn()], [{ photos: null }, 0]);
  late.core.list = now;
  await late.answer();
  assert.equal(late.of(A), "xyz");
});

test("nothing comes for who folded it, or left the review", async () => {
  const p = page(list([chapter("a", day(FIRST, "xy"))]));
  p.days.toggle(A);
  p.days.toggle(A);
  await p.answer();
  p.days.toggle(A);
  p.days.clear();
  p.asked.shift().reject({ code: "io" });
  await settle();
  assert.deepEqual([p.days.of(A), p.drawn(), p.failed], [null, 0, []]);
});

test("a day whose photos cannot be read is folded, and that is told", async () => {
  const p = page(list([chapter("a", day(FIRST, "xy"))]));
  p.days.toggle(A);
  p.asked.shift().reject({ code: "io" });
  await settle();
  assert.deepEqual([p.days.of(A), p.drawn(), p.failed], [null, 1, [{ code: "io" }]]);
  // Another try.
  p.days.toggle(A);
  await p.answer();
  assert.equal(p.of(A), "xy");
});

test("a day stays unfolded wherever it goes", async () => {
  const it = day(FIRST, "xy", { tours: ["t"], recorded: true });
  const other = day(SECOND, "u");
  const inA = list([chapter("a", it, other), chapter("b", day("2027-06-01", "v"))]);
  const p = page(inA);
  p.days.toggle(A);
  await p.answer();
  const entry = p.days.of(A);
  const places = [
    [dayKey("b", FIRST), list([chapter("a", other), chapter("b", it, day("2027-06-01", "v"))])],
    [`left b ${FIRST} t`, list([chapter("a", other), chapter("b", day("2027-06-01", "v"))], { left_out: [{ ...it, chapter: "b" }] })],
    ["recording t", list([chapter("a", other)], { between: { ticked: true, values: "", recordings: [{ ...it, id: "t" }] } })],
    [`loose ${FIRST}`, list([chapter("a", other)], { loose: [it] })],
    [A, inA],
  ];
  for (const [key, now] of places) {
    p.change(now);
    // The very same: nothing is asked for, and a large view of it goes on.
    assert.deepEqual([p.days.of(key) === entry, p.days.keyOf(entry), p.waiting()], [true, key, []], key);
  }
});

test("a new list gives a chapter another id, and its days stay unfolded", async () => {
  const p = page(list([chapter("a", day(FIRST, "xy"), day(SECOND, "u"))]));
  for (const key of [A, dayKey("a", SECOND)]) {
    p.days.toggle(key);
    await p.answer();
  }
  // One has more photos than before.
  p.change(list([chapter("n", day(FIRST, "xyz"), day(SECOND, "u"))]));
  assert.deepEqual(p.waiting(), [dayKey("n", FIRST)]);
  await p.answer();
  assert.deepEqual([p.of(dayKey("n", FIRST)), p.of(dayKey("n", SECOND))], ["xyz", "u"]);
});

test("a day that is gone, or part of another one, is not unfolded elsewhere", async () => {
  const two = list([chapter("a", day(FIRST, "xy")), chapter("b", day(FIRST, "uv"))]);
  for (const now of [
    list([chapter("b", day(FIRST, "uvxy"))]),
    list([chapter("b", day(FIRST, "uv"))]),
    // Nobody knows which of them it is.
    list([chapter("b", day(FIRST, "uv")), chapter("c", day(FIRST, "s")), chapter("d", day(FIRST, "t"))]),
  ]) {
    const p = page(two);
    p.days.toggle(A);
    await p.answer();
    const entry = p.days.of(A);
    p.change(now);
    for (const { key } of groupsOf(now).flatMap((group) => group.days)) assert.equal(p.days.of(key), null, key);
    assert.deepEqual([p.days.keyOf(entry), p.waiting()], [null, []]);
    // Nor once it is back.
    p.change(two);
    assert.equal(p.days.of(A), null);
  }
});

test("two unfolded days that become one are unfolded once", async () => {
  const p = page(list([chapter("a", day(FIRST, "xy")), chapter("b", day(FIRST, "uv"))]));
  const both = [A, dayKey("b", FIRST)];
  for (const key of both) {
    p.days.toggle(key);
    await p.answer();
  }
  const entries = both.map((key) => p.days.of(key));
  const N = dayKey("n", FIRST);
  p.change(list([chapter("n", day(FIRST, "uvxy"))]));
  assert.deepEqual([entries.map((entry) => p.days.keyOf(entry)), p.waiting()], [[N, null], [N]]);
  await p.answer();
  assert.equal(p.of(N), "uvxy");
  // One click folds it.
  p.days.toggle(N);
  assert.equal(p.days.of(N), null);
});

test("a day that goes elsewhere before its photos came is asked for there", async () => {
  const it = day(FIRST, "xy");
  const p = page(list([chapter("a", it, day(SECOND, "u")), chapter("b")]));
  p.days.toggle(A);
  p.change(list([chapter("a", day(SECOND, "u")), chapter("b", it)]));
  assert.deepEqual(p.waiting(), [A]);
  await p.answer();
  assert.deepEqual(p.waiting(), [dayKey("b", FIRST)]);
  await p.answer();
  assert.equal(p.of(dayKey("b", FIRST)), "xy");
});

test("each row with photos is named as the core finds it", () => {
  const now = list([chapter("a", day(FIRST, "xy"))], {
    between: { ticked: true, values: "", recordings: [{ ...day(SECOND, "r"), id: "r" }] },
    loose: [day("2027-07-20", "l")],
    left_out: [{ ...day("2027-08-01", "p"), chapter: null }, { ...day("2027-08-01", "q"), chapter: null }],
  });
  const keys = groupsOf(now).flatMap((group) => group.days.map(({ key }) => key));
  assert.deepEqual(keys.map((key) => photosAt(now, key)), [
    { at: { day: { chapter: "a", date: FIRST } }, of: "xy" },
    { at: { between: "r" }, of: "r" },
    { at: { loose: "2027-07-20" }, of: "l" },
    { at: { left_out: 0 }, of: "p" },
    { at: { left_out: 1 }, of: "q" },
  ]);
  for (const none of ["between", "left", "chapter a", dayKey("a", SECOND), "left - 2027-08-01 2"]) assert.equal(photosAt(now, none), null, none);
});

test("the button says how many photos a day has, and which day", () => {
  const label = (photos) => photosLabel(day(FIRST, photos, { when: "1. Mai", name: "Radtour" }));
  assert.deepEqual([label("x"), label("xyz")], ["1 Foto vom 1. Mai, Radtour", "3 Fotos vom 1. Mai, Radtour"]);
});

test("the keys lead through tiles over several lines", () => {
  // Seven tiles in lines of three.
  const tiles = Array.from({ length: 7 }, (_, i) => ({ i, offsetTop: Math.floor(i / 3) * 100 }));
  const to = (at, key) => tileAfter(tiles, at, key)?.i ?? null;
  assert.deepEqual(["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End"].map((key) => to(4, key)), [3, 5, 1, null, 0, 6]);
  assert.deepEqual([to(0, "ArrowLeft"), to(6, "ArrowRight"), to(1, "ArrowUp"), to(3, "ArrowDown")], [null, null, null, 6]);
  assert.equal(tileAfter(tiles, 4, "a"), undefined);
  // All in one line.
  assert.deepEqual([tileAfter(tiles.slice(0, 2), 0, "ArrowDown"), tileAfter(tiles.slice(0, 2), 0, "End").i], [null, 1]);
});
