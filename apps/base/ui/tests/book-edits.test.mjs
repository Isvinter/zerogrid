import test from "node:test";
import assert from "node:assert/strict";

const { BookEdits, Rewrites } = await import("../src/book-edits.ts");

function later() {
  const it = {};
  it.promise = new Promise((resolve, reject) => Object.assign(it, { resolve, reject }));
  return it;
}
const settle = () => new Promise((resolve) => setTimeout(resolve, 5));
const title = (text) => ({ Title: text });

/** Edits whose answers come when the test says so. */
function queue(open = async (id) => ({ entry: { id }, state: "read" })) {
  const seen = { sent: [], shown: [], failed: [], books: [], done: [] };
  const unprinted = new Set();
  const answers = [];
  const edits = new BookEdits({
    edit: (book, edit) => (seen.sent.push([book, edit]), answers.push(later()), answers.at(-1).promise),
    open,
    changed: (book) => seen.shown.push(book.state),
    failed: (e, edit, book) => (seen.failed.push([e.code, edit]), seen.books.push(book)),
    done: (edit, book) => seen.done.push([book, edit]),
    printed: (book, edit) => !unprinted.has(edit.Title),
    has: (book, edit) => "Title" in edit && book.title === edit.Title,
    gone: (e) => e.code === "not_found",
  });
  const answer = async (i, state) => (answers[i].resolve({ entry: { id: seen.sent[i][0] }, state }), await settle());
  const refuse = async (i, code) => (answers[i].reject({ code, message: "" }), await settle());
  return { edits, seen, answer, refuse, unprinted };
}

test("one edit of a book goes after the other", async () => {
  const { edits, seen, answer } = queue();
  const first = edits.send("a", title("1"));
  edits.send("a", title("2"));
  edits.send("b", title("3"));
  await settle();
  assert.deepEqual(seen.sent, [["a", title("1")], ["b", title("3")]]);
  await answer(0, "one");
  assert.equal(await first, true);
  assert.deepEqual(seen.sent.at(-1), ["a", title("2")]);
  await answer(2, "two");
  assert.deepEqual(seen.shown, ["one", "two"]);
});
test("a book read while it is changed is the changed one", async () => {
  const order = [];
  const { edits, answer } = queue(async (id) => (order.push("read"), { entry: { id }, state: "read" }));
  edits.send("a", title("1"));
  const read = edits.read("a");
  await settle();
  assert.deepEqual(order, []);
  await answer(0, "one");
  assert.equal((await read).state, "read");
});
test("one that fails is told and does not stop the next", async () => {
  const { edits, seen, answer, refuse } = queue();
  const first = edits.send("a", title("1"));
  edits.send("a", title("2"));
  await settle();
  await refuse(0, "book_last_photo");
  assert.equal(await first, false);
  assert.deepEqual(seen.failed, [["book_last_photo", title("1")]]);
  await answer(1, "two");
  assert.deepEqual(seen.shown, ["two"]);
});
test("after a fault of the disk the book is read again", async () => {
  const { edits, seen, refuse } = queue();
  edits.send("a", title("1"));
  await settle();
  await refuse(0, "io");
  assert.deepEqual(seen.shown, ["read"]);
  assert.equal(seen.failed.length, 1);
});
test("nothing is told of a book that is gone", async () => {
  const { edits, seen, refuse } = queue();
  edits.write("a", "title", "1", title("1"));
  await settle();
  await refuse(0, "not_found");
  assert.deepEqual(seen.failed, []);
  assert.equal(await edits.flush(20), "saved");
});

test("a text not stored yet is known, also if that failed", async () => {
  const { edits, seen, answer, refuse } = queue();
  edits.write("a", "title", "Am See", title("Am See"));
  assert.equal(edits.draft("a", "title"), "Am See");
  await settle();
  await refuse(0, "book_too_long");
  assert.equal(edits.draft("a", "title"), "Am See");
  assert.equal(edits.newEdits(), 1);
  assert.equal(await edits.settled("a"), false);
  // Closing tries once more.
  const closing = edits.flush(1000);
  await settle();
  assert.equal(seen.sent.length, 2);
  await answer(1, "one");
  assert.equal(await closing, "saved");
  assert.equal(edits.draft("a", "title"), undefined);
  assert.equal(edits.newEdits(), 1);
});
test("the newer text of a place counts", async () => {
  const { edits, seen, answer } = queue();
  edits.write("a", "title", "1", title("1"));
  await settle();
  edits.write("a", "title", "2", title("2"));
  edits.write("a", "title", "3", title("3"));
  await settle();
  await answer(0, "one");
  // The second was replaced before it went.
  assert.deepEqual(seen.sent.map(([, edit]) => edit.Title), ["1", "3"]);
  assert.equal(edits.draft("a", "title"), "3");
  await answer(1, "three");
  assert.equal(edits.draft("a", "title"), undefined);
});
test("closing does not wait for ever, and tells what failed", async () => {
  const { edits, refuse } = queue();
  edits.write("a", "title", "1", title("1"));
  assert.equal(await edits.flush(10), "timeout");
  const closing = edits.flush(1000);
  await refuse(0, "io");
  assert.equal(await closing, "failed");
});
test("an answer for the last account is not shown", async () => {
  const { edits, seen, answer } = queue();
  edits.write("a", "title", "1", title("1"));
  await settle();
  edits.forget();
  await answer(0, "one");
  assert.deepEqual(seen.shown, []);
  assert.equal(edits.draft("a", "title"), undefined);
});

const take = (text) => ({ Take: { which: "Title", text } });
const titles = (seen) => seen.sent.map(([, edit]) => ("Take" in edit ? `take ${edit.Take.text}` : edit.Title));

test("a typed text goes only when the edit in its place is stored", async () => {
  const { edits, seen, answer, refuse } = queue();
  edits.write("a", "title", "Mine", title("Mine"));
  await settle();
  await refuse(0, "book_too_long");
  const taking = edits.send("a", take("New"), "title");
  assert.equal(edits.draft("a", "title"), "Mine");
  await settle();
  await answer(1, "taken");
  assert.equal(await taking, true);
  assert.equal(edits.draft("a", "title"), undefined);
  assert.equal(await edits.settled("a"), true);
  assert.deepEqual(titles(seen), ["Mine", "take New"]);
});
for (const [name, edit] of [["a proposal", take("New")], ["an undo", title(null)]]) {
  test(`a typed text outlives ${name} that fails`, async () => {
    const { edits, seen, refuse } = queue();
    edits.write("a", "title", "Mine", title("Mine"));
    await settle();
    await refuse(0, "book_too_long");
    const sent = edits.send("a", edit, "title");
    await settle();
    await refuse(1, "book_not_here");
    assert.equal(await sent, false);
    assert.equal(edits.draft("a", "title"), "Mine");
    assert.equal(await edits.settled("a"), false);
    assert.equal(seen.sent.length, 2);
    const closing = edits.flush(1000);
    await settle();
    await refuse(2, "io");
    assert.equal(await closing, "failed");
  });
}
test("a text that waits behind a slow edit is not sent if another one takes its place", async () => {
  const { edits, seen, answer } = queue();
  edits.send("a", title("slow"));
  edits.write("a", "title", "Mine", title("Mine"));
  edits.send("a", take("New"), "title");
  const closing = edits.flush(1000);
  await settle();
  await answer(0, "one");
  await answer(1, "two");
  assert.equal(await closing, "saved");
  assert.deepEqual(titles(seen), ["slow", "take New"]);
});
test("such a text is stored after all if the other one fails", async () => {
  const { edits, seen, answer, refuse } = queue();
  edits.send("a", title("slow"));
  edits.write("a", "title", "Mine", title("Mine"));
  edits.send("a", take("New"), "title");
  const settled = edits.settled("a");
  await settle();
  await answer(0, "one");
  await refuse(1, "book_not_here");
  assert.deepEqual(titles(seen), ["slow", "take New", "Mine"]);
  await answer(2, "three");
  assert.equal(await settled, true);
});
test("a text typed after a proposal was taken stays and is stored", async () => {
  const { edits, seen, answer } = queue();
  edits.write("a", "title", "Mine", title("Mine"));
  edits.send("a", take("New"), "title");
  edits.write("a", "title", "Newer", title("Newer"));
  await settle();
  await answer(0, "one");
  assert.equal(edits.draft("a", "title"), "Newer");
  await answer(1, "two");
  assert.deepEqual(titles(seen), ["take New", "Newer"]);
  assert.equal(edits.draft("a", "title"), undefined);
});

test("a text that failed is tried again before the PDF, those of other books are not", async () => {
  const { edits, seen, answer, refuse } = queue();
  edits.write("a", "title", "1", title("1"));
  edits.write("b", "title", "2", title("2"));
  await settle();
  await refuse(0, "io");
  await refuse(1, "io");
  const stored = edits.stored("a");
  await settle();
  assert.deepEqual(titles(seen), ["1", "2", "1"]);
  await answer(2, "one");
  assert.equal(await stored, true);
  assert.deepEqual(edits.unstored("a"), []);
  assert.deepEqual(edits.unstored("b"), [title("2")]);
});
test("a text is tried again once its field is left, but not while it is on its way", async () => {
  const { edits, seen, answer, refuse } = queue();
  edits.write("a", "title", "1", title("1"));
  edits.retry("a", "title");
  await settle();
  assert.equal(seen.sent.length, 1);
  await refuse(0, "io");
  edits.retry("a", "caption:x");
  edits.retry("a", "title");
  edits.retry("a", "title");
  await settle();
  assert.equal(seen.sent.length, 2);
  await answer(1, "one");
  assert.equal(edits.draft("a", "title"), undefined);
  assert.equal(edits.newEdits(), 1);
});
test("a fault that came after the text was stored is none", async () => {
  const { edits, seen, refuse } = queue(async (id) => ({ entry: { id }, state: "read", title: "1" }));
  edits.write("a", "title", "1", title("1"));
  await settle();
  await refuse(0, "io");
  assert.equal(edits.draft("a", "title"), undefined);
  assert.deepEqual(seen.failed, []);
  assert.deepEqual(seen.shown, ["read"]);
  assert.equal(await edits.settled("a"), true);
});
test("a book opened again that has the text is not told it once more", async () => {
  let there = null;
  const { edits, refuse } = queue(async (id) => ({ entry: { id }, state: "read", title: there }));
  edits.write("a", "title", "1", title("1"));
  await settle();
  await refuse(0, "io");
  assert.equal(edits.draft("a", "title"), "1");
  there = "1";
  await edits.read("a");
  assert.equal(edits.draft("a", "title"), undefined);
});
test("a failure names its book", async () => {
  const { edits, seen, refuse } = queue();
  edits.write("a", "title", "1", title("1"));
  edits.send("b", title("2"));
  await settle();
  await refuse(1, "book_too_long");
  await refuse(0, "book_too_long");
  assert.deepEqual(seen.books, ["b", "a"]);
});

test("a failed text whose place is gone does not hold up the PDF, but stays", async () => {
  const { edits, seen, refuse, unprinted } = queue();
  edits.write("a", "title", "long", title("long"));
  await settle();
  await refuse(0, "book_too_long");
  unprinted.add("long");
  assert.equal(await edits.stored("a"), true);
  // Not even tried: nobody could do anything about it now.
  assert.equal(seen.sent.length, 1);
  assert.deepEqual(edits.unstored("a"), []);
  assert.equal(edits.draft("a", "title"), "long");
  // Closing the window still tells of it.
  const closing = edits.flush(1000);
  await settle();
  await refuse(1, "book_too_long");
  assert.equal(await closing, "failed");
  // Its place is there again.
  unprinted.clear();
  const stored = edits.stored("a");
  await settle();
  await refuse(2, "book_too_long");
  assert.equal(await stored, false);
  assert.deepEqual(edits.unstored("a"), [title("long")]);
});
test("a text that is stored in the end is told", async () => {
  let there = null;
  const { edits, seen, answer, refuse } = queue(async (id) => ({ entry: { id }, state: "read", title: there }));
  edits.write("a", "title", "1", title("1"));
  await settle();
  await refuse(0, "io");
  assert.deepEqual(seen.done, []);
  edits.retry("a", "title");
  await settle();
  await answer(1, "one");
  assert.deepEqual(seen.done, [["a", title("1")]]);
  // Also if only reading the book shows it.
  edits.write("a", "title", "2", title("2"));
  await settle();
  await refuse(2, "io");
  there = "2";
  await edits.read("a");
  assert.deepEqual(seen.done.at(-1), ["a", title("2")]);
  edits.write("a", "title", "3", title("3"));
  there = "3";
  await settle();
  await refuse(3, "io");
  assert.deepEqual(seen.done.at(-1), ["a", title("3")]);
  assert.equal(seen.done.length, 3);
});

/** A model that answers when the test says so. */
function writing() {
  const answers = [];
  const seen = [];
  const rewrites = new Rewrites((book, which, wish) => (seen.push([book, which, wish]), answers.push(later()), answers.at(-1).promise), () => undefined);
  rewrites.open("a");
  return { rewrites, seen, answers };
}
test("a new text waits at its place", async () => {
  const { rewrites, answers } = writing();
  rewrites.ask("title", "Title", null);
  assert.equal(rewrites.at("title").state, "writes");
  assert.equal(rewrites.busy(), true);
  answers[0].resolve("Am See");
  await settle();
  assert.deepEqual(rewrites.at("title"), { state: "proposal", text: "Am See" });
  assert.deepEqual(rewrites.waiting(null), [{ which: "Title", ready: true }]);
  // It waits also after it was looked at.
  rewrites.looked("title");
  assert.equal(rewrites.waiting(null).length, 1);
  assert.deepEqual(rewrites.waiting("title"), []);
  rewrites.drop("title");
  assert.equal(rewrites.at("title"), undefined);
});
test("a wish goes with the text it is for", async () => {
  const { rewrites, seen, answers } = writing();
  rewrites.ask("title", "Title", "Kürzer");
  assert.deepEqual(seen, [["a", "Title", "Kürzer"]]);
  answers[0].resolve(null);
  await settle();
  rewrites.ask("day:0", { DayText: 0 }, null);
  assert.deepEqual(seen[1], ["a", { DayText: 0 }, null]);
});
test("one text is written at a time", () => {
  const { rewrites, seen } = writing();
  rewrites.ask("title", "Title", null);
  rewrites.ask("day:0", { DayText: 0 }, null);
  assert.equal(seen.length, 1);
});
test("no good text and a fault are told at the place", async () => {
  const { rewrites, answers } = writing();
  rewrites.ask("title", "Title", null);
  answers[0].resolve(null);
  await settle();
  assert.deepEqual(rewrites.at("title"), { state: "nothing" });
  rewrites.ask("title", "Title", null);
  answers[1].reject({ code: "model_gone" });
  await settle();
  assert.deepEqual(rewrites.at("title"), { state: "failed", error: { code: "model_gone" } });
});
test("that no text came is told elsewhere until it was looked at", async () => {
  for (const end of [(answer) => answer.resolve(null), (answer) => answer.reject({ code: "model_gone" })]) {
    const { rewrites, answers } = writing();
    rewrites.ask("title", "Title", null);
    rewrites.looked("title");
    assert.deepEqual(rewrites.waiting(null), []);
    end(answers[0]);
    await settle();
    assert.deepEqual(rewrites.waiting(null), [{ which: "Title", ready: false }]);
    assert.deepEqual(rewrites.waiting("title"), []);
    rewrites.looked("title");
    assert.deepEqual(rewrites.waiting(null), []);
    // Why stays at its place.
    assert.notEqual(rewrites.at("title"), undefined);
  }
});
test("a book that was left drops its new text, but the model is still at work", async () => {
  const { rewrites, answers } = writing();
  rewrites.ask("title", "Title", null);
  rewrites.open("b");
  assert.equal(rewrites.at("title"), undefined);
  assert.equal(rewrites.busy(), true);
  answers[0].resolve("Am See");
  await settle();
  assert.equal(rewrites.at("title"), undefined);
  assert.equal(rewrites.busy(), false);
});
test("the same book opened again keeps its new text", async () => {
  const { rewrites, answers } = writing();
  rewrites.ask("title", "Title", null);
  answers[0].resolve("Am See");
  await settle();
  rewrites.open("a");
  assert.equal(rewrites.at("title").text, "Am See");
});

// --- the chapters of a review, where the model can be stopped ------------------------------------

function chapters() {
  const [answers, stops] = [[], []];
  const rewrites = new Rewrites(() => (answers.push(later()), answers.at(-1).promise), () => undefined, () => (stops.push(later()), stops.at(-1).promise));
  rewrites.open("a");
  return { rewrites, answers, stops };
}

test("the model that is stopped is still at work until it says so", async () => {
  const { rewrites, answers, stops } = chapters();
  rewrites.ask("2", 2, null);
  void rewrites.stop("2");
  assert.deepEqual([stops.length, rewrites.at("2"), rewrites.busy()], [1, { state: "writes", stopping: true }, true]);
  // Once is enough, and it is only for the text that is written.
  void rewrites.stop("2");
  void rewrites.stop("1");
  stops[0].resolve();
  await settle();
  assert.deepEqual([stops.length, rewrites.busy()], [1, true]);
  // Nothing else can be asked for until then.
  rewrites.ask("1", 1, null);
  assert.equal(answers.length, 1);
  answers[0].reject({ code: "review_rewrite_stopped" });
  await settle();
  assert.deepEqual([rewrites.at("2"), rewrites.busy(), rewrites.waiting(null)], [{ state: "stopped" }, false, []]);
});

test("a text that comes although the model was stopped is not wanted", async () => {
  const { rewrites, answers } = chapters();
  rewrites.ask("2", 2, null);
  void rewrites.stop("2");
  answers[0].resolve("Zu spät.");
  await settle();
  assert.deepEqual(rewrites.at("2"), { state: "stopped" });
});

test("a model that could not be stopped writes on", async () => {
  const { rewrites, answers, stops } = chapters();
  rewrites.ask("2", 2, null);
  const stopped = rewrites.stop("2").catch((e) => e.code);
  stops[0].reject({ code: "io" });
  assert.equal(await stopped, "io");
  assert.deepEqual(rewrites.at("2"), { state: "writes" });
  answers[0].resolve("Neu.");
  await settle();
  assert.deepEqual(rewrites.at("2"), { state: "proposal", text: "Neu." });
});

test("for who left the review, or its account, the model is stopped and its text dropped", async () => {
  for (const next of ["b", null]) {
    const { rewrites, answers, stops } = chapters();
    rewrites.ask("2", 2, null);
    rewrites.open(next);
    assert.deepEqual([stops.length, rewrites.busy()], [1, true]);
    rewrites.open("a");
    answers[0].resolve("Neu.");
    await settle();
    assert.deepEqual([rewrites.at("2"), rewrites.busy(), rewrites.waiting(null)], [undefined, false, []]);
  }
});

test("who stops before the changes are stored, or leaves, asks nothing of the model", async () => {
  const ways = {
    stopped: (rewrites) => void rewrites.stop("2"),
    "another review": (rewrites) => rewrites.open("b"),
    "another account": (rewrites) => rewrites.open(null),
    "the same one again": (rewrites) => (rewrites.open(null), rewrites.open("a")),
  };
  for (const [way, leave] of Object.entries(ways)) {
    const [asked, stops, ready] = [[], [], later()];
    const rewrites = new Rewrites(async (...its) => (asked.push(its), "Neu."), () => undefined, async () => void stops.push(1), () => ready.promise);
    rewrites.open("a");
    rewrites.ask("2", 2, null);
    assert.deepEqual([rewrites.at("2"), rewrites.busy()], [{ state: "writes" }, true]);
    leave(rewrites);
    ready.resolve();
    await settle();
    // Nothing runs that could be stopped either.
    assert.deepEqual([asked, stops, rewrites.busy()], [[], [], false], way);
    assert.deepEqual(rewrites.at("2"), way === "stopped" ? { state: "stopped" } : undefined, way);
  }
});

test("once the changes are stored the model writes, and can be stopped", async () => {
  const [answers, stops, ready] = [[], [], later()];
  const rewrites = new Rewrites(() => (answers.push(later()), answers.at(-1).promise), () => undefined, async () => void stops.push(1), () => ready.promise);
  rewrites.open("a");
  rewrites.ask("2", 2, null);
  await settle();
  assert.equal(answers.length, 0);
  ready.resolve();
  await settle();
  void rewrites.stop("2");
  assert.deepEqual([answers.length, stops.length], [1, 1]);
  answers[0].reject({ code: "review_rewrite_stopped" });
  await settle();
  assert.deepEqual(rewrites.at("2"), { state: "stopped" });
});

test("the text of a chapter waits there while others are in sight", async () => {
  const { rewrites, answers } = chapters();
  rewrites.ask("2", 2, null);
  rewrites.looked("0");
  answers[0].resolve("Neu.");
  await settle();
  assert.deepEqual(rewrites.waiting("0"), [{ which: 2, ready: true }]);
  assert.deepEqual(rewrites.at("2"), { state: "proposal", text: "Neu." });
});
