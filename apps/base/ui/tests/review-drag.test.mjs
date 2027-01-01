import test from "node:test";
import assert from "node:assert/strict";

const { DayDrag, EDGE, edgeStep } = await import("../src/review-drag.ts");

const DAY = "day a 2027-05-01";

/** A page of chapters "a", "b", "c", each 200 high, seen through a window of 300 from 100 on. */
function rig(refuses = []) {
  const seen = { scrolled: 0, drops: [], shown: [], frames: [] };
  const drag = new DayDrag({
    chapterAt: (_x, y) => ["a", "b", "c"][Math.floor((y - 100 + seen.scrolled) / 200)] ?? null,
    accepts: (key, chapter) => key.split(" ")[1] !== chapter && !refuses.includes(chapter),
    area: () => ({ top: 100, bottom: 400 }),
    scroll: (by) => (seen.scrolled = Math.max(0, Math.min(300, seen.scrolled + by))),
    show: (now) => seen.shown.push(now),
    drop: (key, chapter) => seen.drops.push([key, chapter]),
    frame: (run) => {
      seen.frames.push(run);
      return () => (seen.frames = seen.frames.filter((one) => one !== run));
    },
  });
  const frames = (n) => { for (let i = 0; i < n; i++) seen.frames.shift()?.(); };
  return { drag, seen, frames, to: () => seen.shown.at(-1)?.to };
}

test("a day is dropped into the chapter under the pointer", () => {
  const { drag, seen, to } = rig();
  drag.press(DAY, 10, 120);
  drag.move(12, 320);
  assert.equal(to(), "b");
  drag.release();
  assert.deepEqual(seen.drops, [[DAY, "b"]]);
  assert.equal(seen.shown.at(-1), null);
  assert.equal(seen.frames.length, 0);
});

test("a press without a move is no drag", () => {
  const { drag, seen } = rig();
  drag.press(DAY, 10, 298);
  drag.move(12, 300);
  assert.equal(drag.on, false);
  drag.release();
  assert.deepEqual([seen.drops, seen.shown], [[], []]);
});

test("dropped where it was, or beside the chapters, it changes nothing", () => {
  const { drag, seen, to } = rig();
  drag.press(DAY, 10, 120);
  drag.move(10, 320);
  drag.move(10, 150);
  assert.equal(to(), null);
  drag.release();
  drag.press(DAY, 10, 120);
  drag.move(10, 90 - 200);
  drag.release();
  assert.deepEqual(seen.drops, []);
});

test("a chapter that cannot take it is no target", () => {
  const { drag, seen, to } = rig(["b"]);
  drag.press(DAY, 10, 120);
  drag.move(10, 320);
  assert.equal(to(), null);
  drag.release();
  assert.deepEqual(seen.drops, []);
});

test("Escape ends it without a change, and does nothing without one", () => {
  const { drag, seen } = rig();
  assert.equal(drag.cancel(), false);
  drag.press(DAY, 10, 120);
  drag.move(10, 320);
  assert.equal(drag.cancel(), true);
  drag.move(10, 330);
  drag.release();
  assert.deepEqual(seen.drops, []);
  assert.equal(seen.shown.at(-1), null);
  assert.equal(seen.frames.length, 0);
});

test("near the edge the list goes on, and with it what is under the pointer", () => {
  const { drag, seen, frames, to } = rig();
  drag.press(DAY, 10, 120);
  drag.move(10, 395);
  assert.equal(to(), "b");
  frames(400);
  assert.equal(seen.scrolled, 300);
  assert.equal(to(), "c");
  // Away from the edge it stops.
  drag.move(10, 250);
  const { scrolled } = seen;
  frames(20);
  assert.equal(seen.scrolled, scrolled);
  drag.move(10, 101);
  frames(400);
  assert.equal(seen.scrolled, 0);
  drag.release();
  assert.equal(seen.frames.length, 0);
});

test("the closer to the edge the faster, and beyond it not faster still", () => {
  const area = { top: 100, bottom: 400 };
  assert.equal(edgeStep(250, area), 0);
  assert.equal(edgeStep(400 - EDGE, area), 0);
  assert.ok(edgeStep(399, area) > edgeStep(400 - EDGE / 2, area) && edgeStep(400 - EDGE / 2, area) > 0);
  assert.ok(edgeStep(101, area) < 0);
  assert.equal(edgeStep(900, area), edgeStep(400, area));
  // In a low window there is a middle where it rests.
  assert.equal(edgeStep(130, { top: 100, bottom: 160 }), 0);
});

test("a row that is gone while it is dragged ends it", () => {
  const { drag, seen } = rig();
  drag.press(DAY, 10, 120);
  drag.move(10, 320);
  drag.follow(() => true);
  assert.equal(drag.on, true);
  drag.follow(() => false);
  assert.equal(drag.on, false);
  drag.release();
  assert.deepEqual(seen.drops, []);
});
