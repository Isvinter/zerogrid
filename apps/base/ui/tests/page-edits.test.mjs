import test from "node:test";
import assert from "node:assert/strict";

const { PageEdits } = await import("../src/page-edits.ts");

/** A calendar that is as good as what was done to it. */
const calendar = (id, said) => ({ entry: { id, title: id }, undo: said.length > 0, made: { said } });

/** A core whose answers come when `answer` is called, in the order they were asked for. */
function rig() {
  const stored = new Map();
  const asked = [];
  const told = [];
  /** What was read again and is another one, before and after. */
  const reread = [];
  /** Per fault, whether the calendar was opened again. */
  const opened = [];
  const at = (id) => calendar(id, stored.get(id) ?? []);
  const later = (what, act) =>
    new Promise((resolve, reject) => asked.push({ what, answer: () => { try { resolve(act()); } catch (e) { reject(e); } }, fail: (e) => reject(e) }));
  const edits = new PageEdits({
    open: (id) => later(`open ${id}`, () => at(id)),
    changed: (now) => told.push(`changed ${now.entry.id} ${now.made.said.join("")}`),
    reread: ({ before, after }) => reread.push([before, after].map(({ entry, made }) => `${entry.id} ${made.said.join("")}`)),
    failed: (e, before, reopened) => {
      told.push(`failed ${e.code} ${before.entry.id}`);
      opened.push(reopened);
    },
    gone: (e) => e.code === "not_found",
    outdated: ["calendar_changed"],
  });
  const add = (id, word) => () => later(`${word} ${id}`, () => (stored.set(id, [...(stored.get(id) ?? []), word]), at(id)));
  /** Takes back the last word, if there is one. */
  const undo = (id) => edits.undo(id, (now) => (now.undo ? later(`undo ${id}`, () => (stored.set(id, stored.get(id).slice(0, -1)), at(id))) : null));
  const tick = async () => { for (let i = 0; i < 20; i++) await null; };
  const answer = async (fail) => {
    const next = asked.shift();
    if (fail) next.fail(fail);
    else next.answer();
    await tick();
  };
  return { edits, stored, asked, told, reread, opened, add, undo, tick, answer, waiting: () => asked.map(({ what }) => what) };
}

async function opened(id = "k", said = []) {
  const r = rig();
  r.stored.set(id, said);
  const read = r.edits.read(id);
  await r.tick();
  await r.answer();
  await read;
  return r;
}

test("quick clicks are stored one after the other, none is lost and none doubled", async () => {
  const r = await opened();
  for (const word of ["a", "b", "c"]) void r.edits.send("k", r.add("k", word));
  await r.tick();
  assert.deepEqual(r.waiting(), ["a k"]);
  assert.equal(r.edits.busy("k"), true);
  for (let i = 0; i < 3; i++) await r.answer();
  assert.deepEqual(r.stored.get("k"), ["a", "b", "c"]);
  assert.deepEqual(r.told, ["changed k a", "changed k ab", "changed k abc"]);
  assert.equal(r.edits.busy("k"), false);
});

test("each change is made from the last answer", async () => {
  const r = await opened();
  const seen = [];
  const step = (word) => (before) => (seen.push(before.made.said.join("")), r.add("k", word)());
  void r.edits.send("k", step("a"));
  const second = r.edits.send("k", step("b"));
  await r.tick();
  await r.answer();
  await r.answer();
  assert.deepEqual(seen, ["", "a"]);
  const { before, after } = await second;
  assert.deepEqual([before.made.said, after.made.said], [["a"], ["a", "b"]]);
});

test("what became of it is known before the page is told", async () => {
  const r = await opened();
  void r.edits.send("k", r.add("k", "a"), ({ after }) => r.told.push(`done ${after.made.said}`));
  await r.tick();
  await r.answer();
  assert.deepEqual(r.told, ["done a", "changed k a"]);
});

test("a change that has nothing to do asks for nothing", async () => {
  const r = await opened();
  assert.equal(await r.edits.send("k", () => null), null);
  assert.deepEqual([r.waiting(), r.told], [[], []]);
});

test("a calendar read while it is changed is the changed one", async () => {
  const r = await opened();
  void r.edits.send("k", r.add("k", "a"));
  const read = r.edits.read("k");
  await r.tick();
  assert.deepEqual(r.waiting(), ["a k"]);
  await r.answer();
  await r.answer();
  assert.deepEqual((await read).made.said, ["a"]);
});

test("reading a calendar is no change that could be taken back", async () => {
  const r = await opened();
  const read = r.edits.read("k");
  await r.tick();
  assert.equal(r.edits.busy("k"), false);
  void r.edits.send("k", r.add("k", "a"));
  assert.equal(r.edits.busy("k"), true);
  await r.answer();
  await read;
  await r.answer();
  assert.equal(r.edits.busy("k"), false);
});

test("if the calendar is another one by now it is opened again, and that is told", async () => {
  const r = await opened();
  const sent = r.edits.send("k", r.add("k", "a"));
  void r.edits.send("k", r.add("k", "b"));
  await r.tick();
  r.stored.set("k", ["x"]);
  await r.answer({ code: "calendar_changed" });
  assert.deepEqual(r.waiting(), ["open k"]);
  await r.answer();
  assert.equal(await sent, null);
  assert.deepEqual(r.told, ["failed calendar_changed k", "changed k x"]);
  // The next one goes on, from what is there now.
  await r.answer();
  assert.deepEqual(r.told.at(-1), "changed k xb");
});

test("a change that finds its photo gone is told the same way", async () => {
  const r = await opened();
  const sent = r.edits.send("k", () => {
    throw { code: "calendar_changed" };
  });
  await r.tick();
  await r.answer();
  assert.equal(await sent, null);
  assert.deepEqual(r.told, ["failed calendar_changed k", "changed k "]);
});

test("any other fault is told, and nothing is read for it", async () => {
  const r = await opened();
  const sent = r.edits.send("k", r.add("k", "a"));
  await r.tick();
  await r.answer({ code: "calendar_photo_gone" });
  assert.equal(await sent, null);
  assert.deepEqual([r.told, r.waiting()], [["failed calendar_photo_gone k"], []]);
});

test("a fault of the disk after the change was stored is none", async () => {
  const r = await opened();
  const done = [];
  const sent = r.edits.send("k", r.add("k", "a"), () => done.push("done"));
  await r.tick();
  r.stored.set("k", ["a"]);
  await r.answer({ code: "io" });
  await r.answer();
  assert.deepEqual((await sent).after.made.said, ["a"]);
  assert.deepEqual([r.told, done], [["changed k a"], ["done"]]);
  // And one before it is told.
  void r.edits.send("k", r.add("k", "b"));
  await r.tick();
  await r.answer({ code: "io" });
  await r.answer({ code: "io" });
  assert.equal(r.told.at(-1), "failed io k");
});

test("a calendar that was read again and is another one is told with what it was", async () => {
  const r = await opened("k", ["a"]);
  // For the first time there is nothing it was before.
  assert.deepEqual(r.reread, []);
  void r.edits.send("k", r.add("k", "b"));
  await r.tick();
  r.stored.set("k", ["a", "x"]);
  await r.answer({ code: "calendar_changed" });
  assert.deepEqual(r.reread, []);
  await r.answer();
  assert.deepEqual([r.reread, r.told], [[["k a", "k ax"]], ["failed calendar_changed k", "changed k ax"]]);
  // As it was: nothing moved.
  void r.edits.read("k");
  await r.tick();
  await r.answer();
  assert.equal(r.reread.length, 1);
  void r.edits.read("k");
  await r.tick();
  r.stored.set("k", ["y"]);
  await r.answer();
  assert.deepEqual(r.reread[1], ["k ax", "k y"]);
});

test("nothing is told of a calendar that is gone, and what waits is not sent", async () => {
  const r = await opened();
  void r.edits.send("k", r.add("k", "a"));
  void r.edits.send("k", r.add("k", "b"));
  await r.tick();
  await r.answer({ code: "not_found" });
  assert.deepEqual([r.told, r.waiting()], [[], []]);
});

test("after a sign-out no answer is shown, and what waited is not sent", async () => {
  const r = await opened();
  const sent = [r.edits.send("k", r.add("k", "a")), r.edits.send("k", r.add("k", "b"))];
  await r.tick();
  r.edits.forget();
  assert.equal(r.edits.busy("k"), false);
  await r.answer();
  assert.deepEqual(await Promise.all(sent), [null, null]);
  assert.deepEqual([r.told, r.waiting()], [[], []]);
  // A calendar of the next account does not wait for them.
  const read = r.edits.read("other");
  await r.tick();
  assert.deepEqual(r.waiting(), ["open other"]);
  await r.answer();
  await read;
});

test("calendars do not wait for each other", async () => {
  const r = await opened();
  const read = r.edits.read("m");
  await r.tick();
  await r.answer();
  await read;
  void r.edits.send("k", r.add("k", "a"));
  void r.edits.send("m", r.add("m", "b"));
  await r.tick();
  assert.deepEqual(r.waiting(), ["a k", "b m"]);
});

test("whether the calendar could be opened again is told", async () => {
  const r = await opened();
  for (const fault of [undefined, { code: "io" }]) {
    void r.edits.send("k", r.add("k", "a"));
    await r.tick();
    await r.answer({ code: "calendar_changed" });
    await r.answer(fault);
  }
  void r.edits.send("k", r.add("k", "a"));
  await r.tick();
  await r.answer({ code: "calendar_photo_gone" });
  assert.deepEqual(r.opened, [true, false, false]);
});

test("an undo takes back the change that was on its way", async () => {
  const r = await opened("k", ["x"]);
  void r.edits.send("k", r.add("k", "a"));
  const undone = r.undo("k");
  await r.tick();
  await r.answer();
  await r.answer();
  assert.deepEqual((await undone).after.made.said, ["x"]);
});

test("an undo does nothing if the change it was meant for was not made", async () => {
  const r = await opened("k", ["x"]);
  void r.edits.send("k", r.add("k", "a"));
  const undone = r.undo("k");
  await r.tick();
  await r.answer({ code: "calendar_photo_gone" });
  assert.equal(await undone, null);
  assert.deepEqual([r.stored.get("k"), r.waiting()], [["x"], []]);
  // The error is the last that is said.
  assert.equal(r.told.at(-1), "failed calendar_photo_gone k");
  // The next one is for what is there.
  const next = r.undo("k");
  await r.tick();
  await r.answer();
  assert.deepEqual((await next).after.made.said, []);
});

test("each undo is for one of the changes on their way, the last one first", async () => {
  for (const [fails, left] of [[["a"], ["x"]], [["b"], ["x"]], [["a", "b"], ["x"]], [[], ["x"]]]) {
    const r = await opened("k", ["x"]);
    void r.edits.send("k", r.add("k", "a"));
    void r.edits.send("k", r.add("k", "b"));
    const undone = [r.undo("k"), r.undo("k")];
    await r.tick();
    for (const word of ["a", "b"]) await r.answer(fails.includes(word) ? { code: "calendar_photo_gone" } : undefined);
    while (r.waiting().length > 0) await r.answer();
    await Promise.all(undone);
    assert.deepEqual(r.stored.get("k"), left, `fails: ${fails}`);
  }
});

test("an undo asked for after the fault was told is for the step before", async () => {
  const r = await opened("k", ["x"]);
  void r.edits.send("k", r.add("k", "a"));
  void r.edits.send("k", r.add("k", "b"));
  await r.tick();
  await r.answer({ code: "calendar_photo_gone" });
  // "b" is still on its way: the first is for that, the second for "x".
  const undone = [r.undo("k"), r.undo("k")];
  while (r.waiting().length > 0) await r.answer();
  await Promise.all(undone);
  assert.deepEqual(r.stored.get("k"), []);
});

test("a change with nothing to do is none that an undo is for", async () => {
  const r = await opened("k", ["x"]);
  void r.edits.send("k", r.add("k", "a"));
  void r.edits.send("k", () => null);
  void r.undo("k");
  await r.tick();
  while (r.waiting().length > 0) await r.answer();
  assert.deepEqual(r.stored.get("k"), ["x"]);
});

test("a change that changed nothing is no step, and none that an undo is for", async () => {
  const r = await opened("k", ["x"]);
  const failing = r.edits.send("k", r.add("k", "a"));
  void r.edits.send("k", (now) => Promise.resolve(now));
  const undone = r.undo("k");
  await r.tick();
  await r.answer({ code: "calendar_photo_gone" });
  while (r.waiting().length > 0) await r.answer();
  assert.equal(await failing, null);
  assert.equal(await undone, null);
  assert.deepEqual(r.stored.get("k"), ["x"]);
});

test("an undo between two ticks is for the first one", async () => {
  const r = await opened();
  const first = r.edits.send("k", r.add("k", "t"));
  void r.undo("k");
  const second = r.edits.send("k", (now) => (r.told.push(`from ${now.made.said.join("")}`), r.add("k", "u")()));
  await r.tick();
  assert.deepEqual(r.waiting(), ["t k"]);
  while (r.waiting().length > 0) await r.answer();
  await Promise.all([first, second]);
  assert.deepEqual(r.stored.get("k"), ["u"]);
  assert.ok(r.told.includes("from "));
});

test("an undo does nothing if the tick it was meant for was not stored", async () => {
  const r = await opened("k", ["x"]);
  const ticked = r.edits.send("k", r.add("k", "t"));
  const undone = r.undo("k");
  await r.tick();
  await r.answer({ code: "busy" });
  assert.equal(await ticked, null);
  assert.equal(await undone, null);
  assert.deepEqual([r.stored.get("k"), r.waiting()], [["x"], []]);
});

test("a tick that could not be stored counts as a fault when Base is closed", async () => {
  const r = await opened();
  const ticked = r.edits.send("k", r.add("k", "t"));
  const flushed = r.edits.flush(1000);
  await r.tick();
  await r.answer({ code: "io" });
  // The disk may have it all the same.
  assert.deepEqual(r.waiting(), ["open k"]);
  await r.answer();
  assert.equal(await ticked, null);
  assert.equal(await flushed, "failed");
  assert.deepEqual(r.told, ["failed io k", "changed k "]);
});

test("whoever waits for the changes hears whether all of them were made", async () => {
  const r = await opened();
  void r.edits.send("k", r.add("k", "a"));
  await r.tick();
  await r.answer({ code: "busy" });
  // That one was told before, and holds nothing up.
  assert.equal(await r.edits.settled("k"), true);
  void r.edits.send("k", r.add("k", "b"));
  void r.edits.send("k", r.add("k", "c"));
  const settled = r.edits.settled("k");
  await r.tick();
  await r.answer({ code: "busy" });
  await r.answer();
  assert.equal(await settled, false);
  assert.deepEqual(r.stored.get("k"), ["c"]);
  // Of another calendar it says nothing.
  assert.equal(await r.edits.settled("other"), true);
});

test("closing waits for what is on its way, but not for ever", async () => {
  const r = await opened();
  assert.equal(await r.edits.flush(5), "saved");
  void r.edits.send("k", r.add("k", "a"));
  await r.tick();
  assert.equal(await r.edits.flush(5), "timeout");
  const flushed = r.edits.flush(1000);
  await r.answer();
  assert.equal(await flushed, "saved");
  void r.edits.send("k", r.add("k", "b"));
  const failed = r.edits.flush(1000);
  await r.tick();
  await r.answer({ code: "calendar_photo_gone" });
  assert.equal(await failed, "failed");
  assert.equal(await r.edits.flush(5), "saved");
});
