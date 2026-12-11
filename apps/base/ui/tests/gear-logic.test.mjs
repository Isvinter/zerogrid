import test from "node:test";
import assert from "node:assert/strict";

const { weight, parseGrams, parseWhole, byCategory, conditionParts, missingShown } = await import("../src/gear-logic.ts");

test("parseGrams reads digits with blanks at the edge only", () => {
  assert.equal(parseGrams(""), null);
  assert.equal(parseGrams("  "), null);
  assert.equal(parseGrams(" 310 "), 310);
  assert.equal(parseGrams("0"), 0);
  for (const bad of ["1,2", "1.2", "1,2 kg", "-5", "12g", "1e3", "1 2"]) {
    assert.equal(parseGrams(bad), "invalid", bad);
  }
});

test("parseWhole follows the same rule as parseGrams", () => {
  assert.equal(parseWhole(""), null);
  assert.equal(parseWhole("  "), null);
  assert.equal(parseWhole(" 2000 "), 2000);
  assert.equal(parseWhole("0"), 0);
  for (const bad of ["1,2", "1.2", "-5", "12m", "1e3"]) {
    assert.equal(parseWhole(bad), "invalid", bad);
  }
});

test("more than nine digits read as invalid, not as an unsafe number", () => {
  assert.equal(parseGrams("123456789"), 123456789);
  assert.equal(parseWhole("123456789"), 123456789);
  for (const long of ["1234567890", "9".repeat(400)]) {
    assert.equal(parseGrams(long), "invalid", long);
    assert.equal(parseWhole(long), "invalid", long);
  }
});

test("byCategory groups in category order and leaves empty ones out", () => {
  const gear = [
    { n: 1, category: "tech" },
    { n: 2, category: "clothing" },
    { n: 3, category: "tech" },
    { n: 4, category: "other" },
  ];
  const groups = byCategory(gear);
  assert.deepEqual(
    groups.map((g) => g.category),
    ["clothing", "tech", "other"],
  );
  assert.deepEqual(
    groups[1].gear.map((g) => g.n),
    [1, 3],
  );
  assert.deepEqual(byCategory([]), []);
});

test("conditionParts", () => {
  const none = { sports: [], duration: "any", min_ele_m: null, manual_only: false };
  assert.deepEqual(conditionParts(none), [{ key: "gear.condition.always" }]);
  assert.deepEqual(conditionParts({ ...none, sports: ["mtb"], manual_only: true }), [{ key: "gear.condition.manual" }]);
  assert.deepEqual(conditionParts({ sports: ["mtb"], duration: "tent", min_ele_m: 2000, manual_only: false }), [
    { key: "gear.sport.mtb" },
    { key: "gear.condition.tent" },
    { key: "gear.condition.elevation", value: "2000" },
  ]);
  assert.deepEqual(conditionParts({ ...none, sports: ["hike", "road_bike"], duration: "multi_day" }), [
    { key: "gear.sport.road_bike" },
    { key: "gear.sport.hike" },
    { key: "gear.condition.multi_day" },
  ]);
});

test("missingShown", () => {
  assert.deepEqual(missingShown(["a", "b", "c", "d", "e"], 3), { names: ["a", "b", "c"], more: 2 });
  assert.deepEqual(missingShown(["a", "b"], 3), { names: ["a", "b"], more: 0 });
});

test("weight", () => {
  assert.equal(weight(0), "0 g");
  assert.equal(weight(310), "310 g");
  assert.equal(weight(999), "999 g");
  assert.equal(weight(1000), "1,0 kg");
  assert.equal(weight(7449), "7,4 kg");
  assert.equal(weight(7450), "7,5 kg");
});

test("packErrorKey names the six input errors of the core and nothing else", async () => {
  const { packErrorKey } = await import("../src/gear-logic.ts");
  for (const code of ["pack_name_empty", "pack_name_long", "pack_weight", "pack_count", "pack_elevation", "pack_too_many"]) {
    assert.equal(packErrorKey({ code, message: "x" }), `error.${code}`);
  }
  for (const other of [{ code: "storage", message: "x" }, { code: "pack_other", message: "x" }, new Error("pack_weight"), "pack_weight", null]) {
    assert.equal(packErrorKey(other), null);
  }
});

test("Steps runs one after another and shows only the answer of the last one asked", async () => {
  const { Steps } = await import("../src/gear-logic.ts");
  const shown = [];
  const failed = [];
  const steps = new Steps(
    (value) => shown.push(value),
    (e) => failed.push(e),
  );
  const log = [];
  let releaseFirst;
  const first = steps.run(async () => {
    log.push("first start");
    await new Promise((resolve) => (releaseFirst = resolve));
    log.push("first end");
    return "first";
  });
  const second = steps.run(async () => {
    log.push("second start");
    return "second";
  });
  await new Promise((resolve) => setTimeout(resolve, 10));
  assert.deepEqual(log, ["first start"], "the second waits for the first");
  releaseFirst();
  await Promise.all([first, second]);
  assert.deepEqual(log, ["first start", "first end", "second start"]);
  assert.deepEqual(shown, ["second"]);
  assert.deepEqual(failed, []);
});

test("Steps: a failing step calls fail and does not hold up the next ones", async () => {
  const { Steps } = await import("../src/gear-logic.ts");
  const shown = [];
  const failed = [];
  const steps = new Steps(
    (value) => shown.push(value),
    (e) => failed.push(e),
  );
  const boom = new Error("boom");
  const first = steps.run(async () => {
    throw boom;
  });
  const second = steps.run(async () => "after");
  await Promise.all([first, second]);
  assert.deepEqual(failed, [boom]);
  assert.deepEqual(shown, ["after"]);
  // Alone, a step's answer is shown.
  await steps.run(async () => "alone");
  assert.deepEqual(shown, ["after", "alone"]);
});

test("Steps: a step that succeeds and is followed by a failing one shows nothing", async () => {
  // The first answer is dropped (a later step was asked) and the later one fails:
  // nothing is shown, so the page must read the list again after a failed write.
  const { Steps } = await import("../src/gear-logic.ts");
  const shown = [];
  const failed = [];
  const steps = new Steps(
    (value) => shown.push(value),
    (e) => failed.push(e),
  );
  const boom = new Error("storage");
  const first = steps.run(async () => "first ticked");
  const second = steps.run(async () => {
    throw boom;
  });
  await Promise.all([first, second]);
  assert.deepEqual(shown, []);
  assert.deepEqual(failed, [boom]);
  // The read the page queues in `fail` is the last one asked, and its answer is shown.
  await steps.run(async () => "read again");
  assert.deepEqual(shown, ["read again"]);
});

test("Steps: a throwing show or fail does not stop the steps after it", async () => {
  const { Steps } = await import("../src/gear-logic.ts");
  const shown = [];
  let failCalls = 0;
  const steps = new Steps(
    (value) => {
      if (value === "bad") throw new Error("show broke");
      shown.push(value);
    },
    () => {
      failCalls++;
      throw new Error("fail broke");
    },
  );
  await steps.run(async () => "bad");
  await steps.run(async () => {
    throw new Error("step");
  });
  await steps.run(async () => "after");
  assert.deepEqual(shown, ["after"]);
  // The throwing show went to fail (which threw), then the failing step.
  assert.equal(failCalls, 2);
});

test("stepFailure: what the packing list does after a failed step", async () => {
  const { stepFailure } = await import("../src/gear-logic.ts");
  // A read that finds no route: the route is gone.
  assert.equal(stepFailure("not_found", false, false), "leave");
  // A write that finds no route or no gear: read again, no message; a gone route then leaves.
  assert.equal(stepFailure("not_found", true, false), "reread");
  assert.equal(stepFailure("pack_list_unreadable", false, false), "unreadable");
  assert.equal(stepFailure("pack_list_unreadable", true, false), "unreadable");
  // An error the caller shows at its field: read again, no message.
  assert.equal(stepFailure("pack_count", true, true), "reread");
  // Any other error: the message line; after a write also one read.
  assert.equal(stepFailure("pack_count", true, false), "message_reread");
  assert.equal(stepFailure(null, true, false), "message_reread");
  assert.equal(stepFailure("io", false, false), "message");
  assert.equal(stepFailure(null, false, false), "message");
});
