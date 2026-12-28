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
  const seen = { sent: [], shown: [], failed: [] };
  const answers = [];
  const edits = new BookEdits({
    edit: (book, edit) => (seen.sent.push([book, edit]), answers.push(later()), answers.at(-1).promise),
    open,
    changed: (book) => seen.shown.push(book.state),
    failed: (e, edit) => seen.failed.push([e.code, edit]),
    gone: (e) => e.code === "not_found",
  });
  const answer = async (i, state) => (answers[i].resolve({ entry: { id: seen.sent[i][0] }, state }), await settle());
  const refuse = async (i, code) => (answers[i].reject({ code, message: "" }), await settle());
  return { edits, seen, answer, refuse };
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

/** A model that answers when the test says so. */
function writing() {
  const answers = [];
  const seen = [];
  const rewrites = new Rewrites((book, which) => (seen.push([book, which]), answers.push(later()), answers.at(-1).promise), () => undefined);
  rewrites.open("a");
  return { rewrites, seen, answers };
}
test("a new text waits at its place", async () => {
  const { rewrites, answers } = writing();
  rewrites.ask("title", "Title");
  assert.equal(rewrites.at("title").state, "writes");
  assert.equal(rewrites.busy(), true);
  answers[0].resolve("Am See");
  await settle();
  assert.deepEqual(rewrites.at("title"), { state: "proposal", text: "Am See" });
  assert.deepEqual(rewrites.waiting(null), ["Title"]);
  assert.deepEqual(rewrites.waiting("title"), []);
  rewrites.drop("title");
  assert.equal(rewrites.at("title"), undefined);
});
test("one text is written at a time", () => {
  const { rewrites, seen } = writing();
  rewrites.ask("title", "Title");
  rewrites.ask("day:0", { DayText: 0 });
  assert.equal(seen.length, 1);
});
test("no good text and a fault are told at the place", async () => {
  const { rewrites, answers } = writing();
  rewrites.ask("title", "Title");
  answers[0].resolve(null);
  await settle();
  assert.deepEqual(rewrites.at("title"), { state: "nothing" });
  rewrites.ask("title", "Title");
  answers[1].reject({ code: "model_gone" });
  await settle();
  assert.deepEqual(rewrites.at("title"), { state: "failed", error: { code: "model_gone" } });
  assert.deepEqual(rewrites.waiting(null), []);
});
test("a book that was left drops its new text, but the model is still at work", async () => {
  const { rewrites, answers } = writing();
  rewrites.ask("title", "Title");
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
  rewrites.ask("title", "Title");
  answers[0].resolve("Am See");
  await settle();
  rewrites.open("a");
  assert.equal(rewrites.at("title").text, "Am See");
});
