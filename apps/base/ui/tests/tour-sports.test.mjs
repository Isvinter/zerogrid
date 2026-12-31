import test from "node:test";
import assert from "node:assert/strict";

const { changedLines, changeSports, SportsForm, SportsTurn, speakWith, sportsTitle, tickedForSport } = await import("../src/tour-sports.ts");
const { ListForms } = await import("../src/list-forms.ts");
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
  assert.deepEqual(changedLines({ changed: ids(1), failed: 0 }, "other"), ["1 Tour hat jetzt keine Sportart"]);
  assert.deepEqual(changedLines({ changed: ids(4), failed: 0 }, "other"), ["4 Touren haben jetzt keine Sportart"]);
});

test("the title names one tour or many", () => {
  assert.equal(sportsTitle(5), "Sportart von 5 Touren");
  assert.equal(sportsTitle(1), "Sportart von 1 Tour");
  assert.equal(sportsTitle(0), "Erst Touren in der Liste anhaken");
});

/** A page whose core answers `store`; `seen.steps` has what happened, in its order. */
function page(more = {}) {
  const seen = { steps: [], told: [], failed: [] };
  const step = (name, answer) => async (...given) => (seen.steps.push([name, ...given]), answer(...given));
  const host = {
    save: step("save", more.save ?? (() => true)),
    store: step("store", more.store ?? ((ids) => ({ changed: ids, failed: 0 }))),
    read: (changed) => (more.steps ?? [more.read ?? (() => undefined)]).map((one) => () => step("read", one)(changed)),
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

test("a list that cannot be read does not keep the open tour from it", async () => {
  const open = [];
  const { host, seen } = page({ steps: [refuse("storage"), () => open.push("loaded")] });
  await changeSports(["a"], "bike", host);
  assert.deepEqual(open, ["loaded"]);
  assert.equal(seen.told.at(-1), "1 Tour ist jetzt Rad · Fehler storage");
  // Both fail: one error is enough.
  const both = page({ steps: [refuse("first"), refuse("second")] });
  await changeSports(["a"], "bike", both.host);
  assert.equal(both.seen.told.at(-1), "1 Tour ist jetzt Rad · Fehler first");
});

const settle = () => new Promise((resolve) => setTimeout(resolve, 2));
function later() {
  const it = {};
  it.promise = new Promise((resolve, reject) => Object.assign(it, { resolve, reject }));
  return it;
}

test("a change waits for the one before it, also if that fails", async () => {
  const busy = [];
  const turn = new SportsTurn(() => busy.push(turn.busy));
  const [first, second] = [later(), later()];
  const begun = [];
  const one = turn.run(() => (begun.push("one"), first.promise));
  assert.deepEqual(begun, ["one"], "at once if nothing runs");
  const two = turn.run(() => (begun.push("two"), second.promise));
  const three = turn.run(async () => void begun.push("three"));
  await settle();
  assert.deepEqual(begun, ["one"]);
  first.reject(new Error("no"));
  await assert.rejects(one);
  await settle();
  assert.deepEqual([begun, turn.busy], [["one", "two"], true]);
  second.resolve("done");
  assert.equal(await two, "done");
  await three;
  assert.deepEqual([begun, turn.busy], [["one", "two", "three"], false]);
  assert.deepEqual([busy[0], busy.at(-1)], [true, false]);
});

test("a change that waited does nothing if another account is open by then", async () => {
  let moved = false;
  const { host, seen } = page({ moved: () => moved });
  const turn = new SportsTurn(() => {});
  const before = later();
  const single = turn.run(() => before.promise);
  const many = turn.run(() => changeSports(["a"], "bike", host));
  moved = true;
  before.resolve();
  await single;
  assert.deepEqual(await many, nothing);
  assert.deepEqual(seen, { steps: [], told: [], failed: [] });
});

/** As much of an element as the form uses. */
class Fake {
  hidden = true;
  disabled = false;
  title = "";
  value = "";
  classes = new Set();
  heard = {};
  classList = { toggle: (name, on) => void (on ? this.classes.add(name) : this.classes.delete(name)) };
  addEventListener(type, run) {
    this.heard[type] = run;
  }
  replaceChildren() {}
  contains() {
    return false;
  }
  focus() {
    document.activeElement = this;
  }
  /** Whether the page let the event be. */
  send(type, event = {}) {
    let prevented = false;
    this.heard[type]?.({ target: this, preventDefault: () => (prevented = true), ...event });
    return !prevented;
  }
}

/** The form with the tours `ticked` of those in the list, beside the form of a flight. */
function formOf(ticked, change, list = [...ticked]) {
  const parts = {};
  const el = (id) => (parts[id] ??= new Fake());
  globalThis.document = { getElementById: el, activeElement: null, body: new Fake() };
  globalThis.Option = class {};
  // The focus is where the form put it.
  el("tour-sports").contains = () => true;
  const forms = new ListForms(el("track-import"));
  const form = new SportsForm(["bike", "hike"], {
    ticked: () => list.filter((id) => ticked.includes(id)),
    knows: (id) => list.includes(id),
    change,
    forms,
  });
  const flight = { main: el("flight-save"), opener: el("flight-add"), typed: false, saving: null, open: false };
  flight.busy = () => flight.saving;
  flight.giveWay = () => {
    if (flight.typed) return;
    flight.open = false;
    forms.closed(flight);
  };
  forms.add(flight);
  const primaries = () => ["track-import", "tour-sports-save", "flight-save"].filter((id) => el(id).classes.has("primary"));
  const pick = (sport) => {
    el("tour-sports-activity").value = sport;
    el("tour-sports-activity").send("change");
  };
  const openFlight = () => {
    flight.open = true;
    forms.opened(flight);
  };
  /** What the title says, and whether "Ändern" can be pressed. */
  const says = () => [el("tour-sports-title").textContent, !el("tour-sports-save").disabled];
  return { el, form, forms, flight, primaries, pick, openFlight, says };
}

test("the form gives all its tours to the core, and is locked until the answer", async () => {
  const [asked, answer] = [[], later()];
  const { el, form, pick } = formOf(["a", "gone"], (...given) => (asked.push(given), answer.promise));
  form.entry().run();
  assert.equal(el("tour-sports-save").disabled, true, "no sport yet");
  pick("bike");
  el("tour-sports").send("submit");
  el("tour-sports").send("submit");
  assert.deepEqual(asked, [[["a", "gone"], "bike"]]);
  assert.deepEqual(["activity", "cancel", "save"].map((id) => el(`tour-sports-${id}`).disabled), [true, true, true]);
  el("tour-sports").send("keydown", { key: "Escape" });
  assert.equal(el("tour-sports").hidden, false);
  // All of them are gone: that is told, and the form is done.
  answer.resolve({ changed: [], failed: 2 });
  await settle();
  assert.equal(el("tour-sports").hidden, true);
  assert.equal(document.activeElement, el("tour-list-more"));
});

test("the open form follows the ticks, and changes the tours ticked now", async () => {
  const [ticked, asked] = [["a", "b", "c"], []];
  const { el, form, pick, says } = formOf(ticked, async (...given) => (asked.push(given), { changed: given[0], failed: 0 }), ["a", "b", "c", "d"]);
  form.entry().run();
  assert.deepEqual(says(), ["Sportart von 3 Touren", false]);
  pick("bike");
  ticked.splice(0, 2);
  form.follow();
  assert.deepEqual(says(), ["Sportart von 1 Tour", true]);
  ticked.push("d");
  form.follow();
  assert.deepEqual(says(), ["Sportart von 2 Touren", true]);
  // Not told of this one: it looks once more before it sends.
  ticked.push("a");
  el("tour-sports").send("submit");
  await settle();
  assert.deepEqual(asked, [[["a", "c", "d"], "bike"]]);
  assert.equal(el("tour-sports").hidden, true);
});

test("tours the filter hides are not changed, those gone from the list are told of", async () => {
  // The host leaves hidden tours out of `ticked`; the list has them all the same.
  const [ticked, list, asked] = [["a", "hidden", "gone"], ["a", "hidden", "gone"], []];
  const { el, form, pick, says } = formOf(ticked, async (...given) => (asked.push(given), { changed: ["a"], failed: 1 }), list);
  form.entry().run();
  pick("bike");
  ticked.splice(1, 1);
  form.follow();
  assert.deepEqual(says(), ["Sportart von 2 Touren", true]);
  // Deleted elsewhere: its tick goes with it.
  ticked.pop();
  list.pop();
  form.follow();
  form.follow();
  assert.deepEqual(says(), ["Sportart von 2 Touren", true]);
  el("tour-sports").send("submit");
  await settle();
  assert.deepEqual(asked, [[["a", "gone"], "bike"]]);
});

test("without a tour left nothing can be changed, until one is ticked again", async () => {
  const [ticked, asked] = [["a"], []];
  const { el, form, pick, says } = formOf(ticked, async (...given) => (asked.push(given), { changed: given[0], failed: 0 }));
  form.entry().run();
  pick("bike");
  ticked.pop();
  form.follow();
  assert.deepEqual([says(), el("tour-sports").hidden], [["Erst Touren in der Liste anhaken", false], false]);
  el("tour-sports").send("submit");
  el("tour-sports").send("keydown", { key: "Enter", target: el("tour-sports-activity") });
  assert.deepEqual(asked, []);
  ticked.push("a");
  form.follow();
  assert.deepEqual(says(), ["Sportart von 1 Tour", true]);
  el("tour-sports").send("submit");
  await settle();
  assert.deepEqual(asked, [[["a"], "bike"]]);
});

test("ticks do not touch a change that runs; one that came to nothing follows them", async () => {
  const [ticked, answer] = [["a", "b"], later()];
  const { el, form, pick, says } = formOf(ticked, () => answer.promise);
  form.entry().run();
  pick("bike");
  el("tour-sports").send("submit");
  ticked.pop();
  form.follow();
  assert.deepEqual(says(), ["Sportart von 2 Touren", false]);
  answer.resolve({ changed: [], failed: 0 });
  await settle();
  assert.deepEqual([says(), el("tour-sports").hidden], [["Sportart von 1 Tour", true], false]);
});

test("a closed form does not follow the ticks", () => {
  const { form, el } = formOf(["a"], () => assert.fail("not asked for"));
  form.follow();
  assert.equal(el("tour-sports-title").textContent, undefined);
  form.entry().run();
  // Another account is open.
  form.reset();
  form.follow();
  assert.deepEqual([el("tour-sports").hidden, el("tour-sports-save").disabled], [true, true]);
});

test("a held key does not press what gets the focus", () => {
  const { el, form, pick } = formOf(["a"], () => assert.fail("not asked for"));
  form.entry().run();
  pick("bike");
  for (const key of ["Enter", " "]) {
    assert.equal(el("tour-list-more").send("keydown", { key, repeat: true }), false);
    assert.equal(el("tour-list-more").send("keydown", { key, repeat: false }), true);
    assert.equal(el("tour-sports").send("keydown", { key, repeat: true, target: el("tour-sports-activity") }), false);
  }
});

test("one form is open at a time, with the one main button", () => {
  const { el, form, flight, primaries, openFlight } = formOf(["a"], () => undefined);
  openFlight();
  assert.deepEqual(primaries(), ["flight-save"]);
  form.entry().run();
  assert.deepEqual([flight.open, primaries()], [false, ["tour-sports-save"]]);
  openFlight();
  assert.deepEqual([el("tour-sports").hidden, primaries()], [true, ["flight-save"]]);
  // What was typed stays in sight, but the form opened last has the main button.
  flight.typed = true;
  form.entry().run();
  assert.deepEqual([flight.open, primaries()], [true, ["tour-sports-save"]]);
  el("tour-sports-cancel").send("click");
  assert.deepEqual(primaries(), ["flight-save"]);
});

test("while one form is at work the other cannot be opened, and says why", async () => {
  const answer = later();
  const { el, form, forms, flight, pick, openFlight } = formOf(["a"], () => answer.promise);
  openFlight();
  flight.saving = "Ein Flug wird noch angelegt";
  const entry = form.entry();
  assert.equal(entry.disabled, "Ein Flug wird noch angelegt");
  entry.run();
  assert.equal(el("tour-sports").hidden, true);
  flight.saving = null;
  form.entry().run();
  pick("bike");
  el("tour-sports").send("submit");
  const add = el("flight-add");
  assert.deepEqual([add.disabled, add.title, forms.blocked(flight)], [true, ...Array(2).fill("Die Sportart wird noch geändert")]);
  answer.resolve({ changed: ["a"], failed: 0 });
  await settle();
  assert.deepEqual([add.disabled, add.title], [false, ""]);
});
