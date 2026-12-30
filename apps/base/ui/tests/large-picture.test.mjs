import test from "node:test";
import assert from "node:assert/strict";

const { FULL_MS, LargePicture, Latest } = await import("../src/large-picture.ts");

const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

test("one picture is loaded at a time, and of those that wait only the newest", async () => {
  const [begun, ends] = [[], []];
  const load = (name) => () => (begun.push(name), new Promise((resolve, reject) => ends.push({ resolve, reject })));
  const latest = new Latest();
  for (const name of ["a", "b", "c"]) latest.want(load(name));
  assert.deepEqual(begun, ["a"]);
  ends[0].resolve();
  await pause(1);
  assert.deepEqual(begun, ["a", "c"]);
  latest.want(load("d"));
  ends[1].reject(new Error("no"));
  await pause(1);
  assert.deepEqual(begun, ["a", "c", "d"]);
  latest.want(load("e"));
  latest.drop();
  ends[2].resolve();
  await pause(1);
  assert.deepEqual(begun, ["a", "c", "d"]);
  latest.want(load("f"));
  assert.equal(begun.at(-1), "f");
});

/** A picture without a page: it is loaded when the test says so. */
class Picture extends EventTarget {
  src = "";
  end(told) {
    this.dispatchEvent(new Event(told));
  }
}

/** A large view with a clock of its own. */
function viewer(t) {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const made = [];
  const seen = [];
  const told = [];
  const view = new LargePicture({
    make: () => (made.push(new Picture()), made.at(-1)),
    put: (picture, full) => seen.push(`${picture.src}${full ? " full" : ""}`),
    smallFailed: () => told.push("small failed"),
    told: (state) => told.push(state),
  });
  const show = (name) => view.show({ small: `${name}?thumb`, full: name });
  const of = (src) => made.findLast((picture) => picture.src === src);
  /** What ends is heard by those that waited for it. */
  const end = async (src, how) => {
    of(src).end(how);
    await new Promise((resolve) => setImmediate(resolve));
  };
  const rest = () => t.mock.timers.tick(FULL_MS);
  const asked = () => made.map(({ src }) => src).filter((src) => !src.endsWith("?thumb"));
  return { view, seen, told, show, end, rest, asked };
}

test("the small picture is there at once, the full one in its place once it is loaded", async (t) => {
  const { view, seen, told, show, end, rest, asked } = viewer(t);
  show("a");
  assert.deepEqual(seen, ["a?thumb"]);
  assert.deepEqual(asked(), []);
  rest();
  assert.deepEqual(asked(), ["a"]);
  assert.deepEqual([seen.length, view.state], [1, "asked"]);
  await end("a", "load");
  assert.deepEqual(seen, ["a?thumb", "a full"]);
  assert.deepEqual([told, view.state], [["there"], "there"]);
});

test("photos leafed past are never loaded in full", async (t) => {
  const { seen, show, rest, asked } = viewer(t);
  for (const name of ["a", "b", "c"]) show(name);
  rest();
  assert.deepEqual(asked(), ["c"]);
  assert.deepEqual(seen, ["a?thumb", "b?thumb", "c?thumb"]);
});

test("a full picture that comes too late is dropped, and only the newest waits for its end", async (t) => {
  const { view, seen, told, show, end, rest, asked } = viewer(t);
  show("a");
  rest();
  show("b");
  rest();
  show("c");
  rest();
  assert.deepEqual(asked(), ["a"]);
  await end("a", "load");
  assert.deepEqual(asked(), ["a", "c"]);
  assert.deepEqual([told, view.state], [[], "asked"]);
  await end("c", "load");
  assert.equal(seen.at(-1), "c full");
  assert.ok(!seen.includes("a full"));
});

test("a full picture that fails is told, and can be tried again", async (t) => {
  const { view, seen, told, show, end, rest, asked } = viewer(t);
  view.again();
  show("a");
  view.again();
  rest();
  await end("a", "error");
  assert.deepEqual([told, view.state, seen.length], [["failed"], "failed", 1]);
  view.again();
  assert.deepEqual(asked(), ["a", "a"]);
  // Nothing of the try is seen until it is there.
  assert.equal(seen.length, 1);
  await end("a", "load");
  assert.deepEqual([told, seen.at(-1)], [["failed", "there"], "a full"]);
  view.again();
  assert.equal(asked().length, 2);
});

test("a closed view takes nothing more", async (t) => {
  const { view, seen, told, show, end, rest, asked } = viewer(t);
  show("a");
  view.drop();
  rest();
  assert.deepEqual(asked(), []);
  show("b");
  rest();
  view.drop();
  await end("b", "load");
  view.again();
  assert.deepEqual([seen, told, asked()], [["a?thumb", "b?thumb"], [], ["b"]]);
});

test("a small picture that fails matters only while the full one is not there", async (t) => {
  const { told, show, end, rest } = viewer(t);
  show("a");
  await end("a?thumb", "error");
  assert.deepEqual(told, ["small failed"]);
  show("b");
  await end("a?thumb", "error");
  rest();
  await end("b", "load");
  await end("b?thumb", "error");
  assert.deepEqual(told, ["small failed", "there"]);
});
