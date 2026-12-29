import test from "node:test";
import assert from "node:assert/strict";

const { GroupDraft, PeopleBoard } = await import("../src/people-board.ts");

const settle = () => new Promise((resolve) => setTimeout(resolve, 2));

function later() {
  const it = {};
  it.promise = new Promise((resolve, reject) => Object.assign(it, { resolve, reject }));
  return it;
}

/** A group of `size` faces "a0", "a1", …; the first three are its examples. */
const group = (name, size = 5) => {
  const faces = Array.from({ length: size }, (_, i) => `${name}${i}`);
  return { size, faces, examples: faces.slice(0, 3) };
};
const question = (face, person = "emma") => ({ face, person, photo: { id: `p-${face}`, tour: false } });
const EMMA = { id: "emma", name: "Emma", photos: 3, face: null };
const OMA = { id: "oma", name: "Oma", photos: 2, face: null };
const overview = (more = {}) => ({ persons: [EMMA], ignored: 0, groups: [], more_groups: 0, questions: [], more_questions: 0, ...more });

/** A board whose core answers `core.now`, or what `core.wait` holds back. */
async function boardWith(now, held = () => false) {
  const core = { now, asks: 0, wait: null, takenBack: 0, takeBack: async () => {} };
  const seen = { changed: 0, stored: 0, told: [], failed: [], back: [] };
  const it = { core, seen, held };
  it.board = new PeopleBoard(
    {
      overview: () => (core.asks++, core.wait === null ? Promise.resolve(core.now) : core.wait.promise),
      takeBack: () => (core.takenBack++, core.takeBack()),
    },
    {
      changed: () => seen.changed++,
      stored: () => seen.stored++,
      isHeld: (slot) => it.held(slot),
      told: (text) => seen.told.push(text),
      failed: (slot, code) => seen.failed.push([slot.key, code]),
      back: (slot) => seen.back.push(slot.key),
    },
  );
  it.board.setActive(true);
  await settle();
  return it;
}

const names = (slots) => slots.map(({ faces }) => faces[0]);
const named = (run = async () => {}) => ({ run, said: "Emma" });

test("a draft confirms what is ticked and was seen, and nothing else", () => {
  const draft = new GroupDraft(group("a", 6));
  assert.deepEqual(draft.chosen(), []);
  for (const face of ["a0", "a1", "a2", "a5"]) draft.see(face);
  assert.deepEqual(draft.chosen(), ["a0", "a1", "a2"]);
  assert.equal(draft.rest(), 3);
  draft.toggle("a1");
  assert.deepEqual(draft.chosen(), ["a0", "a2"]);
  // Neither the one that was taken out nor those that are confirmed.
  assert.equal(draft.rest(), 3);
  draft.toggle("a1");
  assert.equal(draft.touched, false);
});

test("those that were seen and taken out are told apart, also once the others are closed again", () => {
  const draft = new GroupDraft(group("a", 6));
  draft.all = true;
  for (const face of ["a0", "a1", "a4"]) draft.see(face);
  // Of the last one there is no picture.
  for (const face of ["a1", "a4", "a5"]) draft.toggle(face);
  assert.deepEqual(draft.others(), ["a1", "a4"]);
  draft.all = false;
  assert.deepEqual(draft.chosen(), ["a0"]);
  assert.deepEqual(draft.others(), ["a1", "a4"]);
});

test("with all of them open, those that were scrolled into sight count too", () => {
  const draft = new GroupDraft(group("a", 6));
  for (const face of ["a0", "a1", "a2"]) draft.see(face);
  draft.all = true;
  assert.equal(draft.touched, true);
  assert.deepEqual(draft.shown(), ["a0", "a1", "a2", "a3", "a4", "a5"]);
  assert.deepEqual(draft.chosen(), ["a0", "a1", "a2"]);
  draft.see("a3");
  draft.see("a4");
  draft.toggle("a4");
  assert.deepEqual(draft.chosen(), ["a0", "a1", "a2", "a3"]);
  assert.equal(draft.rest(), 1);
  // Closed again: only the examples are in sight.
  draft.all = false;
  assert.deepEqual(draft.chosen(), ["a0", "a1", "a2"]);
  assert.equal(draft.touched, true);
});

test("the cards follow the overview, and one with the same examples stays the same", async () => {
  const { board, core } = await boardWith(overview({ groups: [group("a"), group("b")], more_groups: 4 }));
  assert.deepEqual(names(board.groups), ["a0", "b0"]);
  assert.equal(board.groupsLeft, 6);
  const [a] = board.groups;
  core.now = overview({ groups: [group("c"), group("a", 9)], questions: [question("q")] });
  await board.ask();
  assert.deepEqual(names(board.groups), ["c0", "a0"]);
  assert.equal(board.groups[1], a);
  assert.equal(a.draft.group.size, 9);
  assert.equal(board.questions.length, 1);
});

test("a card somebody works on neither changes nor moves, nor do those above it", async () => {
  const it = await boardWith(overview({ groups: [group("a"), group("b"), group("c")] }));
  const { board, core } = it;
  const [a, b] = board.groups;
  it.held = (slot) => slot === b;
  // `b` has more faces and other examples by now, `a` is gone.
  core.now = overview({ groups: [{ size: 8, faces: ["b9", "b0", "b1"], examples: ["b9", "b1"] }, group("d")] });
  await board.ask();
  assert.equal(board.groups[0], a);
  assert.equal(board.groups[1], b);
  assert.deepEqual(names(board.groups), ["a0", "b0", "d0"]);
  assert.equal(b.draft.group.size, 5);
  // Let go: what was known meanwhile shows, without asking again.
  const { asks } = core;
  it.held = () => false;
  board.release();
  assert.equal(core.asks, asks);
  assert.deepEqual(names(board.groups), ["b9", "d0"]);
});

test("while a question is worked on, the groups above it stay", async () => {
  const it = await boardWith(overview({ groups: [group("a")], questions: [question("p"), question("q")] }));
  const { board, core } = it;
  it.held = (slot) => slot.key === board.questions[0]?.key;
  core.now = overview({ groups: [group("c"), group("d")], questions: [question("r")] });
  await board.ask();
  assert.deepEqual(names(board.groups), ["a0"]);
  assert.deepEqual(names(board.questions), ["p", "r"]);
});

test("new groups come to a question that is worked on once none is left", async () => {
  const it = await boardWith(overview({ questions: [question("p"), question("q")] }));
  const { board, core } = it;
  const [p] = board.questions;
  it.held = (slot) => slot === p;
  core.now = overview({ groups: [group("c")], more_groups: 2, questions: [question("r")] });
  await board.ask();
  assert.deepEqual(names(board.groups), ["c0"]);
  assert.equal(board.groupsLeft, 3);
  assert.equal(board.questions[0], p);
});

test("a question whose answer failed stays, but does not keep the groups", async () => {
  const { board, core } = await boardWith(overview({ groups: [group("a")], questions: [question("p")] }));
  const [p] = board.questions;
  await board.answer(p, named(() => Promise.reject({ code: "storage", message: "" })));
  core.now = overview({ groups: [group("c")] });
  await board.ask();
  assert.deepEqual(names(board.groups), ["c0"]);
  assert.equal(board.questions[0], p);
});

test("after an answer the next card moves up at once, with what was typed there", async () => {
  const it = await boardWith(overview({ groups: [group("a"), group("b"), group("c")] }));
  const { board, core, seen } = it;
  const [a, b] = board.groups;
  b.typed = "Om";
  it.held = (slot) => slot.typed !== "";
  const wait = later();
  const answering = board.answer(a, named(() => wait.promise));
  assert.equal(board.groups[0], b);
  // It may come back.
  assert.equal(board.isOver(a), false);
  // Not said before it is so.
  assert.deepEqual(seen.told, []);
  core.now = overview({ groups: [group("b", 7), group("c")] });
  wait.resolve();
  await answering;
  await settle();
  assert.deepEqual(seen.told, ["Emma"]);
  assert.equal(board.last.said, "Emma");
  assert.equal(board.groups[0], b);
  assert.equal(b.typed, "Om");
  assert.equal(board.groups.length, 2);
});

test("an overview asked for before an answer does not bring its card back", async () => {
  const { board, core } = await boardWith(overview({ groups: [group("a"), group("b")] }));
  core.wait = later();
  const old = core.wait;
  void board.ask();
  core.wait = null;
  core.now = overview({ groups: [group("b")] });
  const wait = later();
  const answering = board.answer(board.groups[0], named(() => wait.promise));
  old.resolve(overview({ groups: [group("a"), group("b")] }));
  await settle();
  assert.deepEqual(names(board.groups), ["b0"]);
  // Nor is it asked again before the answer is stored.
  const { asks } = core;
  await board.ask();
  assert.equal(core.asks, asks);
  wait.resolve();
  await answering;
  await settle();
  assert.equal(core.asks, asks + 1);
  assert.deepEqual(names(board.groups), ["b0"]);
});

test("a failed answer brings the card back to its place, with the reason", async () => {
  const { board, core, seen } = await boardWith(overview({ groups: [group("a"), group("b"), group("c")] }));
  const b = board.groups[1];
  b.typed = "Emma";
  await board.answer(b, named(() => Promise.reject({ code: "storage", message: "" })));
  assert.deepEqual(names(board.groups), ["a0", "b0", "c0"]);
  assert.equal(board.groups[1], b);
  assert.equal(b.typed, "Emma");
  assert.equal(b.problem, "storage");
  assert.deepEqual(seen.failed, [[b.key, "storage"]]);
  assert.equal(board.last, null);
  // The next overview does not take the reason away.
  core.now = overview({ groups: [group("d")] });
  await board.ask();
  assert.equal(board.groups[1], b);
});

test("a card whose faces are all gone does not stay", async () => {
  const { board, core } = await boardWith(overview({ groups: [group("a"), group("b")] }));
  core.now = overview({ groups: [group("b")] });
  await board.answer(board.groups[0], named(() => Promise.reject({ code: "not_found", message: "" })));
  await settle();
  assert.deepEqual(names(board.groups), ["b0"]);
});

test("the last answer is taken back as a whole, and its card is back", async () => {
  const { board, core, seen } = await boardWith(overview({ groups: [group("a"), group("b")] }));
  const [a] = board.groups;
  core.now = overview({ groups: [group("b")] });
  await board.answer(a, named());
  core.now = overview({ groups: [group("a"), group("b")] });
  await board.undo("zurück");
  await settle();
  assert.equal(core.takenBack, 1);
  assert.deepEqual(names(board.groups), ["a0", "b0"]);
  assert.equal(board.groups[0], a);
  assert.deepEqual(seen.back, [a.key]);
  assert.deepEqual(seen.told, ["Emma", "zurück"]);
  assert.equal(board.last, null);
  await board.undo("zurück");
  assert.equal(core.takenBack, 1);
  await board.answer(board.groups[0], named());
  await board.answer(board.groups[0], named());
  assert.equal(board.isOver(a), true);
});

test("an undo that fails can be tried again, but not if there is nothing to take back", async () => {
  const { board, core, seen } = await boardWith(overview({ groups: [group("a")] }));
  await board.answer(board.groups[0], named());
  core.takeBack = () => Promise.reject({ code: "storage", message: "" });
  await assert.rejects(board.undo("zurück"));
  assert.equal(board.last.said, "Emma");
  core.takeBack = () => Promise.reject({ code: "not_found", message: "" });
  await assert.rejects(board.undo("zurück"));
  assert.equal(board.last, null);
  assert.deepEqual(seen.told, ["Emma"]);
});

test("answers are stored in their order, one at a time: the core takes back the last one", async () => {
  const { board } = await boardWith(overview({ groups: [group("a"), group("b")] }));
  const [a, b] = board.groups;
  const wait = later();
  const begun = [];
  const first = board.answer(a, { run: () => (begun.push("a"), wait.promise), said: "eins" });
  const second = board.answer(b, { run: async () => void begun.push("b"), said: "zwei" });
  await settle();
  assert.deepEqual(begun, ["a"]);
  // One that fails does not hold up the next.
  wait.reject({ code: "storage", message: "" });
  await Promise.all([first, second]);
  assert.deepEqual(begun, ["a", "b"]);
  assert.equal(board.last.said, "zwei");
});

test("an answer that waits is not stored for another account", async () => {
  const { board } = await boardWith(overview({ groups: [group("a"), group("b")] }));
  const [a, b] = board.groups;
  const wait = later();
  let stored = 0;
  const first = board.answer(a, named(() => wait.promise));
  const second = board.answer(b, named(async () => void stored++));
  board.reset();
  // Those of the next account do not wait for it.
  await board.change(async () => void (stored += 10));
  wait.resolve();
  await Promise.all([first, second]);
  assert.equal(stored, 10);
});

test("another account: nothing of the last one stays, and late answers are dropped", async () => {
  const { board, core, seen } = await boardWith(overview({ groups: [group("a"), group("b")], ignored: 3 }));
  const wait = later();
  const failing = board.answer(board.groups[0], named(() => wait.promise));
  // It is under way when the account changes.
  await settle();
  core.wait = later();
  const old = core.wait;
  core.wait = null;
  core.now = overview({ persons: [OMA] });
  board.reset();
  assert.deepEqual([board.persons, board.groups, board.ignored, board.last], [[], [], 0, null]);
  await settle();
  wait.reject({ code: "storage", message: "" });
  old.resolve(overview({ groups: [group("a")] }));
  await failing;
  await settle();
  assert.deepEqual(board.persons, [OMA]);
  assert.deepEqual(board.groups, []);
  assert.deepEqual([seen.failed, seen.told], [[], []]);
});

test("out of sight nothing is asked, and what comes late is dropped", async () => {
  const { board, core } = await boardWith(overview({ groups: [group("a"), group("b")] }));
  core.wait = later();
  void board.ask();
  board.setActive(false);
  core.wait.resolve(overview());
  await settle();
  assert.equal(board.groups.length, 2);
  const { asks } = core;
  await board.answer(board.groups[0], named());
  await board.ask();
  assert.equal(core.asks, asks);
  core.wait = null;
  board.setActive(true);
  await settle();
  assert.equal(core.asks, asks + 1);
});

test("an answer that failed out of sight still brings its card back", async () => {
  const { board } = await boardWith(overview({ groups: [group("a")] }));
  const wait = later();
  const answering = board.answer(board.groups[0], named(() => wait.promise));
  board.setActive(false);
  wait.reject({ code: "storage", message: "" });
  await answering;
  assert.equal(board.groups[0].problem, "storage");
});

test("an overview that cannot be read leaves the cards and says why", async () => {
  const { board, core } = await boardWith(overview({ groups: [group("a")] }));
  core.wait = later();
  const asking = board.ask();
  core.wait.reject({ code: "library_broken", message: "" });
  await asking;
  assert.equal(board.failed, "library_broken");
  assert.equal(board.groups.length, 1);
  core.wait = null;
  await board.ask();
  assert.equal(board.failed, null);
});

test("a change of persons is shown by the next overview, and takes the undo away", async () => {
  const { board, core } = await boardWith(overview({ groups: [group("a")], questions: [question("p"), question("q", "oma")] }));
  await board.answer(board.groups[0], named());
  core.now = overview({ persons: [OMA], questions: [question("q", "oma")] });
  await board.change(async () => {});
  await settle();
  assert.equal(board.last, null);
  assert.deepEqual(board.persons, [OMA]);
  await assert.rejects(board.change(() => Promise.reject({ code: "person_name", message: "" })));
});

test("a face that was answered elsewhere takes its question along, also a held one", async () => {
  const it = await boardWith(overview({ questions: [question("p"), question("q", "oma")] }));
  const { board, seen } = it;
  it.held = () => true;
  const { changed } = seen;
  board.answered("p");
  assert.deepEqual(names(board.questions), ["q"]);
  assert.equal(seen.changed, changed + 1);
  // Of a face nobody asks about nothing changes.
  board.answered("p");
  assert.equal(seen.changed, changed + 1);
});

test("a face that was named elsewhere leaves the group it stands in, also a held one", async () => {
  const it = await boardWith(overview({ groups: [group("a"), group("b", 1)], questions: [question("p")] }));
  const { board, core } = it;
  const [slot, single] = board.groups;
  slot.typed = "Emma";
  for (const face of ["a0", "a1", "a2"]) slot.draft.see(face);
  slot.draft.toggle("a1");
  it.held = (one) => one === slot || one === single;
  // The next overview knows it already, but a held card does not follow.
  core.now = overview({ groups: [{ size: 3, faces: ["a2", "a3", "a4"], examples: ["a2", "a3", "a4"] }] });
  board.answered("a0");
  assert.deepEqual([slot.faces, slot.draft.shown(), slot.draft.group.size], [["a1", "a2", "a3", "a4"], ["a1", "a2"], 4]);
  // Whoever was taken out of it and named elsewhere is nobody's "Nein" either.
  board.answered("a1");
  assert.deepEqual([slot.draft.chosen(), slot.draft.others(), slot.draft.rest()], [["a2"], [], 2]);
  await board.ask();
  assert.equal(board.groups[0], slot);
  assert.deepEqual([slot.typed, slot.draft.chosen()], ["Emma", ["a2"]]);
  // Of the other one nothing is left.
  board.groups.push(single);
  board.answered("b0");
  assert.deepEqual(board.groups, [slot]);
});

test("a card that is on its way does not come back with a face that was named meanwhile", async () => {
  const { board, seen } = await boardWith(overview({ groups: [group("a")] }));
  const [slot] = board.groups;
  const stored = later();
  const answer = board.answer(slot, named(() => stored.promise));
  board.answered("a0");
  stored.reject({ code: "unknown", message: "" });
  await answer;
  assert.equal(seen.failed.length, 1);
  assert.deepEqual([board.groups[0], slot.faces[0]], [slot, "a1"]);
});

test("an answered question takes its face out of a held group", async () => {
  const it = await boardWith(overview({ groups: [group("a")], questions: [question("p")] }));
  const { board, core } = it;
  const [slot] = board.groups;
  it.held = (one) => one === slot;
  // Somebody was named meanwhile whom one of the group could be.
  core.now = overview({ questions: [question("a0"), question("p")] });
  await board.ask();
  assert.deepEqual([names(board.groups), names(board.questions)], [["a0"], ["a0", "p"]]);
  await board.answer(board.questions[0], named());
  assert.deepEqual(slot.draft.shown(), ["a1", "a2"]);
});

test("a question goes with its person, or asks about the one that person became", async () => {
  const it = await boardWith(overview({ questions: [question("p"), question("q", "oma")] }));
  const { board } = it;
  it.held = () => true;
  board.became("oma", "emma");
  assert.deepEqual(board.questions.map(({ question: { person } }) => person), ["emma", "emma"]);
  board.became("emma", null);
  assert.deepEqual(board.questions, []);
});

test("a person who was added can be taken back like an answer, and no card comes back for it", async () => {
  const { board, core, seen } = await boardWith(overview({ groups: [group("a")] }));
  await board.change(async () => {}, "added");
  assert.equal(board.last.said, "added");
  await board.undo("undone");
  assert.equal(core.takenBack, 1);
  assert.equal(board.last, null);
  assert.deepEqual(names(board.groups), ["a0"]);
  assert.deepEqual([seen.back, seen.told], [[], ["undone"]]);
});

test("an addition that failed, or that an answer followed, is not the last one", async () => {
  const { board } = await boardWith(overview({ groups: [group("a")] }));
  await assert.rejects(board.change(() => Promise.reject({ code: "storage" }), "added"));
  assert.equal(board.last, null);
  const adds = board.change(async () => {}, "added");
  await board.answer(board.groups[0], named());
  await adds;
  assert.equal(board.last.said, "Emma");
});

test("whoever wants to know who is named hears of everything that was stored", async () => {
  const { board, seen } = await boardWith(overview({ groups: [group("a"), group("b")] }));
  await board.answer(board.groups[0], named());
  assert.equal(seen.stored, 1);
  await board.undo("undone");
  await board.change(async () => {});
  assert.equal(seen.stored, 3);
  await board.answer(board.groups[0], named(() => Promise.reject({ code: "storage" })));
  assert.equal(seen.stored, 3);
});

test("what is stored for the last account is no news for this one", async () => {
  const { board, seen } = await boardWith(overview());
  const it = later();
  const change = board.change(() => it.promise, "added");
  await settle();
  board.reset();
  it.resolve();
  await change;
  assert.equal(seen.stored, 0);
  assert.equal(board.last, null);
});
