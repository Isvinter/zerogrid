import test from "node:test";
import assert from "node:assert/strict";

const { commandOf, frameBox, KnownPersons, levelsOf, namesOf, nextTo, pictureBox, saysOf, stateOf } = await import("../src/photo-people-logic.ts");

const emma = { id: "e", name: "Emma" };
const oma = { id: "o", name: "Oma" };
const face = (id, person, standing, more = {}) => ({ face: id, area: [0, 0, 0.1, 0.1], person, standing, ignored: false, said: standing === "confirmed", ...more });
const rounded = (box) => Object.fromEntries(Object.entries(box).map(([key, n]) => [key, Math.round(n * 1000) / 1000]));
const sizeOf = (width, height) => ({ width, height });

test("a wide photo has room above and below, a high one beside it", () => {
  assert.deepEqual(pictureBox(sizeOf(400, 400), sizeOf(2000, 1000)), { left: 0, top: 100, width: 400, height: 200 });
  assert.deepEqual(pictureBox(sizeOf(400, 400), sizeOf(1000, 2000)), { left: 100, top: 0, width: 200, height: 400 });
  // A small preview is drawn as large as the photo that takes its place.
  assert.deepEqual(pictureBox(sizeOf(400, 400), sizeOf(100, 50)), pictureBox(sizeOf(400, 400), sizeOf(4000, 2000)));
  assert.deepEqual(pictureBox(sizeOf(300, 200), sizeOf(3, 2)), { left: 0, top: 0, width: 300, height: 200 });
});

test("a frame sits on its face, whatever the room around the photo", () => {
  const above = pictureBox(sizeOf(400, 400), sizeOf(2000, 1000));
  assert.deepEqual(rounded(frameBox([0.5, 0.5, 0.25, 0.25], above)), { left: 200, top: 200, width: 100, height: 50 });
  const beside = pictureBox(sizeOf(400, 400), sizeOf(1000, 2000));
  assert.deepEqual(rounded(frameBox([0.5, 0.5, 0.25, 0.25], beside)), { left: 200, top: 200, width: 50, height: 100 });
});

test("a frame ends where the photo does", () => {
  const photo = { left: 10, top: 20, width: 400, height: 200 };
  assert.deepEqual(rounded(frameBox([0.9, 0.75, 0.2, 0.3], photo)), { left: 370, top: 170, width: 40, height: 50 });
  assert.deepEqual(rounded(frameBox([-0.05, -0.1, 0.25, 0.6], photo)), { left: 10, top: 20, width: 80, height: 100 });
});

test("a tiny face can still be hit, and its frame stays on the photo", () => {
  const photo = { left: 0, top: 0, width: 400, height: 400 };
  assert.deepEqual(rounded(frameBox([0.5, 0.5, 0.01, 0.01], photo)), { left: 191, top: 191, width: 22, height: 22 });
  assert.deepEqual(rounded(frameBox([0.99, 0, 0.01, 0.01], photo)), { left: 378, top: 0, width: 22, height: 22 });
});

test("the field stands beside the face, inside the window", () => {
  const [size, room] = [sizeOf(280, 150), sizeOf(1000, 700)];
  const at = (left, top, width = 80, height = 80) => nextTo({ left, top, width, height }, size, room, 100);
  assert.deepEqual(at(100, 200), { left: 188, top: 200 });
  // No room on the right.
  assert.deepEqual(at(800, 200), { left: 512, top: 200 });
  // So low that the names it suggests would not fit.
  assert.deepEqual(at(100, 650), { left: 188, top: 442 });
  // A face as wide as the window: below it, or above it.
  assert.deepEqual(at(20, 50, 960, 200), { left: 20, top: 258 });
  assert.deepEqual(at(20, 400, 960, 250), { left: 20, top: 242 });
  // It fills everything.
  assert.deepEqual(at(0, 0, 1000, 700), { left: 8, top: 8 });
  // A window that is too small for it keeps its beginning.
  assert.deepEqual(nextTo({ left: 50, top: 50, width: 20, height: 20 }, size, sizeOf(200, 100), 100), { left: 8, top: 8 });
});

test("the names on a photo are those Base is sure of, each once", () => {
  const faces = [
    face("1", oma, "sure"), face("2", emma, "confirmed"), face("3", emma, "sure"),
    face("4", { id: "p", name: "Opa" }, "unsure"), face("5", null, null), face("6", null, "confirmed", { ignored: true }),
  ];
  assert.deepEqual(namesOf(faces), ["Oma", "Emma"]);
  assert.deepEqual(namesOf([]), []);
});

test("what a face is", () => {
  assert.equal(stateOf(face("1", emma, "confirmed")), "named");
  assert.equal(stateOf(face("1", emma, "sure")), "named");
  assert.equal(stateOf(face("1", emma, "unsure")), "asked");
  assert.equal(stateOf(face("1", null, null)), "unknown");
  assert.equal(stateOf(face("1", null, "sure", { ignored: true })), "ignored");
});

test("what can be said of a face", () => {
  assert.deepEqual(saysOf(face("1", null, null)), ["ignore"]);
  assert.deepEqual(saysOf(face("1", emma, "sure")), ["no", "ignore"]);
  assert.deepEqual(saysOf(face("1", emma, "confirmed")), ["no", "ignore", "undo"]);
  assert.deepEqual(saysOf(face("1", emma, "unsure")), ["yes", "no", "ignore"]);
  // It is not Emma, the user said.
  assert.deepEqual(saysOf(face("1", null, null, { said: true })), ["ignore", "undo"]);
  assert.deepEqual(saysOf(face("1", null, "confirmed", { ignored: true })), ["undo"]);
  assert.deepEqual(saysOf(face("1", null, "sure", { ignored: true })), []);
});

test("each answer runs its command with the face and the person that were seen", async () => {
  const ran = [];
  const core = Object.fromEntries(["name", "ignore", "answer", "undo"].map((what) => [what, async (...with_) => void ran.push([what, ...with_])]));
  const same = (a, b) => a.toLowerCase() === b.toLowerCase();
  const run = (of, says, name) => commandOf(core, of, says, name, same)();
  await run(face("1", emma, "sure"), "no");
  await run(face("1", emma, "unsure"), "yes");
  await run(face("1", emma, "sure"), "ignore");
  await run(face("1", emma, "confirmed"), "undo");
  await run(face("1", emma, "confirmed"), "name", "Oma");
  await run(face("1", emma, "unsure"), "name", "Oma");
  await run(face("1", emma, "sure"), "name", "emma");
  await run(face("1", null, null), "name", "Oma");
  assert.deepEqual(ran, [
    ["answer", "1", "e", false], ["answer", "1", "e", true], ["ignore", ["1"], []], ["undo", "1"],
    ["name", ["1"], [], "Oma", "e"], ["name", ["1"], [], "Oma", "e"], ["name", ["1"], [], "emma", null], ["name", ["1"], [], "Oma", null],
  ]);
});

test("a small face can be hit in front of a large one", () => {
  const box = (width, height) => ({ left: 0, top: 0, width, height });
  assert.deepEqual(levelsOf([box(100, 100), box(20, 30), box(50, 50)]), [1, 3, 2]);
  assert.deepEqual(levelsOf([]), []);
});

test("another account is never offered the names of the last one", async () => {
  const waiting = [];
  const known = new KnownPersons(() => new Promise((resolve, reject) => waiting.push({ resolve, reject })));
  const first = known.read();
  waiting[0].resolve({ persons: [emma, oma] });
  await first;
  assert.deepEqual(known.persons, [emma, oma]);
  // It is asked once more as the account changes: the answer comes too late.
  const late = known.read();
  known.reset();
  assert.deepEqual(known.persons, []);
  waiting[1].resolve({ persons: [emma, oma] });
  await late;
  assert.deepEqual(known.persons, []);
  // Not even if the next account cannot be asked.
  const failing = known.read();
  waiting[2].reject({ code: "storage" });
  await failing;
  assert.deepEqual(known.persons, []);
});

test("the known names stay if asking again fails, and the newest answer counts", async () => {
  const waiting = [];
  const known = new KnownPersons(() => new Promise((resolve, reject) => waiting.push({ resolve, reject })));
  const [older, newer] = [known.read(), known.read()];
  waiting[1].resolve({ persons: [emma, oma] });
  await newer;
  waiting[0].resolve({ persons: [emma] });
  await older;
  assert.deepEqual(known.persons, [emma, oma]);
  const failing = known.read();
  waiting[2].reject({ code: "storage" });
  await failing;
  assert.deepEqual(known.persons, [emma, oma]);
});
