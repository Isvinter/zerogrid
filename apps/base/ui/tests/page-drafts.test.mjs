import test from "node:test";
import assert from "node:assert/strict";

const { PageDrafts } = await import("../src/page-drafts.ts");

const tick = async () => { for (let i = 0; i < 20; i++) await null; };

/**
 * A work of pages with their texts, its fields, and a core that answers when `answer` is
 * called: `false` if it does not store a text. `keys` types on in the field that has the
 * focus; that is lost only as the browser does it: what was typed is stored then.
 */
function rig(...pages) {
  const asked = [];
  const fields = { title: "", text: "" };
  let [work, at, focus] = [pages.map((page) => ({ ...page })), 0, null];
  const read = (now) => (on, key) => now[on]?.[key] ?? null;
  const drafts = new PageDrafts(["title", "text"], {
    store: (on, key, text) => new Promise((resolve) => asked.push({ at: on, key, text, resolve })),
    fill: (key, text) => (fields[key] = text),
    letGo: () => leave(),
  });
  const leave = () => {
    if (focus === null) return;
    focus = null;
    drafts.commit();
  };
  const show = (now, on = at, turned = false) => drafts.show((at = on), read((work = now)), turned);
  show(work);
  return {
    drafts,
    asked,
    fields,
    show,
    leave,
    /** As the editor does it: what was typed is stored before the other page comes. */
    turn: (to) => (drafts.commit(), show(work, to, true)),
    /** A change leads there, or takes back what was there. */
    lead: (to) => (drafts.commit(), show(work, to)),
    enter: (key) => (focus = key),
    keys: (more) => focus !== null && drafts.type(focus, (fields[focus] += more)),
    type: (key, text) => drafts.type(key, (fields[key] = text)),
    answer: async (stored = true) => {
      const { at: on, key, text, resolve } = asked.shift();
      if (stored) show(work.map((page, i) => (i === on ? { ...page, [key]: text } : page)));
      resolve(stored);
      await tick();
    },
    /** The pages are these after a change; `to`: where each is then. */
    become: (now, to) => {
      drafts.follow((on) => to[on] ?? null, read((work = now)));
      show(now, to[at] ?? Math.min(at, now.length - 1));
    },
    focus: () => focus,
    texts: () => work.map(({ title, text }) => title ?? text),
    sent: () => asked.map(({ at: on, key, text }) => [on, key, text]),
  };
}

test("a field shows what the page says, and what is typed until that is stored", async () => {
  const { drafts, fields, type, answer, sent } = rig({ title: "Im Mai", text: "" });
  assert.equal(fields.title, "Im Mai");
  type("title", "Im Juni ");
  assert.equal(drafts.text("title"), "Im Juni ");
  drafts.commit();
  assert.deepEqual(sent(), [[0, "title", "Im Juni"]]);
  // On its way the page has the old one still.
  assert.equal(fields.title, "Im Juni");
  await answer();
  assert.equal(fields.title, "Im Juni");
  assert.equal(await drafts.unstored(), null);
  drafts.commit("all");
  assert.deepEqual(sent(), []);
});

test("a page without such a text has no field for it, and nothing can be typed there", () => {
  const { drafts, type, sent } = rig({ title: "Im Mai" });
  type("text", "x");
  drafts.commit();
  assert.deepEqual([drafts.text("text"), sent()], [null, []]);
});

test("texts of two pages with the same name are not mixed up", async () => {
  const { fields, type, turn, answer, sent } = rig({ title: "Im Mai" }, { title: "Im Juni" });
  type("title", "Am Meer");
  turn(1);
  assert.equal(fields.title, "Im Juni");
  type("title", "In den Bergen");
  turn(0);
  assert.equal(fields.title, "Am Meer");
  assert.deepEqual(sent(), [[0, "title", "Am Meer"], [1, "title", "In den Bergen"]]);
  await answer();
  await answer();
  turn(1);
  assert.equal(fields.title, "In den Bergen");
});

test("who types on when another page comes does not type in the text of that page", async () => {
  const { fields, enter, keys, show, turn, focus, leave, sent, texts, answer } = rig({ title: "Am Meer" }, { title: "Berg" });
  enter("title");
  keys(" und");
  // The same page again takes nothing from who types.
  show([{ title: "Am Meer" }, { title: "Berg" }]);
  assert.deepEqual([focus(), fields.title], ["title", "Am Meer und"]);
  turn(1);
  keys(" hinauf");
  assert.deepEqual([focus(), fields.title], [null, "Berg"]);
  leave();
  // What was typed for the page that is out of sight is stored there.
  assert.deepEqual(sent(), [[0, "title", "Am Meer und"]]);
  await answer();
  assert.deepEqual(texts(), ["Am Meer und", "Berg"]);
});

test("who types on when the page is gone does not type in the text of the next one", async () => {
  const { drafts, fields, enter, keys, become, focus, leave, sent } = rig({ title: "Am" }, { title: "Strand" });
  enter("title");
  keys(" H");
  become([{ title: "Strand" }], [null, 0]);
  keys("afen");
  leave();
  assert.deepEqual([focus(), fields.title, sent()], [null, "Strand", []]);
  assert.equal(await drafts.unstored(), null);
});

test("who types on while the page gets another number types on there", async () => {
  const { fields, enter, keys, turn, become, focus, leave, sent } = rig({ title: "Im Mai" }, { title: "Am" });
  turn(1);
  enter("title");
  keys(" H");
  become([{ title: "Im Mai" }, { title: "" }, { title: "Am" }], [0, 2]);
  assert.deepEqual([focus(), fields.title], ["title", "Am H"]);
  keys("afen");
  leave();
  assert.deepEqual(sent(), [[2, "title", "Am Hafen"]]);
});

test("a text that could not be stored is not sent with every turn, only when its page comes again", async () => {
  const { drafts, fields, type, turn, answer, sent } = rig({ title: "Im Mai" }, { title: "Im Juni" }, { title: "Im Juli" });
  type("title", "Am Meer");
  turn(1);
  await answer(false);
  assert.deepEqual([fields.title, await drafts.unstored()], ["Im Juni", { at: 0, key: "title" }]);
  // Another text goes without it.
  type("title", "In den Bergen");
  turn(2);
  assert.deepEqual(sent(), [[1, "title", "In den Bergen"]]);
  await answer();
  turn(0);
  assert.deepEqual([fields.title, sent()], ["Am Meer", [[0, "title", "Am Meer"]]]);
  await answer(false);
  // Here it is only sent again if it is asked for, or another one by then.
  drafts.commit();
  assert.deepEqual([fields.title, sent()], ["Am Meer", []]);
  drafts.commit("page");
  assert.deepEqual(sent(), [[0, "title", "Am Meer"]]);
  await answer(false);
  type("title", "Am Meere");
  drafts.commit();
  assert.deepEqual(sent(), [[0, "title", "Am Meere"]]);
  await answer();
  assert.equal(await drafts.unstored(), null);
});

test("a text that could not be stored goes with the next turn once a change was stored, wherever its page is", async () => {
  const pages = [{ title: "Im Mai" }, { title: "Im Juni" }, { title: "Im Juli" }];
  const { type, turn, lead, answer, sent, become } = rig(...pages);
  type("title", "Am Meer");
  turn(1);
  await answer(false);
  // It works again, but the change itself is no reason to send it: it may be one that is taken back.
  become(pages, [0, 1, 2]);
  assert.deepEqual(sent(), []);
  // Nor is the page it leads to, also if it is the one with the text, or the one in sight goes.
  lead(0);
  lead(1);
  become(pages.slice(0, 1), [0, null, null]);
  become(pages, [0]);
  assert.deepEqual(sent(), []);
  turn(2);
  assert.deepEqual(sent(), [[0, "title", "Am Meer"]]);
  await answer(false);
  // And not once more, as long as nothing else was stored.
  turn(1);
  assert.deepEqual(sent(), []);
});

test("before a PDF and when Base is closed every text is tried once more, wherever it is", async () => {
  const { drafts, type, turn, answer, sent } = rig({ title: "Im Mai" }, { title: "Im Juni" });
  type("title", "Am Meer");
  turn(1);
  await answer(false);
  drafts.commit("page");
  assert.deepEqual(sent(), []);
  drafts.commit("all");
  assert.deepEqual(sent(), [[0, "title", "Am Meer"]]);
  await answer(false);
  assert.deepEqual(await drafts.unstored(), { at: 0, key: "title" });
  drafts.commit("all");
  await answer();
  assert.equal(await drafts.unstored(), null);
});

test("a text that could not be stored and is typed back is none any more", async () => {
  const { drafts, type, answer, sent } = rig({ title: "Im Mai" });
  type("title", "Am Meer");
  drafts.commit();
  await answer(false);
  type("title", "Im Mai");
  drafts.commit("all");
  assert.deepEqual([sent(), await drafts.unstored()], [[], null]);
});

test("a text that is put in a field is stored like one that was typed", async () => {
  const { drafts, fields, type, answer, sent } = rig({ title: "Im Mai", text: "Alt." });
  // What could not be stored there before is not wanted any more.
  type("text", "Getippt.");
  drafts.commit();
  await answer(false);
  drafts.put("text", "Vorschlag.");
  assert.deepEqual([fields.text, sent()], ["Vorschlag.", [[0, "text", "Vorschlag."]]]);
  await answer();
  assert.deepEqual([fields.text, await drafts.unstored()], ["Vorschlag.", null]);
  // Back to what the page says: nothing is to be stored.
  type("text", "Getippt.");
  drafts.commit();
  await answer(false);
  drafts.put("text", "Vorschlag.");
  assert.deepEqual([fields.text, sent(), await drafts.unstored()], ["Vorschlag.", [], null]);
});

test("what is typed while an older text is on its way stays", async () => {
  const { drafts, fields, type, answer, sent } = rig({ title: "Im Mai" });
  type("title", "Am");
  drafts.commit();
  type("title", "Am Meer");
  await answer();
  assert.equal(fields.title, "Am Meer");
  drafts.commit();
  assert.deepEqual(sent(), [[0, "title", "Am Meer"]]);
  // Two on their way: the answer to the first one is not the last word.
  type("title", "Am See");
  drafts.commit();
  await answer(false);
  assert.equal(fields.title, "Am See");
  drafts.commit();
  assert.deepEqual(sent(), [[0, "title", "Am See"]]);
  await answer();
  assert.equal(fields.title, "Am See");
  assert.equal(await drafts.unstored(), null);
  // One that failed while the next was typed is no reason to keep that back.
  type("title", "Am Fluss");
  drafts.commit();
  type("title", "Am Flusse");
  await answer(false);
  drafts.commit();
  assert.deepEqual(sent(), [[0, "title", "Am Flusse"]]);
});

test("who waits for the texts waits for all of them", async () => {
  const { drafts, type, answer } = rig({ title: "Im Mai", text: "Kurz." });
  type("text", "Länger.");
  type("title", "Am Meer");
  drafts.commit();
  let what;
  void drafts.unstored().then((one) => (what = one));
  // The title first, whatever was typed first.
  await answer();
  assert.equal(what, undefined);
  await answer(false);
  assert.deepEqual(what, { at: 0, key: "text" });
});

test("a text goes with its page when that moves, typed or on its way", async () => {
  const { drafts, asked, fields, type, turn, sent, become } = rig({ title: "a" }, { text: "b" }, { text: "c" });
  turn(2);
  type("text", "c sent");
  turn(1);
  type("text", "b typed");
  drafts.commit();
  type("text", "b typed more");
  // A page comes before them.
  become([{ title: "a" }, { text: "new" }, { text: "b" }, { text: "c" }], [0, 2, 3]);
  assert.equal(fields.text, "b typed more");
  // The core stored both, where the pages are by now.
  become([{ title: "a" }, { text: "new" }, { text: "b typed" }, { text: "c sent" }], [0, 1, 2, 3]);
  for (const { resolve } of asked.splice(0)) resolve(true);
  await tick();
  drafts.commit();
  assert.deepEqual(sent(), [[2, "text", "b typed more"]]);
  turn(3);
  assert.equal(fields.text, "c sent");
  turn(1);
  assert.equal(fields.text, "new");
});

test("the texts of a page that is gone go with it", async () => {
  const { drafts, fields, type, turn, answer, sent, become } = rig({ title: "a" }, { text: "b" }, { text: "c" });
  turn(1);
  type("text", "on its way");
  drafts.commit();
  type("text", "and typed");
  become([{ title: "a" }, { text: "c" }], [0, null, 1]);
  assert.equal(fields.text, "c");
  await answer(false);
  assert.equal(fields.text, "c");
  drafts.commit("all");
  assert.deepEqual([sent(), await drafts.unstored()], [[], null]);
});

test("nothing stays for the next work", async () => {
  const { drafts, fields, type, enter, focus, answer, sent, show } = rig({ title: "Im Mai" });
  enter("title");
  type("title", "Am Meer");
  drafts.commit();
  type("title", "Am See");
  drafts.forget();
  assert.equal(drafts.text("title"), null);
  // Its first page has the same number, but is another one.
  show([{ title: "Ein anderes" }]);
  await answer(false);
  assert.deepEqual([focus(), fields.title], [null, "Ein anderes"]);
  drafts.commit("all");
  assert.deepEqual(sent(), []);
});
