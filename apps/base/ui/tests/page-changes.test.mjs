import test from "node:test";
import assert from "node:assert/strict";

const { PageChanges } = await import("../src/page-changes.ts");
const { PageDrafts } = await import("../src/page-drafts.ts");
const { PageEdits } = await import("../src/page-edits.ts");
const logic = await import("../src/page-edit-logic.ts");
const { de } = await import("../src/i18n/de.ts");

logic.speakWith((key, values = {}) => de[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? "")), () => "de");

const tick = async () => { for (let i = 0; i < 40; i++) await null; };

/** A page has a name that lasts, `id`: by that it is found again. */
const page = (id, title, ...photos) => ({
  id,
  title,
  name: `Seite ${id}`,
  key: JSON.stringify([id, title, photos]),
  fields: photos.map((photo, i) => ({ x: i * 50, y: 0, w: 49, h: 60, photo, shown: null })),
});
const madeOf = (pages) => ({ size: { width: 200, height: 200 }, pages });
const idsOf = ({ pages }) => pages.map(({ id }) => id);

const kind = {
  outdated: ["book_changed"],
  texts: ({ pages }, at) => (pages[at]?.title === undefined ? [] : [{ key: "title", text: pages[at].title, area: { x: 0, y: 70, w: 100, h: 8 }, name: "Titel" }]),
  write: (_made, at, _key, text) => ({ write: at, text }),
  put: (_made, at, field, photo) => ({ put: at, field, photo }),
  pageAfter: (before, after, at) => {
    const now = idsOf(after).indexOf(before.pages[at]?.id);
    return now < 0 ? null : now;
  },
  changed: (before, after) => {
    const came = idsOf(after).findIndex((id) => !idsOf(before).includes(id));
    if (came >= 0) return { what: "entfernte Seite", at: came };
    const went = idsOf(before).findIndex((id) => !idsOf(after).includes(id));
    if (went >= 0) return { what: "eingefügte Seite", at: Math.min(went, after.pages.length - 1) };
    return after.pages.some(({ title }, i) => title !== before.pages[i].title) ? { what: "Titel" } : null;
  },
  words: { many: "calendars.changed.many" },
};

/** What the core makes of a change. An empty page that is put in gets a name no page had before. */
const does = (pages, edit, n) => {
  const now = [...pages];
  if ("insert" in edit) now.splice(edit.insert, 0, page(`neu${n}`, ""));
  if ("remove" in edit) now.splice(edit.remove, 1);
  if ("write" in edit) now[edit.write] = page(now[edit.write].id, edit.text, ...now[edit.write].fields.map(({ photo }) => photo));
  if ("put" in edit) {
    // A photo is there only once: the two change places.
    const seen = now[edit.put].fields[edit.field].photo;
    const swap = (photo) => (photo === edit.photo ? seen : photo === seen ? edit.photo : photo);
    return now.map(({ id, title, fields }) => page(id, title, ...fields.map(({ photo }) => swap(photo))));
  }
  return now;
};

/**
 * A book in the editor without what is seen of it: the changes, the line they wait in
 * and the texts are those of the page, only the core, the turning of the pages and the
 * field with its focus are played. The core answers when `answer` is called.
 */
async function rig(...pages) {
  const [asked, told, sent] = [[], [], []];
  const steps = [pages];
  let [turner, focus, field, n] = [0, null, "", 0];
  const work = () => ({ entry: { id: "k" }, undo: steps.length > 1, made: madeOf(steps.at(-1)) });
  const later = (what, act) =>
    new Promise((resolve, reject) => asked.push({ what, answer: () => resolve(act()), fail: (e) => reject(e) }));
  const own = {
    kind,
    edit: (_id, edit) => (sent.push(edit), later("edit", () => (steps.push(does(steps.at(-1), edit, ++n)), work()))),
    undo: () => (sent.push("undo"), later("undo", () => (steps.pop(), work()))),
  };
  let shown = null;
  const show = (now) => {
    shown = now;
    turner = Math.min(turner, now.made.pages.length - 1);
    editor.show(now, turner);
  };
  const edits = new PageEdits({
    open: () => later("open", work),
    changed: show,
    reread: (changed) => editor.follow(changed),
    failed: (e) => editor.tell(`failed ${e.code}`, true),
    gone: () => false,
    outdated: kind.outdated,
  });
  const drafts = new PageDrafts(["title"], {
    store: (at, key, text) => editor.write(at, key, text),
    fill: (_key, text) => (field = text),
    letGo: () => {
      if (focus === null) return;
      focus = null;
      drafts.commit();
    },
  });
  const reading = (made) => (at, key) => kind.texts(made, at).find((one) => one.key === key)?.text ?? null;
  class Editor extends PageChanges {
    texts = { show: (_id, made, at, turned) => drafts.show(at, reading(made), turned), follow: (made, pageAfter) => drafts.follow(pageAfter, reading(made)) };
    finish() { drafts.commit(); }
    leave() { this.finish(); this.chosen = null; }
    lose() { this.chosen = null; }
    settle() {}
    render() {}
    say(text) { if (text !== "") told.push(text); }
  }
  const goTo = (at) => editor.show(shown, (turner = at));
  const editor = new Editor({ edits, goTo, moved: (at) => (turner = at) }, own, logic);
  const answer = async (fail) => {
    const next = asked.shift();
    if (fail) next.fail({ code: fail });
    else next.answer();
    await tick();
  };
  const read = edits.read("k");
  await tick();
  await answer();
  show(await read);
  return {
    editor,
    edits,
    drafts,
    told,
    sent,
    steps,
    answer,
    goTo,
    enter: () => (focus = "title"),
    /** Types on in the field, if it has the focus. */
    keys: (more) => {
      if (focus === null) return;
      editor.went();
      drafts.type("title", (field += more));
    },
    field: () => field,
    focus: () => focus,
    at: () => turner,
    choose: (key) => (editor.chosen = { at: turner, key }),
    titles: () => steps.at(-1).map(({ title }) => title),
  };
}

/** "Fotoseite einfügen": a page after the one in sight, which is turned to. */
const insert = (r) => r.editor.change((_now, at) => ({ insert: at + 1 }), (_before, _after, at) => ({ text: "Eingefügt", goTo: at + 1 }));
const remove = (r) => r.editor.change((_now, at) => ({ remove: at }));

test("a page that is put in comes into sight, unless who asked for it types meanwhile", async () => {
  const idle = await rig(page("1", "Am"), page("2", "Strand"));
  void insert(idle);
  await tick();
  await idle.answer();
  assert.deepEqual([idle.at(), idle.field()], [1, ""]);

  const r = await rig(page("1", "Am"), page("2", "Strand"));
  void insert(r);
  await tick();
  r.enter();
  r.keys(" H");
  await r.answer();
  r.keys("afen");
  assert.deepEqual([r.at(), r.focus(), r.field()], [0, "title", "Am Hafen"]);
  r.drafts.commit();
  await tick();
  await r.answer();
  assert.deepEqual(r.titles(), ["Am Hafen", "", "Strand"]);
});

test("who types is not led to what was taken back, which page that was is told", async () => {
  const setup = async () => {
    const r = await rig(page("1", "Am"), page("2", "See"), page("3", "Berg"));
    r.goTo(2);
    void r.editor.change(() => ({ write: 2, text: "Gipfel" }));
    await tick();
    await r.answer();
    r.goTo(0);
    void r.editor.undo();
    await tick();
    return r;
  };
  const idle = await setup();
  await idle.answer();
  assert.deepEqual([idle.at(), idle.field(), idle.told], [2, "Berg", ["Zurückgenommen: Titel"]]);

  const r = await setup();
  r.enter();
  r.keys(" H");
  await r.answer();
  r.keys("afen");
  assert.deepEqual([r.at(), r.focus(), r.field(), r.told], [0, "title", "Am Hafen", ["Zurückgenommen: Titel (Seite 3)"]]);
  r.drafts.commit();
  await tick();
  await r.answer();
  assert.deepEqual(r.titles(), ["Am Hafen", "See", "Berg"]);
});

test("who types in a page that is removed does not go on in the next one", async () => {
  const r = await rig(page("0", ""), page("1", "Am"), page("2", "Strand"));
  r.goTo(1);
  void remove(r);
  await tick();
  r.enter();
  r.choose("title");
  r.keys(" H");
  await r.answer();
  r.keys("afen");
  // Nor is the text of that one chosen, though it has the same name.
  assert.deepEqual([r.at(), r.focus(), r.field(), r.editor.chosen], [1, null, "Strand", null]);
  r.editor.finish();
  await tick();
  assert.deepEqual([r.titles(), r.sent.length], [["", "Strand"], 1]);
});

test("who takes back two changes at once is led to the second one, too", async () => {
  const r = await rig(page("1", "a"), page("2", "b"), page("3", "c"));
  const back = async () => {
    void r.editor.undo();
    void r.editor.undo();
    await tick();
    await r.answer();
    await r.answer();
    return r.at();
  };
  for (const edit of [{ write: 0, text: "x" }, { write: 2, text: "y" }]) {
    void r.editor.change(() => edit);
    await tick();
    await r.answer();
  }
  r.goTo(1);
  assert.equal(await back(), 0);
  // Also if the page in sight goes with the first one, and was the last of the book.
  void r.editor.change(() => ({ write: 0, text: "x" }));
  void r.editor.change(() => ({ insert: 3 }));
  await tick();
  await r.answer();
  await r.answer();
  r.goTo(3);
  assert.equal(await back(), 0);
});

test("a blank typed at the end is no change", async () => {
  const r = await rig(page("1", "Am"));
  r.enter();
  r.keys(" ");
  r.editor.finish();
  await tick();
  assert.deepEqual([r.sent, r.field(), await r.drafts.unstored()], [[], "Am", null]);
});

test("two quick clicks remove one page", async () => {
  const r = await rig(page("0", ""), page("1", "a"), page("2", "b"));
  r.goTo(1);
  void remove(r);
  void remove(r);
  await tick();
  await r.answer();
  assert.deepEqual([r.titles(), r.sent], [["", "b"], [{ remove: 1 }]]);
});

test("two empty pages that were put in are told apart", async () => {
  const r = await rig(page("1", "a"), page("2", "b"));
  for (const _ of [1, 2]) {
    void r.editor.change(() => ({ insert: 1 }));
    await tick();
    await r.answer();
  }
  // Both look the same. What is typed in the second one stays there when the first one goes.
  r.goTo(2);
  void r.editor.change(() => ({ remove: 1 }));
  await tick();
  r.enter();
  r.keys("Am Hafen");
  await r.answer();
  assert.deepEqual([r.at(), r.focus(), r.field()], [1, "title", "Am Hafen"]);
  r.drafts.commit();
  await tick();
  await r.answer();
  assert.deepEqual(r.titles(), ["a", "Am Hafen", "b"]);
});

test("the choice stays at its place when its photo goes to another page, and goes with the number of its page", async () => {
  const r = await rig(page("1", "a", "p", "q"), page("2", "b", "s"));
  const on = r.choose("photo:p");
  void r.editor.send(on, (now, at) => logic.exchange(kind, now, at, on.key, "s"), "s");
  void r.editor.change((_now, at) => ({ insert: at }));
  await tick();
  await r.answer();
  assert.deepEqual(r.editor.chosen, { at: 0, key: "photo:s" });
  assert.deepEqual(r.steps.at(-1).map(({ fields }) => fields.map(({ photo }) => photo)), [["s", "q"], ["p"]]);
  await r.answer();
  assert.deepEqual([r.at(), r.editor.chosen], [1, { at: 1, key: "photo:s" }]);
  // Taken back it is the photo that was there before.
  void r.editor.undo();
  void r.editor.undo();
  await tick();
  await r.answer();
  await r.answer();
  assert.deepEqual([r.at(), r.editor.chosen], [0, { at: 0, key: "photo:p" }]);
});

test("a text that cannot be stored keeps nothing else from being taken back", async () => {
  const r = await rig(page("1", "Am"), page("2", "See"));
  void r.editor.change(() => ({ insert: 2 }));
  await tick();
  await r.answer();
  r.enter();
  r.keys(" Hafen");
  r.goTo(1);
  await tick();
  await r.answer("book_photo_gone");
  assert.deepEqual(r.told, ["failed book_photo_gone"]);
  // Neither turning nor taking back sends it once more.
  r.goTo(2);
  r.goTo(1);
  void r.editor.undo();
  await tick();
  assert.deepEqual(r.sent.slice(2), ["undo"]);
  await r.answer();
  assert.deepEqual([r.titles(), r.told.length], [["Am", "See"], 2]);
  // It is still there where it was typed.
  assert.deepEqual(await r.drafts.unstored(), { at: 0, key: "title" });
  r.goTo(0);
  await tick();
  await r.answer();
  assert.deepEqual([r.field(), r.titles()], ["Am Hafen", ["Am Hafen", "See"]]);
});

test("once something else was stored a text that failed goes with the next turn, never with taking back", async () => {
  const r = await rig(page("1", "Am"), page("2", "See"), page("3", "Berg"));
  r.enter();
  r.keys(" Hafen");
  r.goTo(1);
  await tick();
  await r.answer("book_photo_gone");
  void r.editor.change(() => ({ write: 2, text: "Gipfel" }));
  await tick();
  await r.answer();
  assert.equal(r.sent.length, 2);
  // Taken back is the change, not the text.
  void r.editor.undo();
  await tick();
  assert.deepEqual(r.sent.slice(2), ["undo"]);
  await r.answer();
  // It led to another page: that is no turning either, and the next undo is not for the text.
  assert.deepEqual([r.at(), r.titles(), r.sent.slice(3)], [2, ["Am", "See", "Berg"], []]);
  r.goTo(1);
  await tick();
  assert.deepEqual(r.sent.slice(3), [{ write: 0, text: "Am Hafen" }]);
  await r.answer();
  assert.deepEqual([r.titles()[0], await r.drafts.unstored()], ["Am Hafen", null]);
});

test("a page that comes or goes does not send a text that failed", async () => {
  const setup = async () => {
    const r = await rig(page("1", "Am"), page("2", "See"), page("3", "Berg"));
    r.enter();
    r.keys(" Hafen");
    r.editor.finish();
    await tick();
    await r.answer("book_photo_gone");
    return r;
  };
  const r = await setup();
  void insert(r);
  await tick();
  await r.answer();
  assert.deepEqual([r.at(), r.sent.slice(1)], [1, [{ insert: 1 }]]);
  // So that is what is taken back. The page that takes the place of the one in sight is the one with the text.
  void r.editor.undo();
  await tick();
  await r.answer();
  assert.deepEqual([r.titles(), r.sent.slice(2)], [["Am", "See", "Berg"], ["undo"]]);
  assert.deepEqual(await r.drafts.unstored(), { at: 0, key: "title" });

  const other = await setup();
  other.goTo(1);
  void remove(other);
  await tick();
  await other.answer();
  assert.deepEqual([other.at(), other.sent.slice(1)], [1, [{ remove: 1 }]]);
});

test("what an undo took back is told when it is made, and never in place of what went wrong after it", async () => {
  const r = await rig(page("1", "Am"), page("2", "See"));
  void r.editor.change(() => ({ write: 1, text: "Meer" }));
  await tick();
  await r.answer();
  void r.editor.undo();
  void r.editor.change(() => ({ write: 0, text: "x" }));
  await tick();
  await r.answer();
  assert.deepEqual(r.told, ["Zurückgenommen: Titel"]);
  await r.answer("book_photo_gone");
  assert.deepEqual(r.told.slice(1), ["failed book_photo_gone"]);
});

test("pages that are others when the work is read again take along what is meant", async () => {
  const r = await rig(page("1", "a"), page("2", "b", "p"));
  r.goTo(1);
  r.enter();
  r.keys(" ty");
  const chosen = r.choose("photo:p");
  void r.editor.send({ at: 1, key: null }, (_now, at) => ({ write: at, text: "x" }));
  void r.editor.send({ at: 1, key: null }, (_now, at) => ({ remove: at }));
  await tick();
  // Somebody else put in a page before it.
  r.steps.push(does(r.steps.at(-1), { insert: 0 }, 9));
  await r.answer("book_changed");
  await r.answer();
  assert.deepEqual([r.at(), r.focus(), r.field(), chosen], [2, "title", "b ty", { at: 2, key: "photo:p" }]);
  // And what waited is for its page.
  assert.deepEqual(r.sent.at(-1), { remove: 2 });
  await r.answer();
  assert.deepEqual(r.titles(), ["", "a"]);

  // The same when it is only opened again.
  const again = await rig(page("1", "a"), page("2", "b"));
  again.goTo(1);
  again.steps.push(does(again.steps.at(-1), { insert: 0 }, 9));
  const read = again.edits.read("k");
  await tick();
  await again.answer();
  await read;
  assert.equal(again.at(), 2);
});
