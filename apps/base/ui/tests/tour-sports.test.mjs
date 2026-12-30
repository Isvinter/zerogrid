import test from "node:test";
import assert from "node:assert/strict";

const { changedLines, changeSports, speakWith, sportsTitle, tickedForSport } = await import("../src/tour-sports.ts");
const { de } = await import("../src/i18n/de.ts");

speakWith((key, values = {}) => de[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? "")));

const tour = (id, activity = "hike") => ({ record: { id, activity }, activities: [activity], flight: null });
const ids = (n) => Array.from({ length: n }, (_, i) => `t${i}`);
const all = () => true;

test("only the ticked tours count, in the order of the list", () => {
  const items = [tour("a"), tour("b", "bike"), tour("c")];
  assert.deepEqual(tickedForSport(items, new Set(["c", "a"]), all), ["a", "c"]);
  assert.deepEqual(tickedForSport(items, new Set(), all), []);
  // A tick of a tour that is not in the list any more.
  assert.deepEqual(tickedForSport(items, new Set(["gone"]), all), []);
});

test("flights and hidden tours are left out", () => {
  const items = [tour("a"), tour("f", "flight"), tour("b", "bike")];
  const ticked = new Set(["a", "f", "b"]);
  assert.deepEqual(tickedForSport(items, ticked, all), ["a", "b"]);
  assert.deepEqual(tickedForSport(items, ticked, ({ record }) => record.activity !== "hike"), ["b"]);
  assert.deepEqual(tickedForSport(items, ticked, ({ record }) => record.activity === "flight"), []);
});

test("what became of the tours, one and many", () => {
  assert.deepEqual(changedLines({ changed: ids(5), failed: 0 }, "longboard"), ["5 Touren sind jetzt Longboard"]);
  assert.deepEqual(changedLines({ changed: ids(1), failed: 0 }, "longboard"), ["1 Tour ist jetzt Longboard"]);
  assert.deepEqual(changedLines({ changed: ids(3), failed: 2 }, "bike"), [
    "3 Touren sind jetzt Rad",
    "2 Touren ließen sich nicht ändern",
  ]);
  assert.deepEqual(changedLines({ changed: [], failed: 1 }, "bike"), ["1 Tour ließ sich nicht ändern"]);
  assert.deepEqual(changedLines({ changed: [], failed: 0 }, "bike"), []);
});

test("the title names one tour or many", () => {
  assert.equal(sportsTitle(5), "Sportart von 5 Touren");
  assert.equal(sportsTitle(1), "Sportart von 1 Tour");
});

/** A page whose core answers `store`; `seen.steps` has what happened, in its order. */
function page(more = {}) {
  const seen = { steps: [], told: [], failed: [] };
  const step = (name, answer) => async (...given) => (seen.steps.push([name, ...given]), answer(...given));
  const host = {
    save: step("save", more.save ?? (() => true)),
    store: step("store", more.store ?? ((ids) => ({ changed: ids, failed: 0 }))),
    read: step("read", more.read ?? (() => undefined)),
    moved: more.moved ?? (() => false),
    tell: (text) => seen.told.push(text),
    failed: (e) => seen.failed.push(e.code),
    describe: (e) => `Fehler ${e.code}`,
  };
  return { host, seen };
}
const nothing = { changed: [], failed: 0 };
const refuse = (code) => () => Promise.reject({ code, message: "" });

test("a change saves first, then stores, reads and tells", async () => {
  const { host, seen } = page({ store: () => ({ changed: ["a", "b"], failed: 1 }) });
  assert.deepEqual(await changeSports(["a", "b", "c"], "longboard", host), { changed: ["a", "b"], failed: 1 });
  assert.deepEqual(seen.steps, [["save"], ["store", ["a", "b", "c"], "longboard"], ["read", ["a", "b"]]]);
  assert.deepEqual(seen.told, ["", "2 Touren sind jetzt Longboard · 1 Tour ließ sich nicht ändern"]);
});

test("nothing is stored if something typed cannot be saved, or without tours", async () => {
  const { host, seen } = page({ save: () => false });
  assert.deepEqual(await changeSports(["a"], "bike", host), nothing);
  assert.deepEqual(await changeSports([], "bike", host), nothing);
  assert.deepEqual(seen, { steps: [["save"]], told: [""], failed: [] });
});

test("an error is told, but not that another account is open", async () => {
  const broken = page({ store: refuse("storage") });
  assert.deepEqual(await changeSports(["a"], "bike", broken.host), nothing);
  assert.deepEqual(broken.seen.failed, ["storage"]);
  for (const code of ["account_changed", "not_signed_in"]) {
    const { host, seen } = page({ store: refuse(code) });
    assert.deepEqual(await changeSports(["a"], "bike", host), nothing);
    assert.deepEqual([seen.failed, seen.told], [[], [""]]);
  }
});

test("nothing is said once the page shows another account", async () => {
  for (const during of ["save", "store", "read"]) {
    for (const fails of [false, true]) {
      let moved = false;
      const answers = { save: true, store: { changed: ["a"], failed: 0 }, read: undefined };
      const leave = () => ((moved = true), fails ? refuse("storage")() : answers[during]);
      const { host, seen } = page({ [during]: leave, moved: () => moved });
      assert.deepEqual(await changeSports(["a"], "bike", host), nothing);
      assert.equal(seen.steps.at(-1)[0], during, "the last step");
      assert.deepEqual([seen.failed, seen.told], [[], [""]], during);
    }
  }
});

test("tours are changed even if they cannot be read again", async () => {
  const { host, seen } = page({ read: refuse("storage") });
  assert.deepEqual(await changeSports(["a"], "bike", host), { changed: ["a"], failed: 0 });
  assert.equal(seen.told.at(-1), "1 Tour ist jetzt Rad · Fehler storage");
});
