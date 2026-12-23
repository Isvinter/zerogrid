import test from "node:test";
import assert from "node:assert/strict";

const { dayLabel, groupByDay, preview, badge, canSend, pickable, toNotify, tourFacts, imageBox, routeFacts, coordinates, takenState, textGivenBack, offersLoading, found, excerpt, byName, initial, callLine } = await import("../src/messages-logic.ts");

const words = {
  today: "Heute",
  yesterday: "Gestern",
  you: "Du: ",
  locale: "de",
  calls: { plain: "Anruf", done: "Anruf · {duration}", unanswered: "Anruf · nicht angenommen", missed: "Verpasster Anruf", declinedOwn: "Anruf · abgelehnt", declined: "Anruf abgelehnt", failed: "Anruf · fehlgeschlagen" },
  attachments: { image: "📷 Bild", point: "📍 Kartenpunkt", route: "Route", tour: "Tour", live: "📍 Live-Standort", live_end: "Live-Standort beendet", call: "📞 Anruf", call_missed: "📞 Verpasster Anruf", unknown: "Anhang" },
  photos: { one: "Foto", other: "Fotos" },
  notes: { one: "Notiz", other: "Notizen" },
};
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

test("preview names the attachment of a message without text", () => {
  const with_ = (kind, text = "", mine = false) => ({ ...chat(text, mine), last_attachment: kind });
  assert.equal(preview(with_("image"), words), "📷 Bild");
  assert.equal(preview(with_("point"), words), "📍 Kartenpunkt");
  assert.equal(preview(with_("route"), words), "Route");
  assert.equal(preview(with_("tour", "", true), words), "Du: Tour");
  assert.equal(preview(with_("live"), words), "📍 Live-Standort");
  assert.equal(preview(with_("live", "", true), words), "Du: 📍 Live-Standort");
  assert.equal(preview(with_("live_end"), words), "Live-Standort beendet");
  assert.equal(preview(with_("live_end", "", true), words), "Du: Live-Standort beendet");
  assert.equal(preview(with_("unknown"), words), "Anhang");
  // A type this version does not know, also one named like a member of every object.
  assert.equal(preview(with_("constructor"), words), "Anhang");
  assert.equal(preview(with_("image", "Schau mal"), words), "Schau mal");
  assert.equal(preview(with_(null), words), "");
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

test("canSend takes no text with an attachment, but never too much", () => {
  assert.equal(canSend("", true), true);
  assert.equal(canSend("  ", true), true);
  assert.equal(canSend("a".repeat(4000), true), true);
  assert.equal(canSend("a".repeat(4001), true), false);
});

const tour = (distance_m, ascent_m, photos, notes) => ({
  kind: "tour", stats: distance_m === null ? null : { distance_m, ascent_m }, photos, notes,
});

test("tourFacts tells what there is, in singular and plural", () => {
  assert.deepEqual(tourFacts(tour(12_400, 980, 6, 1), words), ["12,4 km", "980 hm", "6 Fotos", "1 Notiz"]);
  assert.deepEqual(tourFacts(tour(112_000, 1240.4, 1, 2), words), ["112,0 km", "1.240 hm", "1 Foto", "2 Notizen"]);
});

test("tourFacts leaves out what is nothing", () => {
  assert.deepEqual(tourFacts(tour(5000, 0, 0, 0), words), ["5,0 km"]);
  assert.deepEqual(tourFacts(tour(40, 0.4, 0, 3), words), ["3 Notizen"]);
  assert.deepEqual(tourFacts(tour(null, null, 0, 0), words), []);
});

test("imageBox fits into 320 x 320 and never enlarges", () => {
  assert.deepEqual(imageBox(2048, 1536), { width: 320, height: 240 });
  assert.deepEqual(imageBox(1536, 2048), { width: 240, height: 320 });
  assert.deepEqual(imageBox(200, 100), { width: 200, height: 100 });
  assert.deepEqual(imageBox(320, 320), { width: 320, height: 320 });
});

test("imageBox stays wide enough to be hit, and is never empty", () => {
  assert.deepEqual(imageBox(100, 4000), { width: 48, height: 320 });
  assert.deepEqual(imageBox(10, 10), { width: 48, height: 10 });
  assert.deepEqual(imageBox(10_000, 2), { width: 320, height: 1 });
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

const sentRoute = (distance_m, ascent_m) => ({
  kind: "route", name: "R", profile: "hike", distance_m, ascent_m, file: "here", taken: null,
});

test("routeFacts has distance and ascent, what is not known or zero left out", () => {
  assert.deepEqual(routeFacts(sentRoute(14_210, 860.4), words), ["14,2 km", "860 hm"]);
  assert.deepEqual(routeFacts(sentRoute(14_210, null), words), ["14,2 km"]);
  assert.deepEqual(routeFacts(sentRoute(0, 0), words), []);
});

test("coordinates have five digits in the notation of the language", () => {
  assert.equal(coordinates(47.612344, 11.834561, "de"), "47,61234, 11,83456");
  assert.equal(coordinates(-0.5, 0, "en"), "-0.50000, 0.00000");
});

const sentTour = (missing, can_add, taken = "x") => ({
  kind: "tour", name: "T", activity: "hike", started_at_ms: null, stats: null,
  photos: 0, notes: 0, parts: 5, parts_here: 5, file: "here", taken, missing, can_add,
});

test("a tour taken over in full lacks nothing", () => {
  assert.deepEqual(takenState(sentTour(0, 0)), { missing: 0, more: false });
});

test("what is missing is offered only if something can be added", () => {
  assert.deepEqual(takenState(sentTour(2, 0)), { missing: 2, more: false });
  assert.deepEqual(takenState(sentTour(2, 1)), { missing: 2, more: true });
  assert.deepEqual(takenState(sentTour(1, 1)), { missing: 1, more: true });
});

test("a text not sent stands before what was typed since", () => {
  assert.equal(textGivenBack("Schau mal", ""), "Schau mal");
  assert.equal(textGivenBack("Schau mal", "  "), "Schau mal");
  assert.equal(textGivenBack("", "neu"), "neu");
  assert.equal(textGivenBack("Schau mal", "neu"), "Schau mal\nneu");
});

test("found looks for every word, whatever the case", () => {
  assert.equal(found("Talbacher Höhe 05.12.2026", ""), true);
  assert.equal(found("Talbacher Höhe 05.12.2026", " höhe  TAL "), true);
  assert.equal(found("Talbacher Höhe 05.12.2026", "höhe see"), false);
});

test("excerpt cuts by characters and takes line breaks out", () => {
  assert.equal(excerpt("a\n\n b", 10), "a b");
  assert.equal(excerpt("🏔🏔🏔", 2), "🏔🏔…");
});

test("a picture without a size still gets a box to click", () => {
  assert.deepEqual(imageBox(0, 0), { width: 320, height: 240 });
  assert.deepEqual(imageBox(800, 0), { width: 320, height: 240 });
});

test("people stand by name, and the list given stays as it is", () => {
  const people = [{ id: "1", name: "Carla", listed: true }, { id: "2", name: "Änne", listed: true }, { id: "3", name: "Ben", listed: true }];
  assert.deepEqual(byName(people).map((one) => one.name), ["Änne", "Ben", "Carla"]);
  assert.equal(people[0].name, "Carla");
});

test("a person is shown by the first letter, also without a name", () => {
  assert.equal(initial(" änne"), "Ä");
  assert.equal(initial("  "), "?");
});

test("offersLoading for what is not here, and for what failed of others", () => {
  const offered = (from_me) => ["here", "waiting", "loading", "not_fetched", "failed"].filter((file) => offersLoading(file, from_me));
  assert.deepEqual(offered(false), ["not_fetched", "failed"]);
  // An own file that failed is gone: nothing could be fetched.
  assert.deepEqual(offered(true), ["not_fetched"]);
});

test("callLine says how a call ended, seen from each side", () => {
  const line = (outcome, fromMe, duration_s = null) => callLine({ kind: "call", outcome, duration_s }, fromMe, words);
  const table = [
    ["answered", "Anruf · 4:32 min", "Anruf · 4:32 min", 272],
    ["no_answer", "Anruf · nicht angenommen", "Verpasster Anruf"],
    ["cancelled", "Anruf · nicht angenommen", "Verpasster Anruf"],
    ["busy", "Anruf · nicht angenommen", "Verpasster Anruf"],
    ["declined", "Anruf · abgelehnt", "Anruf abgelehnt"],
    ["failed", "Anruf · fehlgeschlagen", "Anruf · fehlgeschlagen"],
  ];
  for (const [outcome, own, other, duration] of table) {
    assert.equal(line(outcome, true, duration), own, outcome);
    assert.equal(line(outcome, false, duration), other, outcome);
  }
  assert.equal(line("answered", true, 0), "Anruf · 0:00 min");
  assert.equal(line("answered", true, 3599), "Anruf · 59:59 min");
  assert.equal(line("answered", true, 3600), "Anruf · 1:00:00 h");
  assert.equal(line("answered", false, 3725), "Anruf · 1:02:05 h");
  assert.equal(line("answered", false, null), "Anruf");
  // An outcome of a newer version.
  assert.equal(line("transferred", false, null), "Anruf");
});

test("preview names a call, missed only for who was called", () => {
  const with_ = (kind, mine) => ({ ...chat("", mine), last_attachment: kind });
  assert.equal(preview(with_("call", false), words), "📞 Anruf");
  assert.equal(preview(with_("call", true), words), "Du: 📞 Anruf");
  assert.equal(preview(with_("call_missed", false), words), "📞 Verpasster Anruf");
  assert.equal(preview(with_("call_missed", true), words), "Du: 📞 Anruf");
});
