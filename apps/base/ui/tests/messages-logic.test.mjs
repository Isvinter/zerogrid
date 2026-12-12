import test from "node:test";
import assert from "node:assert/strict";

const { dayLabel, groupByDay, preview, badge, canSend, pickable, toNotify } = await import("../src/messages-logic.ts");

const words = { today: "Heute", yesterday: "Gestern", you: "Du: ", locale: "de" };
const at = (y, m, d, h = 12, min = 0) => new Date(y, m - 1, d, h, min).getTime();

test("dayLabel says today and yesterday by calendar day, across midnight", () => {
  const now = at(2026, 12, 12, 0, 5);
  assert.equal(dayLabel(at(2026, 12, 12, 0, 0), now, words), "Heute");
  assert.equal(dayLabel(at(2026, 12, 11, 23, 59), now, words), "Gestern");
  assert.equal(dayLabel(at(2026, 12, 11, 0, 0), now, words), "Gestern");
  const other = dayLabel(at(2026, 12, 10, 23, 59), now, words);
  assert.notEqual(other, "Gestern");
  assert.notEqual(other, "Heute");
  assert.match(other, /2026/);
});

test("dayLabel knows yesterday over the turn of the year", () => {
  const now = at(2027, 1, 1, 10);
  assert.equal(dayLabel(at(2026, 12, 31, 23, 0), now, words), "Gestern");
  assert.notEqual(dayLabel(at(2026, 12, 30, 23, 0), now, words), "Gestern");
  assert.equal(dayLabel(at(2027, 1, 1, 0, 0), now, words), "Heute");
});

const msg = (id, ms) => ({ id, from_me: true, text: id, sent_at_ms: ms, state: { kind: "sent" } });

test("groupByDay groups three days and keeps the order of the input", () => {
  const now = at(2026, 12, 12, 9);
  const list = [
    msg("a", at(2026, 12, 10, 8)),
    msg("b", at(2026, 12, 10, 20)),
    msg("c", at(2026, 12, 11, 7)),
    msg("d", at(2026, 12, 12, 1)),
    msg("e", at(2026, 12, 12, 2)),
  ];
  const groups = groupByDay(list, now, words);
  assert.equal(groups.length, 3);
  assert.deepEqual(groups.map((g) => g.messages.map((m) => m.id)), [["a", "b"], ["c"], ["d", "e"]]);
  assert.equal(groups[1].label, "Gestern");
  assert.equal(groups[2].label, "Heute");
  assert.equal(groupByDay([], now, words).length, 0);
});

const chat = (last_text, last_from_me = false) => ({
  peer: "p", name: "Kim", last_text, last_at_ms: 0, last_from_me, unread: 0,
});

test("preview takes the first line and marks one's own", () => {
  assert.equal(preview(chat("Hallo\nzweite Zeile"), words), "Hallo");
  assert.equal(preview(chat("Hallo\r\nzweite"), words), "Hallo");
  assert.equal(preview(chat("Hallo", true), words), "Du: Hallo");
});

test("preview cuts at 60 characters", () => {
  assert.equal(preview(chat("a".repeat(60)), words), "a".repeat(60));
  assert.equal(preview(chat("a".repeat(61)), words), "a".repeat(60) + "…");
  assert.equal(preview(chat("a".repeat(61), true), words), "Du: " + "a".repeat(60) + "…");
});

test("preview never cuts an emoji in half", () => {
  const exact = "😀".repeat(60);
  assert.equal(preview(chat(exact), words), exact);
  assert.equal(preview(chat("😀".repeat(61)), words), exact + "…");
  const edge = "a".repeat(59) + "😀" + "b";
  assert.equal(preview(chat(edge), words), "a".repeat(59) + "😀…");
});

test("badge shows nothing, the number, or 99+", () => {
  assert.equal(badge(0), "");
  assert.equal(badge(1), "1");
  assert.equal(badge(99), "99");
  assert.equal(badge(100), "99+");
});

test("canSend counts Unicode scalars of the trimmed text", () => {
  assert.equal(canSend(""), false);
  assert.equal(canSend("   \n\t "), false);
  assert.equal(canSend(" a "), true);
  assert.equal(canSend("😀".repeat(4000)), true);
  assert.equal(canSend("😀".repeat(4001)), false);
  assert.equal(canSend("  " + "a".repeat(4000) + "  "), true);
  assert.equal(canSend("a".repeat(4001)), false);
});

test("pickable lists listed contacts without a conversation, by name", () => {
  const c = (id, name, listed = true) => ({ id, name, listed });
  const contacts = [c("1", "Zoe"), c("2", "Alex"), c("3", "Hidden", false), c("4", "Kim"), c("5", "Bea")];
  const chats = [{ ...chat("x"), peer: "4" }];
  assert.deepEqual(pickable(contacts, chats).map((x) => x.name), ["Alex", "Bea", "Zoe"]);
  assert.deepEqual(pickable([], chats), []);
});

const summary = (peer, unread, last_from_me = false) => ({
  peer,
  name: peer,
  last_text: "Hallo",
  last_at_ms: 0,
  last_from_me,
  unread,
});
const peers = (chats) => chats.map((c) => c.peer);

test("toNotify names the conversations whose unread count rose, last message not mine", () => {
  const before = [summary("ben", 1), summary("carla", 0)];
  const after = [summary("ben", 2), summary("carla", 0), summary("dana", 1)];
  assert.deepEqual(peers(toNotify(before, after, false)), ["ben", "dana"]);
});

test("toNotify is silent when the count did not rise or the last message is mine", () => {
  const before = [summary("ben", 2), summary("carla", 1)];
  const after = [summary("ben", 2), summary("carla", 3, true), summary("dana", 0)];
  assert.deepEqual(toNotify(before, after, false), []);
});

test("toNotify is silent while the window is in front, also for the open conversation", () => {
  const before = [summary("ben", 0)];
  const after = [summary("ben", 1)];
  assert.deepEqual(toNotify(before, after, true), []);
  // Behind other windows, the open conversation is not in sight: it is told.
  assert.deepEqual(peers(toNotify(before, after, false)), ["ben"]);
});

test("toNotify is silent on the first load after sign-in or a change of account", () => {
  assert.deepEqual(toNotify(null, [summary("ben", 5)], false), []);
});
