import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const { DayList, LANDS, REGIONAL, countText, dateText, dayOf, daysOfMonth, draftOf, entryText, holidaysOf, kindText, sortedDays, speakWith } =
  await import("../src/calendar-days.ts");
const { de } = await import("../src/i18n/de.ts");

speakWith((key, values = {}) => de[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? "")), () => "de");

const birthday = (text, month, day, born = null) => ({ id: text, text, month, day, kind: { birthday: { born } } });
const yearly = (text, month, day) => ({ id: text, text, month, day, kind: "yearly" });
const once = (text, month, day, year) => ({ id: text, text, month, day, kind: { once: year } });

test("the holidays of a part of a Land are those of the core", () => {
  const core = readFileSync(new URL("../../../../crates/core-book/src/calendar/holidays.rs", import.meta.url), "utf8");
  const snake = (name) => name.replace(/(?<!^)([A-Z])/g, "_$1").toLowerCase();
  const names = core.slice(core.indexOf("fn german"), core.indexOf("fn regional"));
  const lands = Object.fromEntries([...names.matchAll(/Land::(\w+) => "([^"]+)"/g)].map(([, land, name]) => [snake(land), name]));
  assert.deepEqual(LANDS, lands);
  assert.equal(Object.keys(LANDS).length, 16);
  const parts = core.slice(core.indexOf("fn regional"), core.indexOf("pub struct Holidays"));
  const regional = {};
  for (const [, of, list] of parts.matchAll(/((?:Land::\w+(?: \| )?)+) => &\[([\s\S]*?)\],\n/g)) {
    const ticks = [...list.matchAll(/Regional::(\w+), (true|false)/g)].map(([, name, on]) => [snake(name), on === "true"]);
    for (const [, land] of of.matchAll(/Land::(\w+)/g)) regional[snake(land)] = ticks;
  }
  assert.deepEqual(REGIONAL, regional);
});

test("a Land comes with its ticks as Base has them, until somebody chose", () => {
  const none = new Map();
  assert.deepEqual(holidaysOf("bayern", none), { land: "bayern", regional: ["mariae_himmelfahrt"] });
  assert.deepEqual(holidaysOf("sachsen", none), { land: "sachsen", regional: [] });
  assert.deepEqual(holidaysOf("berlin", none), { land: "berlin", regional: [] });
  assert.deepEqual(holidaysOf(null, none), { land: null, regional: [] });
  const chosen = new Map([["mariae_himmelfahrt", false], ["friedensfest", true], ["fronleichnam", true]]);
  assert.deepEqual(holidaysOf("bayern", chosen), { land: "bayern", regional: ["friedensfest"] });
  assert.deepEqual(holidaysOf("thueringen", chosen), { land: "thueringen", regional: ["fronleichnam"] });
});

const draft = { text: "Emma", day: "12", month: "3", kind: "birthday", year: "" };

test("a birthday needs a name and a day that exists", () => {
  assert.deepEqual(dayOf(draft), { day: { text: "Emma", month: 3, day: 12, kind: { birthday: { born: null } } } });
  assert.deepEqual(dayOf({ ...draft, text: "  Oma   Anna " }).day.text, "Oma Anna");
  assert.deepEqual(dayOf({ ...draft, text: "  " }), { problem: "calendars.days.wrong.text", field: "text" });
  assert.deepEqual(dayOf({ ...draft, text: "x".repeat(81) }), { problem: "calendars.days.wrong.long", field: "text" });
  assert.deepEqual(dayOf({ ...draft, text: "🎂".repeat(80) }).problem, undefined);
  assert.deepEqual(dayOf({ ...draft, day: "" }), { problem: "calendars.days.wrong.no_day", field: "day" });
  assert.deepEqual(dayOf({ ...draft, month: "" }), { problem: "calendars.days.wrong.no_day", field: "month" });
  assert.deepEqual(dayOf({ ...draft, day: "31", month: "4" }), { problem: "calendars.days.wrong.date", field: "day" });
  assert.deepEqual(dayOf({ ...draft, day: "30", month: "2" }), { problem: "calendars.days.wrong.date", field: "day" });
  // There is one in every fourth year.
  assert.equal(dayOf({ ...draft, day: "29", month: "2" }).day.day, 29);
});

test("the year of birth may be missing, but not be wrong", () => {
  assert.deepEqual(dayOf({ ...draft, year: " 2025 " }).day.kind, { birthday: { born: 2025 } });
  for (const year of ["25", "1899", "2101", "abc", "-2020", "2020.5"]) {
    assert.deepEqual(dayOf({ ...draft, year }), { problem: "calendars.days.wrong.year", field: "year" });
  }
});

test("a day of one year needs its year, one of every year has none", () => {
  assert.deepEqual(dayOf({ ...draft, kind: "yearly", year: "2028" }).day.kind, "yearly");
  assert.deepEqual(dayOf({ ...draft, kind: "once", year: "2028" }).day.kind, { once: 2028 });
  assert.deepEqual(dayOf({ ...draft, kind: "once" }), { problem: "calendars.days.wrong.no_year", field: "year" });
});

test("a day can be changed: its fields come back as they were typed", () => {
  for (const day of [birthday("Emma", 3, 12, 2025), birthday("Oma", 2, 29), yearly("Fest", 6, 1), once("Umzug", 7, 9, 2028)]) {
    const { id, ...rest } = day;
    assert.deepEqual(dayOf(draftOf(day)), { day: rest });
  }
});

test("the list goes by the year, not by when something was added", () => {
  const days = [yearly("b", 12, 1), birthday("c", 3, 12), once("z", 3, 2, 2028), birthday("a", 3, 12)];
  assert.deepEqual(sortedDays(days).map(({ text }) => text), ["z", "a", "c", "b"]);
});

test("a day is told as it is", () => {
  assert.equal(dateText(birthday("Emma", 3, 12)), "12. März");
  assert.equal(kindText(birthday("Emma", 3, 12)), "Geburtstag");
  assert.equal(kindText(birthday("Emma", 3, 12, 2025)), "Geburtstag, geboren 2025");
  assert.equal(kindText(yearly("Fest", 3, 12)), "jedes Jahr");
  assert.equal(kindText(once("Umzug", 3, 12, 2028)), "nur 2028");
});

test("the entries are counted", () => {
  assert.equal(countText(0), "noch keine eingetragen");
  assert.equal(countText(1), "1 eingetragen");
  assert.equal(countText(6), "6 eingetragen");
});

test("an entry says what the sheet says", () => {
  assert.equal(entryText(birthday("Emma", 3, 12, 2025), 2028), "Emma wird 3");
  assert.equal(entryText(birthday("Emma", 3, 12, 2028), 2028), "Geburtstag Emma");
  assert.equal(entryText(birthday("Emma", 3, 12), 2028), "Geburtstag Emma");
  assert.equal(entryText(yearly("Hochzeitstag", 3, 12), 2028), "Hochzeitstag");
});

test("a sheet has the days of its month and year", () => {
  const days = [birthday("Opa", 2, 29, 1950), yearly("Fest", 2, 3), once("Umzug", 2, 5, 2028), once("alt", 2, 6, 2027), yearly("x", 3, 1)];
  const of = (month) => daysOfMonth(days, month).map(({ id, day, text }) => [id, day, text]);
  assert.deepEqual(of([2028, 2]), [["Fest", 3, "Fest"], ["Umzug", 5, "Umzug"], ["Opa", 29, "Opa wird 78"]]);
  assert.deepEqual(of([2027, 2]), [["Fest", 3, "Fest"], ["alt", 6, "alt"], ["Opa", 28, "Opa wird 77"]]);
  assert.deepEqual(of([2028, 4]), []);
});

// --- the list and what comes late ---------------------------------------------

function later() {
  const it = {};
  it.promise = new Promise((resolve, reject) => Object.assign(it, { resolve, reject }));
  return it;
}
const settle = () => new Promise((resolve) => setTimeout(resolve, 2));
const stored = (own, more = {}) => ({ own, holidays: null, period: { months: 12 }, sources: { tours: true, folders: null }, left_unread: false, ...more });

/** A list over a core that answers when the test wants. */
function list() {
  const seen = { sent: [], failed: [], changes: 0 };
  const reads = [];
  const writes = [];
  const days = new DayList({
    read: () => (reads.push(later()), reads.at(-1).promise),
    write: (preset) => (seen.sent.push(preset), writes.push(later()), writes.at(-1).promise),
    changed: () => seen.changes++,
    failed: (e) => seen.failed.push(e.code),
  });
  return { days, seen, reads, writes };
}
const texts = (days) => days.own?.map(({ text }) => text) ?? null;

test("the list is read, and only the newest answer counts", async () => {
  const { days, reads } = list();
  assert.equal(texts(days), null);
  void days.refresh();
  void days.refresh();
  reads[1].resolve(stored([yearly("new", 1, 1)]));
  await settle();
  reads[0].resolve(stored([yearly("old", 1, 1)]));
  await settle();
  assert.deepEqual(texts(days), ["new"]);
});

test("the list of one account is not shown to the next one", async () => {
  const { days, seen, reads, writes } = list();
  void days.refresh();
  days.reset();
  reads[0].resolve(stored([yearly("foreign", 1, 1)]));
  await settle();
  assert.equal(texts(days), null);
  // Nor what was stored for the last one, nor its error.
  void days.refresh();
  reads[1].resolve(stored([]));
  await settle();
  for (const settled of ["resolve", "reject"]) {
    const told = days.change((own) => [...own, yearly("mine", 1, 1)]);
    await settle();
    days.reset();
    void days.refresh();
    reads.at(-1).resolve(stored([]));
    await settle();
    writes.at(-1)[settled](settled === "resolve" ? stored([yearly("mine", 1, 1)]) : { code: "io" });
    assert.equal(await told, false);
    assert.deepEqual(texts(days), []);
  }
  assert.deepEqual(seen.failed, []);
});

test("what waits for another change is not stored for the next account", async () => {
  const { days, seen, reads, writes } = list();
  void days.refresh();
  reads[0].resolve(stored([]));
  await settle();
  const first = days.change((own) => [...own, yearly("a", 1, 1)]);
  const second = days.change((own) => [...own, yearly("b", 1, 1)]);
  await settle();
  days.reset();
  writes[0].resolve(stored([yearly("a", 1, 1)]));
  assert.deepEqual([await first, await second], [false, false]);
  assert.equal(seen.sent.length, 1);
});

test("quick changes all count, each on what was stored before", async () => {
  const { days, seen, reads, writes } = list();
  void days.refresh();
  reads[0].resolve(stored([], { holidays: { land: "bayern", regional: [] } }));
  await settle();
  void days.change((own) => [...own, yearly("a", 1, 1)]);
  void days.change((own) => [...own, yearly("b", 1, 1)]);
  await settle();
  writes[0].resolve(stored([{ ...yearly("a", 1, 1), id: "given" }]));
  await settle();
  assert.deepEqual(seen.sent[1].own.map(({ id }) => id), ["given", "b"]);
  // The rest of what is stored goes along, but not what is only told.
  assert.deepEqual(seen.sent[0], { own: [yearly("a", 1, 1)], holidays: { land: "bayern", regional: [] }, period: { months: 12 }, sources: { tours: true, folders: null } });
});

test("a change that is refused leaves the list as it is", async () => {
  const { days, seen, reads, writes } = list();
  void days.refresh();
  reads[0].resolve(stored([yearly("a", 1, 1)]));
  await settle();
  const told = days.change(() => []);
  await settle();
  writes[0].reject({ code: "day_text", message: "" });
  assert.equal(await told, false);
  assert.deepEqual(texts(days), ["a"]);
  assert.deepEqual(seen.failed, ["day_text"]);
});

test("a reading begun before a change does not bring the old list back", async () => {
  const { days, reads, writes } = list();
  void days.refresh();
  reads[0].resolve(stored([]));
  await settle();
  void days.refresh();
  void days.change((own) => [...own, yearly("a", 1, 1)]);
  await settle();
  writes[0].resolve(stored([yearly("a", 1, 1)]));
  await settle();
  reads[1].resolve(stored([]));
  await settle();
  assert.deepEqual(texts(days), ["a"]);
});

test("a list that cannot be read is told and never written over", async () => {
  const { days, seen, reads } = list();
  for (const code of ["days_damaged", "days_newer"]) {
    void days.refresh();
    reads.at(-1).reject({ code, message: "" });
    await settle();
    assert.equal(days.unread, code);
    assert.equal(texts(days), null);
    assert.equal(await days.change((own) => own), false);
    assert.equal(await days.remember({ holidays: null, period: "all", sources: { tours: true, folders: null } }), false);
  }
  assert.deepEqual([seen.sent, seen.failed], [[], []]);
  // Another error says nothing of the list.
  void days.refresh();
  reads.at(-1).reject({ code: "io", message: "" });
  await settle();
  assert.deepEqual(seen.failed, ["io"]);
});

test("that the list without an account stayed behind is told until it is read again", async () => {
  const { days, reads } = list();
  void days.refresh();
  reads[0].resolve(stored([], { left_unread: true }));
  await settle();
  assert.equal(days.leftUnread, true);
  days.reset();
  assert.equal(days.leftUnread, false);
});
