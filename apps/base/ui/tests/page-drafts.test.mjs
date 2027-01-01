import test from "node:test";
import assert from "node:assert/strict";

const { PageDrafts } = await import("../src/page-drafts.ts");

const tick = async () => { for (let i = 0; i < 20; i++) await null; };

/** A work of pages with their texts, and a core that answers when `answer` is called: `false` if it does not store a text. */
function rig(...pages) {
  const asked = [];
  let work = pages.map((page) => ({ ...page }));
  const read = (now) => (at, key) => now[at]?.[key] ?? null;
  const drafts = new PageDrafts(["title", "text"], {
    store: (at, key, text) => new Promise((resolve) => asked.push({ at, key, text, resolve })),
    changed: () => undefined,
  });
  const show = (now) => drafts.show(read((work = now)));
  show(work);
  const answer = async (stored = true) => {
    const { at, key, text, resolve } = asked.shift();
    if (stored) show(work.map((page, i) => (i === at ? { ...page, [key]: text } : page)));
    resolve(stored);
    await tick();
  };
  /** The pages are these after a change; `to`: where each is then. */
  const become = (now, to) => drafts.follow((at) => to[at] ?? null, read((work = now)));
  return { drafts, asked, show, answer, become, work: () => work, sent: () => asked.map(({ at, key, text }) => [at, key, text]) };
}

test("a field shows what the page says, and what is typed until that is stored", async () => {
  const { drafts, answer, sent } = rig({ title: "Im Mai", text: "" });
  assert.equal(drafts.text(0, "title"), "Im Mai");
  drafts.type(0, "title", "Im Juni ");
  assert.equal(drafts.text(0, "title"), "Im Juni ");
  drafts.commit();
  assert.deepEqual(sent(), [[0, "title", "Im Juni"]]);
  // On its way the page has the old one still.
  assert.equal(drafts.text(0, "title"), "Im Juni");
  await answer();
  assert.equal(drafts.text(0, "title"), "Im Juni");
  assert.equal(await drafts.unstored(), null);
  drafts.commit();
  assert.deepEqual(sent(), []);
});

test("a page without such a text has no field for it, and nothing can be typed there", () => {
  const { drafts, sent } = rig({ title: "Im Mai" });
  drafts.type(0, "text", "x");
  drafts.commit();
  assert.deepEqual([drafts.text(0, "text"), drafts.text(7, "title"), sent()], [null, null, []]);
});

test("texts of two pages with the same name are not mixed up", async () => {
  const { drafts, answer, sent } = rig({ title: "Im Mai" }, { title: "Im Juni" });
  drafts.type(0, "title", "Am Meer");
  drafts.commit();
  assert.equal(drafts.text(1, "title"), "Im Juni");
  drafts.type(1, "title", "In den Bergen");
  drafts.commit();
  assert.deepEqual(sent(), [[0, "title", "Am Meer"], [1, "title", "In den Bergen"]]);
  await answer();
  await answer();
  assert.deepEqual([drafts.text(0, "title"), drafts.text(1, "title")], ["Am Meer", "In den Bergen"]);
});

test("a text that could not be stored is in its field again when its page is, and is tried once more", async () => {
  const { drafts, answer, sent } = rig({ title: "Im Mai" }, { title: "Im Juni" });
  drafts.type(0, "title", "Am Meer");
  drafts.commit();
  await answer(false);
  assert.deepEqual([drafts.text(0, "title"), drafts.text(1, "title")], ["Am Meer", "Im Juni"]);
  assert.equal(await drafts.unstored(), "title");
  // Also if another page is in sight by then.
  drafts.commit();
  assert.deepEqual(sent(), [[0, "title", "Am Meer"]]);
  await answer();
  assert.equal(await drafts.unstored(), null);
});

test("what is typed while an older text is on its way stays", async () => {
  const { drafts, answer, sent } = rig({ title: "Im Mai" });
  drafts.type(0, "title", "Am");
  drafts.commit();
  drafts.type(0, "title", "Am Meer");
  await answer();
  assert.equal(drafts.text(0, "title"), "Am Meer");
  drafts.commit();
  assert.deepEqual(sent(), [[0, "title", "Am Meer"]]);
  // Two on their way: the answer to the first one is not the last word.
  drafts.type(0, "title", "Am See");
  drafts.commit();
  await answer(false);
  assert.equal(drafts.text(0, "title"), "Am See");
  drafts.commit();
  assert.deepEqual(sent(), [[0, "title", "Am See"]]);
  await answer();
  assert.equal(drafts.text(0, "title"), "Am See");
  assert.equal(await drafts.unstored(), null);
});

test("who waits for the texts waits for all of them", async () => {
  const { drafts, answer } = rig({ title: "Im Mai", text: "Kurz." });
  drafts.type(0, "text", "Länger.");
  drafts.type(0, "title", "Am Meer");
  drafts.commit();
  let what;
  void drafts.unstored().then((key) => (what = key));
  // The title first, whatever was typed first.
  await answer();
  assert.equal(what, undefined);
  await answer(false);
  assert.equal(what, "text");
});

test("a text goes with its page when that moves, typed or on its way", async () => {
  const { drafts, answer, sent, become } = rig({ title: "a" }, { text: "b" }, { text: "c" });
  drafts.type(1, "text", "b typed");
  drafts.type(2, "text", "c sent");
  drafts.commit();
  drafts.type(1, "text", "b typed more");
  // A page comes before them.
  become([{ title: "a" }, { text: "new" }, { text: "b" }, { text: "c" }], [0, 2, 3]);
  assert.deepEqual([1, 2, 3].map((at) => drafts.text(at, "text")), ["new", "b typed more", "c sent"]);
  // The core stored both, where the pages are by now.
  become([{ title: "a" }, { text: "new" }, { text: "b typed" }, { text: "c sent" }], [0, 1, 2, 3]);
  for (const _ of sent()) await answer(true);
  assert.equal(drafts.text(3, "text"), "c sent");
  drafts.commit();
  assert.deepEqual(sent(), [[2, "text", "b typed more"]]);
});

test("the texts of a page that is gone go with it", async () => {
  const { drafts, answer, sent, become } = rig({ title: "a" }, { text: "b" }, { text: "c" });
  drafts.type(1, "text", "on its way");
  drafts.commit();
  drafts.type(1, "text", "and typed");
  become([{ title: "a" }, { text: "c" }], [0, null, 1]);
  assert.equal(drafts.text(1, "text"), "c");
  await answer(false);
  assert.equal(drafts.text(1, "text"), "c");
  drafts.commit();
  assert.deepEqual([sent(), await drafts.unstored()], [[], null]);
});

test("nothing stays for the next work", async () => {
  const { drafts, answer, sent, show } = rig({ title: "Im Mai" });
  drafts.type(0, "title", "Am Meer");
  drafts.commit();
  drafts.type(0, "title", "Am See");
  drafts.forget();
  assert.equal(drafts.text(0, "title"), null);
  show([{ title: "Ein anderes" }]);
  await answer(false);
  assert.equal(drafts.text(0, "title"), "Ein anderes");
  drafts.commit();
  assert.deepEqual(sent(), []);
});
