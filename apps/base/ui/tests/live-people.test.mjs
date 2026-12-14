import test from "node:test";
import assert from "node:assert/strict";

const { LivePeople } = await import("../src/live-people.ts");

const ben = { user: "b", name: "Ben", lat: 47.5, lon: 11.5, accuracy_m: 12, course_deg: null, at_ms: 0, until_ms: null };
const mia = { ...ben, user: "m", name: "Mia" };

/** `LivePeople` with a window and a core whose answers the test gives one by one. */
function setUp(t) {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const page = new EventTarget();
  page.visibilityState = "visible";
  globalThis.document = page;
  globalThis.window = globalThis;
  t.after(() => {
    delete globalThis.document;
    delete globalThis.window;
  });
  const asked = [];
  const watched = [];
  const shown = [];
  const errors = [];
  const people = new LivePeople({
    positions: () => new Promise((resolve, reject) => asked.push({ resolve, reject })),
    watch: async (on) => void watched.push(on),
    changed: (now) => shown.push(now.map((one) => one.name).join()),
    showError: (e) => errors.push(e),
  });
  const turn = (state) => {
    page.visibilityState = state;
    page.dispatchEvent(new Event("visibilitychange"));
  };
  return { people, asked, watched, shown, errors, turn };
}

/** Signed in with Ben seen. */
async function withBen(t) {
  const all = setUp(t);
  all.people.reset(true);
  const read = all.people.refresh();
  all.asked[0].resolve([ben]);
  await read;
  return all;
}

test("who is seen shows, and again every ten seconds", async (t) => {
  const { people, watched, shown } = await withBen(t);
  assert.deepEqual(watched, [true]);
  assert.deepEqual(shown, ["", "Ben"]);
  assert.equal(people.of("b"), ben);
  assert.equal(people.of("m"), null);
  t.mock.timers.tick(9_999);
  assert.equal(shown.length, 2);
  t.mock.timers.tick(1);
  t.mock.timers.tick(10_000);
  assert.deepEqual(shown, ["", "Ben", "Ben", "Ben"]);
});

test("nobody to see, no timer", (t) => {
  const { people, shown } = setUp(t);
  people.reset(true);
  t.mock.timers.tick(60_000);
  assert.deepEqual(shown, [""]);
});

test("a hidden window stops the watch and the timer; in sight again it reads anew", async (t) => {
  const { watched, shown, asked, turn } = await withBen(t);
  turn("hidden");
  assert.deepEqual(watched, [true, false]);
  const before = shown.length;
  t.mock.timers.tick(60_000);
  assert.equal(shown.length, before);
  assert.equal(asked.length, 1);
  turn("visible");
  assert.deepEqual(watched, [true, false, true]);
  assert.equal(asked.length, 2);
  // The age of the one still known is right at once.
  assert.deepEqual(shown.slice(before), ["Ben"]);
});

test("signed out in a window that comes into sight, nothing is asked", (t) => {
  const { people, watched, asked, turn } = setUp(t);
  people.reset(false);
  turn("hidden");
  turn("visible");
  assert.deepEqual(watched, [false, false, false]);
  assert.equal(asked.length, 0);
});

test("signing out clears at once, and a late answer shows nobody", async (t) => {
  const { people, asked, shown, watched } = await withBen(t);
  const late = people.refresh();
  people.reset(false);
  assert.equal(shown.at(-1), "");
  assert.equal(people.of("b"), null);
  asked[1].resolve([ben]);
  await late;
  t.mock.timers.tick(60_000);
  assert.equal(shown.at(-1), "");
  assert.equal(people.of("b"), null);
  assert.equal(watched.at(-1), false);
});

test("another account does not get the late answer or error of the last one", async (t) => {
  const { people, asked, shown, errors } = await withBen(t);
  const first = people.refresh();
  const second = people.refresh();
  people.reset(true);
  const own = people.refresh();
  asked[3].resolve([mia]);
  await own;
  asked[1].resolve([ben]);
  asked[2].reject(new Error("late"));
  await Promise.all([first, second]);
  assert.equal(shown.at(-1), "Mia");
  assert.deepEqual(errors, []);
});
