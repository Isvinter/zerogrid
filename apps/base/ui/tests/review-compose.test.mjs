import test from "node:test";
import assert from "node:assert/strict";

const { Composing } = await import("../src/review-compose.ts");

const settle = () => new Promise((resolve) => setTimeout(resolve, 2));

/** A form whose orders are answered from outside; `opening`: until the list stands. */
function form(opening) {
  const seen = { asked: [], busy: [], composed: [], failed: [], dropped: [] };
  const answers = [];
  const composing = new Composing({
    compose: (asked) => {
      seen.asked.push(asked);
      return new Promise((resolve, reject) => answers.push({ resolve, reject }));
    },
    changed: (busy) => seen.busy.push(busy),
    composed: (id) => {
      seen.composed.push(id);
      return opening;
    },
    failed: (e) => seen.failed.push(e.code),
    dropped: (e) => seen.dropped.push(e.code),
  });
  return { composing, seen, answers };
}

test("a list is put together once, whatever is pressed meanwhile", async () => {
  const { composing, seen, answers } = form();
  void composing.begin("2027");
  void composing.begin("2027");
  assert.equal(composing.busy, true);
  assert.deepEqual([seen.asked, seen.busy], [["2027"], [true]]);
  answers[0].resolve("r");
  await settle();
  assert.deepEqual([seen.composed, seen.busy, composing.busy], [["r"], [true, false], false]);
});

test("why there is none is told, and then it can be tried again", async () => {
  const { composing, seen, answers } = form();
  void composing.begin("2027");
  answers[0].reject({ code: "review_nothing" });
  await settle();
  assert.deepEqual([seen.failed, seen.composed, composing.busy], [["review_nothing"], [], false]);
  void composing.begin("2026");
  answers[1].resolve("r");
  await settle();
  assert.deepEqual(seen.composed, ["r"]);
});

test("who left the form or changed the account hears nothing of the answer", async () => {
  const { composing, seen, answers } = form();
  void composing.begin("2027");
  composing.stop();
  assert.deepEqual([composing.busy, seen.busy], [false, [true, false]]);
  answers[0].resolve("late");
  await settle();
  void composing.begin("2026");
  composing.stop();
  answers[1].reject({ code: "account_changed" });
  await settle();
  assert.deepEqual([seen.composed, seen.failed, seen.dropped], [[], [], ["account_changed"]]);
});

test("a late answer does not end the next order", async () => {
  const { composing, seen, answers } = form();
  void composing.begin("2026");
  composing.stop();
  void composing.begin("2027");
  answers[0].resolve("late");
  await settle();
  assert.deepEqual([composing.busy, seen.composed], [true, []]);
  answers[1].resolve("r");
  await settle();
  assert.deepEqual([composing.busy, seen.composed, seen.busy], [false, ["r"], [true, false, true, false]]);
});

test("the form waits until the list stands", async () => {
  let stands;
  const { composing, seen, answers } = form(new Promise((resolve) => (stands = resolve)));
  void composing.begin("2027");
  answers[0].resolve("r");
  await settle();
  // Another press would make a second draft.
  void composing.begin("2027");
  assert.deepEqual([composing.busy, seen.composed, seen.asked], [true, ["r"], ["2027"]]);
  stands();
  await settle();
  assert.deepEqual([composing.busy, seen.busy], [false, [true, false]]);
});

test("a list that stands after the form was left does not end the next order", async () => {
  let stands;
  const { composing, answers } = form(new Promise((resolve) => (stands = resolve)));
  void composing.begin("2026");
  answers[0].resolve("r");
  await settle();
  composing.stop();
  void composing.begin("2027");
  stands();
  await settle();
  assert.equal(composing.busy, true);
});

test("stopping twice is told once", () => {
  const { composing, seen } = form();
  composing.stop();
  assert.deepEqual(seen.busy, []);
});
