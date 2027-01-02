import test from "node:test";
import assert from "node:assert/strict";

const { ReviewEdits } = await import("../src/review-edits.ts");
const { join, leaveOut, move, dayKey, takePhoto, tick } = await import("../src/review-list-logic.ts");

/** A change that is always due. */
const entitle = (chapter, title) => () => ({ title: { chapter, title } });

const WAIT = 600;
const day = (date) => ({ date, when: date, what: "outdoors", name: "Tag draußen", recorded: false, unrecorded: true, tours: [], values: "", until: null, goes_on: false, photos: 1, photos_key: `of ${date}`, photos_without: [], ticked: true });
const chapter = (id, ...dates) => ({ id, kind: "group", title: `Titel ${id}`, own_title: false, keywords: "", ticked: true, when: "", values: "", photos: 1, days: dates.map(day) });
const fresh = () => ({ chapters: [chapter("a", "2027-05-01", "2027-05-02"), chapter("b", "2027-06-01")], between: null, loose: [], left_out: [], hints: [], pages: 9, suspects: 0, outdated: false });

/** What the core does with a change, as far as the tests need it. */
function apply(list, edit) {
  const [[what, e]] = Object.entries(edit);
  const at = (id) => list.chapters.find((one) => one.id === id);
  if (what === "tick_chapter") at(e.chapter).ticked = e.on;
  if (what === "tick_day") at(e.chapter).days.find(({ date }) => date === e.date).ticked = e.on;
  if (what === "photo") {
    const day = at(e.at.day.chapter).days.find(({ date }) => date === e.at.day.date);
    day.photos_without = day.photos_without.filter((id) => id !== e.photo).concat(e.on ? [] : [e.photo]);
  }
  if (what === "keywords") at(e.chapter).keywords = e.keywords;
  if (what === "title") Object.assign(at(e.chapter), { title: e.title || `Titel ${e.chapter}`, own_title: e.title !== "" });
  if (what === "leave_out_chapter") list.chapters = list.chapters.filter(({ id }) => id !== e.chapter);
  if (what === "leave_out") at(e.day.chapter).days = at(e.day.chapter).days.filter(({ date }) => date !== e.day.date);
  if (what === "join") {
    const [[upper, lower]] = [list.chapters.slice(list.chapters.findIndex(({ id }) => id === e.chapter))];
    upper.days.push(...lower.days);
    upper.keywords = [upper.keywords, lower.keywords].filter((one) => one !== "").join(", ");
    list.chapters = list.chapters.filter((one) => one !== lower);
  }
  if (what === "move") {
    const { chapter: from, date } = e.from.day;
    const taken = at(from).days.find((one) => one.date === date);
    at(from).days = at(from).days.filter((one) => one !== taken);
    at(e.to).days.push(taken);
  }
}

/** A core whose answers come when `answer` is called, in the order they were asked for. */
async function rig(t) {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const stored = new Map([["r", fresh()]]);
  const asked = [];
  const shown = [];
  const told = [];
  const lost = [];
  /** What the page does when a list begins to be put together anew, or that is over. */
  const page = { renewing: () => undefined, titleField: () => null };
  const open = (id) => structuredClone({ entry: { id, title: id }, remarks: [], list: stored.get(id), made: null });
  const later = (what, act) =>
    new Promise((resolve, reject) => {
      const answer = () => {
        try { resolve(act()); } catch (e) { reject(e); }
      };
      asked.push({ what, answer, act, fail: reject });
    });
  const edits = new ReviewEdits(
    {
      open: (id) => later(`open ${id}`, () => open(id)),
      edit: (id, edit) => later(JSON.stringify(edit), () => (apply(stored.get(id), edit), open(id))),
      renew: (id) => later(`renew ${id}`, () => open(id)),
      changed: (review) => shown.push(review.list),
      failed: (e, review) => told.push(`${e.code} ${review.entry.id}`),
      gone: (e) => e.code === "not_found",
      renewing: (id) => page.renewing(id),
      titleField: (id, chapter) => page.titleField(id, chapter),
      lost: (review, words) => lost.push({ id: review.entry.id, words }),
    },
    WAIT,
  );
  const settle = async () => { for (let i = 0; i < 40; i++) await null; };
  const answer = async (fail, isStored = false) => {
    const next = asked.shift();
    if (isStored) next.act();
    if (fail) next.fail({ code: fail });
    else next.answer();
    await settle();
  };
  const rest = async (ms = WAIT) => { t.mock.timers.tick(ms); await settle(); };
  const read = edits.read("r");
  await settle();
  await answer();
  await read;
  const click = (key, on) => edits.tick("r", key, on, tick(key, on));
  return { edits, tick: click, stored, asked, shown, told, lost, page, answer, settle, rest, waiting: () => asked.map(({ what }) => what), list: () => stored.get("r"), last: () => shown.at(-1) };
}
const code = (what) => JSON.stringify(what);
const words = (r, chapter = 0) => r.last().chapters[chapter].keywords;

test("a photo is taken out once, however often that is asked for, and where its day is by then", async (t) => {
  const r = await rig(t);
  const first = dayKey("a", "2027-05-01");
  const without = (chapter, at) => r.list().chapters[chapter].days[at].photos_without;
  const moved = r.edits.send("r", move(first, "b"));
  const sent = [false, false, true, false].map((on) => r.edits.send("r", takePhoto(first, "x", on)));
  await r.settle();
  for (let i = 0; i < 4; i++) await r.answer();
  assert.deepEqual(await Promise.all([moved, ...sent]), ["made", "made", "none", "made", "made"]);
  assert.deepEqual([r.waiting(), without(0, 0), without(1, 1)], [[], [], ["x"]]);
  assert.deepEqual(r.last().chapters[1].days[1].photos_without, ["x"]);
});

test("what is asked of the list waits for the changes before it, and for nobody who left", async (t) => {
  const r = await rig(t);
  const dates = (now) => now.chapters[0].days.map(({ date }) => date).join(" ");
  const change = r.edits.send("r", leaveOut(dayKey("a", "2027-05-01")));
  const asked = r.edits.ask("r", (now) => Promise.resolve(dates(now)));
  await r.settle();
  assert.equal(r.waiting().length, 1);
  await r.answer();
  assert.deepEqual([await change, await asked], ["made", "2027-05-02"]);
  // There is nothing to ask about, or it cannot be answered: what comes after it goes on.
  assert.equal(await r.edits.ask("r", () => null), null);
  await assert.rejects(r.edits.ask("r", () => Promise.reject({ code: "io" })), { code: "io" });
  // It is no change that closing would wait for.
  let over;
  const long = r.edits.ask("r", () => new Promise((resolve) => (over = resolve)));
  await r.settle();
  assert.equal(await r.edits.stored("r"), true);
  const next = r.edits.ask("r", (now) => Promise.resolve(dates(now)));
  r.edits.forget("r");
  over("late");
  assert.deepEqual([await long, await next], ["late", null]);
});

test("quick clicks are stored one after the other, none is lost", async (t) => {
  const r = await rig(t);
  void r.tick("chapter a", false);
  void r.tick(dayKey("a", "2027-05-01"), false);
  void r.edits.send("r", move(dayKey("a", "2027-05-02"), "b"));
  await r.settle();
  assert.deepEqual(r.waiting(), [code({ tick_chapter: { chapter: "a", on: false } })]);
  for (let i = 0; i < 3; i++) await r.answer();
  assert.deepEqual(r.list().chapters.map(({ days }) => days.length), [1, 2]);
  assert.deepEqual([r.list().chapters[0].ticked, r.list().chapters[0].days[0].ticked], [false, false]);
  assert.deepEqual(r.told, []);
});

test("an answer does not take back a tick that is still on its way", async (t) => {
  const r = await rig(t);
  void r.tick("chapter a", false);
  void r.tick("chapter b", false);
  // Seen at once.
  assert.deepEqual(r.last().chapters.map(({ ticked }) => ticked), [false, false]);
  await r.settle();
  await r.answer();
  assert.deepEqual(r.last().chapters.map(({ ticked }) => ticked), [false, false]);
  await r.answer();
  assert.deepEqual(r.list().chapters.map(({ ticked }) => ticked), [false, false]);
});

test("off and on again ends as it was clicked last", async (t) => {
  const r = await rig(t);
  for (const on of [false, true, false]) void r.tick("chapter a", on);
  await r.settle();
  for (let i = 0; i < 3; i++) {
    assert.equal(r.last().chapters[0].ticked, false);
    await r.answer();
  }
  assert.equal(r.list().chapters[0].ticked, false);
  assert.equal(r.last().chapters[0].ticked, false);
});

test("a click on a day that is just being moved is for that day", async (t) => {
  const r = await rig(t);
  void r.edits.send("r", move(dayKey("a", "2027-05-02"), "b"));
  void r.tick(dayKey("a", "2027-05-02"), false);
  await r.settle();
  await r.answer();
  assert.deepEqual(r.waiting(), [code({ tick_day: { chapter: "b", date: "2027-05-02", on: false } })]);
});

test("leaving a day out twice does not take another one of that date", async (t) => {
  const r = await rig(t);
  r.list().chapters[1].days.push(day("2027-05-02"));
  const read = r.edits.read("r");
  await r.settle();
  await r.answer();
  await read;
  // It takes a while, nothing is seen, and it is chosen again.
  const clicks = [1, 2].map(() => r.edits.send("r", leaveOut(dayKey("a", "2027-05-02"))));
  const ticked = r.tick(dayKey("a", "2027-05-02"), false);
  await r.settle();
  await r.answer();
  assert.deepEqual(r.waiting(), []);
  assert.deepEqual(await Promise.all([...clicks, ticked]), ["made", "none", "none"]);
  assert.deepEqual(r.list().chapters.map(({ days }) => days.length), [1, 2]);
  assert.equal(r.list().chapters[1].days[1].ticked, true);
});

test("a fault in the middle shows what is stored, and the rest goes on", async (t) => {
  const r = await rig(t);
  const first = r.tick("chapter a", false);
  const second = r.tick("chapter b", false);
  const third = r.edits.send("r", entitle("a", "Am Meer"));
  await r.settle();
  await r.answer();
  await r.answer("storage");
  assert.deepEqual(r.told, ["storage r"]);
  assert.deepEqual(r.last().chapters.map(({ ticked }) => ticked), [false, true]);
  await r.answer();
  assert.deepEqual(await Promise.all([first, second, third]), ["made", "failed", "made"]);
  assert.equal(r.last().chapters[0].title, "Am Meer");
});

test("if it is not there any more the list is read again", async (t) => {
  const r = await rig(t);
  const sent = r.edits.send("r", leaveOut("chapter b"));
  await r.settle();
  r.list().chapters.pop();
  await r.answer("review_not_here");
  assert.deepEqual(r.waiting(), ["open r"]);
  await r.answer();
  assert.equal(await sent, "failed");
  assert.deepEqual(r.told, ["review_not_here r"]);
  assert.equal(r.last().chapters.length, 1);
});

test("a change that was stored before the fault counts", async (t) => {
  const r = await rig(t);
  const sent = r.edits.send("r", leaveOut("chapter b"));
  await r.settle();
  await r.answer("io", true);
  await r.answer();
  assert.deepEqual([await sent, r.told, r.last().chapters.length], ["made", [], 1]);
  const other = r.edits.send("r", entitle("a", "Am Meer"));
  await r.settle();
  await r.answer("io");
  await r.answer();
  assert.deepEqual([await other, r.told], ["failed", ["io r"]]);
});

test("what changes nothing is not asked for", async (t) => {
  const r = await rig(t);
  assert.equal(await r.edits.send("r", tick("chapter a", true)), "none");
  assert.deepEqual([r.waiting(), r.told], [[], []]);
});

// --- keywords ------------------------------------------------------------------------

test("keywords are stored after a rest, once", async (t) => {
  const r = await rig(t);
  r.edits.type("r", "keywords", "a", "E");
  await r.rest(WAIT - 1);
  r.edits.type("r", "keywords", "a", "Eis");
  await r.rest(WAIT - 1);
  assert.deepEqual(r.waiting(), []);
  await r.rest(1);
  assert.deepEqual(r.waiting(), [code({ keywords: { chapter: "a", keywords: "Eis" } })]);
  r.edits.commit("r");
  await r.answer();
  assert.deepEqual([r.waiting(), r.list().chapters[0].keywords], [[], "Eis"]);
});

test("leaving the field stores at once", async (t) => {
  const r = await rig(t);
  r.edits.type("r", "keywords", "a", "Eis");
  r.edits.commit("r");
  await r.settle();
  assert.equal(r.waiting().length, 1);
  await r.answer();
  await r.rest();
  assert.deepEqual(r.waiting(), []);
});

test("an answer does not bring back older words than those typed", async (t) => {
  const r = await rig(t);
  r.edits.type("r", "keywords", "a", "Eis");
  await r.rest();
  r.edits.type("r", "keywords", "a", "Eis am Hafen");
  await r.answer();
  assert.equal(words(r), "Eis am Hafen");
  void r.tick("chapter b", false);
  // What was typed goes first.
  await r.settle();
  assert.deepEqual(r.waiting(), [code({ keywords: { chapter: "a", keywords: "Eis am Hafen" } })]);
  await r.answer();
  await r.answer();
  assert.equal(r.list().chapters[0].keywords, "Eis am Hafen");
  assert.equal(words(r), "Eis am Hafen");
});

test("words typed while the same ones are on their way are stored as they end", async (t) => {
  const r = await rig(t);
  r.edits.type("r", "keywords", "a", "Eis");
  await r.rest();
  r.edits.type("r", "keywords", "a", "Eis!");
  r.edits.type("r", "keywords", "a", "Eis");
  await r.answer();
  await r.rest();
  assert.deepEqual([r.waiting(), r.list().chapters[0].keywords], [[], "Eis"]);
  assert.equal(await r.edits.stored("r"), true);
});

test("words that could not be stored stay, and are tried again", async (t) => {
  const r = await rig(t);
  r.edits.type("r", "keywords", "a", "Eis");
  await r.rest();
  await r.answer("storage");
  assert.equal(words(r), "Eis");
  assert.equal(r.edits.refused("r", "keywords", "a"), "Eis");
  const stored = r.edits.stored("r");
  await r.settle();
  await r.answer();
  assert.equal(await stored, true);
  assert.deepEqual([r.list().chapters[0].keywords, r.edits.refused("r", "keywords", "a")], ["Eis", null]);
});

test("a title waits for the end of the typing, and Escape drops it", async (t) => {
  const r = await rig(t);
  r.edits.type("r", "title", "a", "Am");
  await r.rest(10 * WAIT);
  assert.deepEqual(r.waiting(), []);
  r.edits.drop("r", "title", "a");
  r.edits.commit("r");
  await r.settle();
  assert.deepEqual(r.waiting(), []);
  r.edits.type("r", "title", "a", "Am Meer");
  r.edits.commit("r");
  await r.settle();
  assert.deepEqual(r.waiting(), [code({ title: { chapter: "a", title: "Am Meer" } })]);
  await r.answer("storage");
  assert.equal(r.edits.refused("r", "title", "a"), "Am Meer");
});

test("only a title that is another one, or not the user's own yet, is stored", async (t) => {
  const r = await rig(t);
  const typed = async (title) => {
    r.edits.type("r", "title", "a", title);
    r.edits.commit("r");
    await r.settle();
    const waiting = r.waiting();
    if (waiting.length > 0) await r.answer();
    return waiting;
  };
  const sent = (title) => [code({ title: { chapter: "a", title } })];
  // Nothing typed: as proposed, which it is.
  assert.deepEqual(await typed(""), []);
  assert.deepEqual(await typed("Titel a"), sent("Titel a"));
  assert.deepEqual(await typed("Titel a"), []);
  assert.deepEqual(await typed(""), sent(""));
  assert.equal(r.list().chapters[0].own_title, false);
});

test("the page knows which words are not stored yet", async (t) => {
  const r = await rig(t);
  assert.equal(r.edits.typed("r", "keywords", "a"), null);
  r.edits.type("r", "keywords", "a", "");
  assert.equal(r.edits.typed("r", "keywords", "a"), "");
  r.edits.type("r", "keywords", "a", "Eis");
  await r.rest();
  assert.equal(r.edits.typed("r", "keywords", "a"), "Eis");
  await r.answer();
  assert.equal(r.edits.typed("r", "keywords", "a"), null);
});

// --- words without a place ---------------------------------------------------------------------

/** The list as it is put together anew, with other chapters. */
const regrouped = () => ({ ...fresh(), chapters: [chapter("x", "2027-05-01", "2027-05-02"), chapter("b", "2027-06-01")] });

test("words of a chapter that is gone are told, and wait for nothing", async (t) => {
  const r = await rig(t);
  void r.edits.send("r", leaveOut("chapter b"));
  r.edits.type("r", "keywords", "b", "Eis");
  await r.settle();
  await r.answer();
  await r.rest();
  assert.deepEqual(r.lost, [{ id: "r", words: [{ title: "Titel b", text: "Eis" }] }]);
  assert.deepEqual([r.waiting(), await r.edits.stored("r")], [[], true]);
});

test("words typed while the list is put together anew are told if their chapter is gone", async (t) => {
  const r = await rig(t);
  void r.edits.renew("r");
  r.edits.type("r", "keywords", "a", "Eis mit Opa");
  r.edits.type("r", "title", "a", "Am Meer");
  r.edits.type("r", "keywords", "b", "Regen");
  await r.settle();
  r.stored.set("r", regrouped());
  const flushed = r.edits.flush(3000);
  await r.settle();
  await r.answer();
  // Those of the chapter that is there still are stored.
  assert.deepEqual(r.waiting(), [code({ keywords: { chapter: "b", keywords: "Regen" } })]);
  await r.answer();
  const words = [{ title: "Titel a", text: "Eis mit Opa" }, { title: "Titel a", text: "Am Meer" }];
  assert.deepEqual(r.lost, [{ id: "r", words }]);
  // The window stays open once, so that they can be read.
  assert.equal(await flushed, "failed");
  assert.deepEqual(r.edits.lost("r"), words);
  assert.equal(await r.edits.flush(3000), "saved");
  r.edits.dismiss("r");
  assert.deepEqual(r.edits.lost("r"), []);
});

test("words on their way behind the new list are told as well", async (t) => {
  const r = await rig(t);
  void r.edits.renew("r");
  r.edits.type("r", "keywords", "a", "Eis");
  await r.rest();
  r.stored.set("r", regrouped());
  await r.answer();
  assert.deepEqual([r.waiting(), r.lost.length, r.edits.typed("r", "keywords", "a")], [[], 1, null]);
});

test("of a title that was refused the words are told that stand in its field by now", async (t) => {
  const r = await rig(t);
  const fields = { a: " Am See ", b: "" };
  r.page.titleField = (_, chapter) => fields[chapter] ?? null;
  r.edits.type("r", "title", "a", "Am Meer");
  r.edits.type("r", "title", "b", "Im Wald");
  r.edits.commit("r");
  await r.settle();
  for (let i = 0; i < 2; i++) await r.answer("review_text");
  assert.equal(r.edits.refused("r", "title", "a"), "Am Meer");
  const gone = { ...fresh(), chapters: [] };
  const read = r.edits.read("r");
  r.stored.set("r", gone);
  await r.settle();
  await r.answer();
  await read;
  // Who emptied it wanted no words.
  assert.deepEqual(r.lost, [{ id: "r", words: [{ title: "Titel a", text: "Am See" }] }]);
});

test("of a title that was refused the words as they were are told if its field is not there", async (t) => {
  const r = await rig(t);
  r.edits.type("r", "title", "a", "Am Meer");
  r.edits.commit("r");
  await r.settle();
  await r.answer("review_text");
  const read = r.edits.read("r");
  r.stored.set("r", regrouped());
  await r.settle();
  await r.answer();
  await read;
  assert.deepEqual(r.lost, [{ id: "r", words: [{ title: "Titel a", text: "Am Meer" }] }]);
});

/** "Mit dem nächsten verbinden". */
const joins = (r, chapter = "a", next = "b") => r.edits.join("r", chapter, join(chapter, next));

test("as long as a chapter gets the next one the page knows that its keywords are to rest", async (t) => {
  const r = await rig(t);
  Object.assign(r.list().chapters[1], { keywords: "Regen" });
  const read = r.edits.read("r");
  await r.settle();
  await r.answer();
  await read;
  r.edits.type("r", "keywords", "a", "Eis");
  const drawn = r.shown.length;
  const joined = joins(r);
  // Drawn at once, before anything can be typed.
  assert.deepEqual([r.edits.joining("r", "a"), r.edits.joining("r", "b"), r.edits.renewing("r")], [true, false, false]);
  assert.equal(r.shown.length, drawn + 1);
  await r.settle();
  // What was typed before goes first.
  assert.deepEqual(r.waiting(), [code({ keywords: { chapter: "a", keywords: "Eis" } })]);
  await r.answer();
  assert.equal(r.edits.joining("r", "a"), true);
  let atTheEnd;
  const { push } = r.shown;
  r.shown.push = (...lists) => { atTheEnd = r.edits.joining("r", "a"); return push.apply(r.shown, lists); };
  await r.answer();
  assert.deepEqual([await joined, atTheEnd, words(r)], ["made", false, "Eis, Regen"]);
});

test("the keywords rest no longer if the chapters could not be joined", async (t) => {
  const r = await rig(t);
  const joined = joins(r);
  await r.settle();
  await r.answer("io");
  await r.answer();
  assert.deepEqual([await joined, r.edits.joining("r", "a"), r.told], ["failed", false, ["io r"]]);
  const again = joins(r);
  await r.settle();
  r.edits.forget();
  assert.equal(r.edits.joining("r", "a"), false);
  await r.answer();
  assert.equal(await again, "gone");
});

test("a chapter whose keywords were refused does not get the next one", async (t) => {
  const r = await rig(t);
  Object.assign(r.list().chapters[1], { keywords: "Regen" });
  r.edits.type("r", "keywords", "a", "Eis");
  const joined = joins(r);
  await r.settle();
  await r.answer("review_text");
  // Else the words that are still to be stored would take the place of both.
  assert.deepEqual([await joined, r.waiting(), r.edits.joining("r", "a")], ["none", [], false]);
  assert.deepEqual([r.told, words(r), r.list().chapters.length], [["review_text r"], "Eis", 2]);
});

test("nothing is told where nothing was lost", async (t) => {
  const r = await rig(t);
  r.list().chapters[0].keywords = "Eis";
  const read = r.edits.read("r");
  await r.settle();
  await r.answer();
  await read;
  void r.edits.renew("r");
  r.edits.type("r", "keywords", "a", "Ei");
  r.edits.type("r", "keywords", "a", "Eis");
  r.edits.type("r", "title", "a", "  ");
  r.stored.set("r", regrouped());
  await r.settle();
  await r.answer();
  assert.deepEqual([r.lost, await r.edits.stored("r")], [[], true]);
});

test("words for a list that is a book by now are told", async (t) => {
  const r = await rig(t);
  const read = r.edits.read("r");
  r.edits.type("r", "keywords", "a", "Eis");
  r.stored.set("r", null);
  await r.settle();
  await r.answer();
  await read;
  assert.deepEqual(r.lost, [{ id: "r", words: [{ title: "Titel a", text: "Eis" }] }]);
});

test("the page knows how long a list is put together anew, and what it still holds goes before", async (t) => {
  const r = await rig(t);
  const seen = [];
  r.page.renewing = (id) => {
    seen.push(r.edits.renewing(id));
    if (!r.edits.renewing(id)) return;
    r.edits.type(id, "title", "a", "Am Meer");
    r.edits.commit(id);
  };
  const renewed = r.edits.renew("r");
  assert.equal(r.edits.renewing("r"), true);
  await r.settle();
  assert.deepEqual(r.waiting(), [code({ title: { chapter: "a", title: "Am Meer" } })]);
  await r.answer();
  const drawn = r.shown.length;
  assert.deepEqual([r.waiting(), r.edits.renewing("r")], [["renew r"], true]);
  // It is over before the new list is drawn.
  r.page.renewing = (id) => seen.push([r.edits.renewing(id), r.shown.length - drawn]);
  await r.answer();
  assert.equal(await renewed, "made");
  assert.deepEqual(seen, [true, [false, 0]]);
});

test("it is over as well if it fails", async (t) => {
  const r = await rig(t);
  const failed = r.edits.renew("r");
  await r.settle();
  await r.answer("storage");
  assert.deepEqual([await failed, r.edits.renewing("r")], ["failed", false]);
  // It is deleted: the page must not wait for it.
  const told = [];
  r.page.renewing = (id) => told.push(r.edits.renewing(id));
  const deleted = r.edits.renew("r");
  await r.settle();
  await r.answer("not_found");
  assert.deepEqual([await deleted, told], ["gone", [true, false]]);
});

test("with another account no new list is waited for", async (t) => {
  const r = await rig(t);
  const gone = r.edits.renew("r");
  await r.settle();
  r.edits.forget();
  assert.equal(r.edits.renewing("r"), false);
  await r.answer();
  assert.equal(await gone, "gone");
});

// --- before the page closes, and other accounts -------------------------------------------

test("closing stores what is typed and waits for it", async (t) => {
  const r = await rig(t);
  r.edits.type("r", "keywords", "a", "Eis");
  const flushed = r.edits.flush(3000);
  await r.settle();
  await r.answer();
  assert.equal(await flushed, "saved");
  assert.equal(r.list().chapters[0].keywords, "Eis");
});

test("closing tells what could not be stored", async (t) => {
  const r = await rig(t);
  const before = r.edits.newEdits();
  r.edits.type("r", "keywords", "a", "Eis");
  assert.ok(r.edits.newEdits() > before);
  const flushed = r.edits.flush(3000);
  await r.settle();
  await r.answer("storage");
  assert.equal(await flushed, "failed");
});

test("trying the same words again is no new edit", async (t) => {
  const r = await rig(t);
  r.edits.type("r", "title", "a", "Am Meer");
  r.edits.commit("r");
  await r.settle();
  await r.answer("storage");
  const before = r.edits.newEdits();
  r.edits.type("r", "title", "a", "Am Meer");
  assert.equal(r.edits.newEdits(), before);
  r.edits.type("r", "title", "a", "Am See");
  assert.ok(r.edits.newEdits() > before);
});

test("a title that was refused and is dropped shows the stored one", async (t) => {
  const r = await rig(t);
  r.edits.type("r", "title", "a", "Am Meer");
  r.edits.commit("r");
  await r.settle();
  await r.answer("storage");
  assert.equal(r.last().chapters[0].title, "Am Meer");
  r.edits.drop("r", "title", "a");
  assert.equal(r.last().chapters[0].title, "Titel a");
});

test("closing does not wait for ever", async (t) => {
  const r = await rig(t);
  void r.tick("chapter a", false);
  const flushed = r.edits.flush(3000);
  await r.rest(3000);
  assert.equal(await flushed, "timeout");
});

test("closing does not wait for a list that is only read", async (t) => {
  const r = await rig(t);
  void r.edits.read("r");
  await r.settle();
  assert.deepEqual(r.waiting(), ["open r"]);
  assert.deepEqual([await r.edits.flush(3000), await r.edits.stored("r")], ["saved", true]);
});

test("closing tells words that could not be stored in time", async (t) => {
  const r = await rig(t);
  void r.edits.read("r");
  r.edits.type("r", "keywords", "a", "Eis");
  const flushed = r.edits.flush(3000);
  await r.rest(3000);
  assert.equal(await flushed, "failed");
});

test("with another account nothing more is sent, and no answer counts", async (t) => {
  const r = await rig(t);
  const first = r.tick("chapter a", false);
  const second = r.tick("chapter b", false);
  r.edits.type("r", "keywords", "a", "Eis");
  await r.settle();
  const [seen, sent] = [r.shown.length, r.waiting().length];
  r.edits.forget();
  await r.answer();
  await r.rest();
  assert.deepEqual([r.waiting().length, r.shown.length, r.told], [sent - 1, seen, []]);
  assert.deepEqual(await Promise.all([first, second]), ["gone", "gone"]);
});

test("that it is deleted is told by the page, not as a fault", async (t) => {
  const r = await rig(t);
  const sent = r.tick("chapter a", false);
  await r.settle();
  await r.answer("not_found");
  assert.deepEqual([await sent, r.told], ["gone", []]);
});

test("a list whose book is being made is not changed", async (t) => {
  const r = await rig(t);
  const first = r.tick("chapter a", false);
  const second = r.tick("chapter b", false);
  await r.settle();
  r.stored.set("r", null);
  await r.answer("book_busy");
  await r.answer();
  assert.deepEqual([await first, await second, r.waiting()], ["failed", "none", []]);
});

test("putting it together anew waits for the changes before", async (t) => {
  const r = await rig(t);
  r.edits.type("r", "keywords", "a", "Eis");
  const renewed = r.edits.renew("r");
  await r.settle();
  assert.deepEqual(r.waiting(), [code({ keywords: { chapter: "a", keywords: "Eis" } })]);
  await r.answer();
  assert.deepEqual(r.waiting(), ["renew r"]);
  await r.answer();
  assert.equal(await renewed, "made");
});
