import test from "node:test";
import assert from "node:assert/strict";

const { BookMaps, PdfSaving } = await import("../src/book-work.ts");

/** A promise to be settled from outside. */
function later() {
  const it = {};
  it.promise = new Promise((resolve, reject) => Object.assign(it, { resolve, reject }));
  return it;
}
const settle = () => new Promise((resolve) => setTimeout(resolve, 5));
const place = { width: 250, height: 146 };
const map = (name) => ({ jpeg: new Uint8Array(1), credit: name });

/** Books with the names of their ways; `draw(way, signal)` draws one. */
function queue(books, draw, store = async () => undefined) {
  const seen = { stored: [], drawn: [], failed: [] };
  const maps = new BookMaps({
    open: async (book) => ({ map_place: place, maps: books[book].map((line, route) => ({ route, line })) }),
    draw: (line, given, signal) => (assert.equal(given, place), draw(line, signal)),
    store: async (book, route, map) => (await store(book, route), seen.stored.push([book, route, map?.credit ?? null])),
    drawn: (book) => seen.drawn.push(book),
    gone: (e) => e.code === "not_found",
    failed: (e) => seen.failed.push(e.message),
  });
  return { maps, seen };
}

test("one map is drawn after the other", async () => {
  let [now, most] = [0, 0];
  const { maps, seen } = queue({ a: ["a0", "a1"], b: ["b0"] }, async (line) => {
    most = Math.max(most, ++now);
    await settle();
    now--;
    return map(line);
  });
  maps.draw("a");
  maps.draw("b");
  // Asked for again while it waits: nothing is drawn twice.
  maps.draw("b");
  await maps.ready("b", 1000);
  assert.equal(most, 1);
  assert.deepEqual(seen.stored, [["a", 0, "a0"], ["a", 1, "a1"], ["b", 0, "b0"]]);
  assert.deepEqual(seen.drawn, ["a", "a", "b"]);
  assert.equal(maps.busy("b"), false);
});

test("a way outside the regions is stored as done, but shows nothing new", async () => {
  const { maps, seen } = queue({ a: ["a0"] }, async () => null);
  maps.draw("a");
  await maps.ready("a", 1000);
  assert.deepEqual(seen.stored, [["a", 0, null]]);
  assert.deepEqual(seen.drawn, []);
});

test("a map that fails stops neither the next one nor the next book, and is tried again", async () => {
  let broken = true;
  const { maps, seen } = queue({ a: ["a0", "a1"], b: ["b0"] }, async (line) => {
    if (line === "a0" && broken) throw new Error("no map");
    return map(line);
  });
  maps.draw("a");
  maps.draw("b");
  await maps.ready("b", 1000);
  assert.deepEqual(seen.stored, [["a", 1, "a1"], ["b", 0, "b0"]]);
  assert.deepEqual(seen.failed, ["no map"]);
  broken = false;
  maps.draw("a");
  await maps.ready("a", 1000);
  assert.deepEqual(seen.stored[2], ["a", 0, "a0"]);
});

test("a book deleted meanwhile ends quietly", async () => {
  const gone = async (book) => {
    if (book === "a") throw Object.assign(new Error("gone"), { code: "not_found" });
  };
  const { maps, seen } = queue({ a: ["a0", "a1"], b: ["b0"] }, async (line) => map(line), gone);
  maps.draw("a");
  maps.draw("b");
  await maps.ready("b", 1000);
  assert.deepEqual(seen.stored, [["b", 0, "b0"]]);
  assert.deepEqual(seen.failed, []);
});

test("after a stop nothing more is drawn or stored, and new work begins", async () => {
  const first = later();
  let aborted = false;
  const { maps, seen } = queue({ a: ["a0", "a1"], b: ["b0"], c: ["c0"] }, async (line, signal) => {
    if (line !== "a0") return map(line);
    signal.addEventListener("abort", () => (aborted = true));
    return first.promise;
  });
  maps.draw("a");
  maps.draw("b");
  await settle();
  maps.stop();
  assert.equal(aborted, true);
  assert.equal(maps.busy("a"), false);
  maps.draw("c");
  first.resolve(map("a0"));
  await maps.ready("c", 1000);
  assert.deepEqual(seen.stored, [["c", 0, "c0"]]);
  assert.deepEqual(seen.failed, []);
});

test("waiting for maps has an end, the drawing goes on", async () => {
  const first = later();
  const { maps, seen } = queue({ a: ["a0"] }, () => first.promise);
  maps.draw("a");
  await maps.ready("a", 10);
  assert.equal(maps.busy("a"), true);
  first.resolve(map("a0"));
  await maps.ready("a", 1000);
  assert.equal(seen.stored.length, 1);
});

/** Saving with every wait settled from outside. */
function saving() {
  const waits = { ask: later(), ready: later(), write: later() };
  const seen = { states: [], saved: [], failed: [], written: 0 };
  const pdf = new PdfSaving({
    ask: () => waits.ask.promise,
    drawing: () => true,
    ready: () => waits.ready.promise,
    write: () => (seen.written++, waits.write.promise),
    changed: (state) => seen.states.push(state),
    saved: (book, saved, print) => seen.saved.push([book.id, saved.pages, print]),
    failed: (e) => seen.failed.push(e.message),
  });
  return { pdf, waits, seen };
}
const book = { id: "a", title: "Am See" };

test("a PDF is saved step by step, one at a time", async () => {
  const { pdf, waits, seen } = saving();
  const done = pdf.save(book, true);
  await pdf.save(book, false);
  waits.ask.resolve("/x.pdf");
  waits.ready.resolve();
  waits.write.resolve({ pages: 8, coarse: [] });
  await done;
  assert.deepEqual(seen.states, ["asks", "draws", "writes", null]);
  assert.deepEqual(seen.saved, [["a", 8, true]]);
});

test("without a file nothing is written", async () => {
  const { pdf, waits, seen } = saving();
  const done = pdf.save(book, false);
  waits.ask.resolve(null);
  await done;
  assert.deepEqual([seen.states, seen.written], [["asks", null], 0]);
});

test("a text that failed meanwhile stops the PDF without an error", async () => {
  const { pdf, waits, seen } = saving();
  const done = pdf.save(book, false);
  waits.ask.resolve("/x.pdf");
  waits.ready.resolve();
  waits.write.resolve(null);
  await done;
  assert.deepEqual([seen.states, seen.saved, seen.failed], [["asks", "draws", "writes", null], [], []]);
});

test("an error is told, and the next try is free", async () => {
  const { pdf, waits, seen } = saving();
  const done = pdf.save(book, false);
  waits.ask.resolve("/x.pdf");
  waits.ready.resolve();
  waits.write.reject(new Error("full"));
  await done;
  assert.deepEqual(seen.failed, ["full"]);
  assert.equal(seen.states.at(-1), null);
});

for (const step of ["ask", "ready", "write"]) {
  for (const how of ["resolve", "reject"]) {
    test(`nothing is told or written after a stop: ${step}, ${how}`, async () => {
      const { pdf, waits, seen } = saving();
      const done = pdf.save(book, false);
      for (const before of ["ask", "ready", "write"].slice(0, ["ask", "ready", "write"].indexOf(step))) waits[before].resolve("/x.pdf");
      await settle();
      const { written } = seen;
      // Another book does not matter.
      pdf.stop("b");
      assert.notEqual(seen.states.at(-1), null);
      pdf.stop("a");
      assert.equal(seen.states.at(-1), null);
      const states = seen.states.length;
      waits[step][how](how === "reject" ? new Error("late") : step === "write" ? { pages: 8, coarse: [] } : "/x.pdf");
      await done;
      assert.deepEqual([seen.saved, seen.failed, seen.written, seen.states.length], [[], [], written, states]);
    });
  }
}
