// Changes of a review on their way, with what is typed meanwhile: the line they wait in, the
// texts and the pages are those of Base, only the core and the field with the focus are played.
import test from "node:test";
import assert from "node:assert/strict";
import { at, but, closing, madeOf, photos, usual } from "./review-pages.mjs";

const { PageChanges } = await import("../src/page-changes.ts");
const { PageDrafts } = await import("../src/page-drafts.ts");
const { PageEdits } = await import("../src/page-edits.ts");
const pages = await import("../src/page-edit-logic.ts");
const logic = await import("../src/review-edit-logic.ts");
const { de } = await import("../src/i18n/de.ts");

const say = (key, values = {}) => de[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? ""));
logic.speakWith(say);
pages.speakWith(say, () => "de");
const { reviewKind: kind, insertPage, removePage, hidePage, pagesNews } = logic;
const KEYS = ["title", "below", "text", "place"];

const tick = async () => { for (let i = 0; i < 40; i++) await null; };

/** A page with a text of the user's. */
const withText = (page, what, text) => ({ ...page, key: `${page.key} ${text}`, texts: page.texts.map((one) => (one.what === what ? { ...one, text: text ?? one.proposed, own: text !== null } : one)) });

/** What the core makes of a change, as far as it is needed here. */
function does(made, edit) {
  const [[name, its]] = Object.entries(edit);
  const on = (id, change) => but(made, { [id]: [change(made.pages[at(made, id)])] });
  if (name === "chapter_title") return on(`c${its.chapter}`, (page) => withText(page, "title", its.title));
  if (name === "chapter_text") return on(`c${its.chapter}`, (page) => withText(page, "text", its.text));
  const isOne = ({ page }, chapter, n) => typeof page === "object" && "photos" in page && page.photos[0] === chapter && page.photos[1] === n;
  const which = (chapter, n) => made.pages.find((page) => isOne(page, chapter, n)).id;
  if (name === "place") return on(which(its.chapter, its.page), (page) => withText(page, "place", its.place));
  if (name === "hide") {
    const shown = its.hidden ? made.pages.filter(({ id }) => id !== its.page) : [...made.pages.slice(0, -1), closing()];
    return madeOf(...shown);
  }
  // The pages behind it get another number, but keep their names that last.
  const numbered = (all) => {
    const counts = new Map();
    return madeOf(...all.map((page) => {
      if (typeof page.page !== "object" || !("photos" in page.page)) return page;
      const [chapter] = page.page.photos;
      const n = counts.get(chapter) ?? 0;
      counts.set(chapter, n + 1);
      const fresh = photos(chapter, n, page.fields.map(({ photo }) => photo), { id: page.id });
      return { ...fresh, texts: page.texts };
    }));
  };
  if (name === "remove_page") return numbered(made.pages.filter((page) => !isOne(page, its.chapter, its.page)));
  const behind = its.after === null ? at(made, `c${its.chapter}`) : at(made, which(its.chapter, its.after));
  return numbered([...made.pages.slice(0, behind + 1), photos(its.chapter, 9, [null], { id: `c${its.chapter}-a0`, place: "" }), ...made.pages.slice(behind + 1)]);
}

async function rig(made = usual()) {
  const [asked, told, sent, steps] = [[], [], [], [made]];
  let [turner, focus, shown, said] = [0, null, null, ""];
  const fields = { title: "", below: "", text: "", place: "" };
  const work = () => ({ entry: { id: "r" }, undo: steps.length > 1, made: steps.at(-1) });
  const later = (act) => new Promise((resolve, reject) => asked.push({ answer: () => resolve(act()), fail: (e) => reject(e) }));
  const own = {
    kind,
    edit: (_id, edit) => (sent.push(edit), later(() => (steps.push(does(steps.at(-1), edit)), work()))),
    undo: () => (sent.push("undo"), later(() => (steps.pop(), work()))),
  };
  const edits = new PageEdits({
    open: async () => work(),
    changed: (now) => {
      shown = now;
      turner = Math.min(turner, now.made.pages.length - 1);
      editor.show(now, turner);
    },
    reread: (changed) => editor.follow(changed),
    failed: (e) => editor.tell(`failed ${e.code}`, true),
    gone: () => false,
    outdated: kind.outdated,
  });
  const drafts = new PageDrafts(KEYS, {
    store: (on, key, text) => editor.write(on, key, text),
    fill: (key, text) => (fields[key] = text),
    letGo: () => leave(),
  });
  const leave = () => {
    if (focus === null) return;
    focus = null;
    drafts.commit();
  };
  const reading = (now) => (on, key) => kind.texts(now, on).find((one) => one.key === key)?.text ?? null;
  class Editor extends PageChanges {
    texts = { show: (_id, now, on, turned) => drafts.show(on, reading(now), turned), follow: (now, pageAfter) => drafts.follow(pageAfter, reading(now)) };
    finish() { drafts.commit(); }
    leave() { this.finish(); this.chosen = null; }
    lose() { this.chosen = null; }
    settle() {}
    render() {}
    say(text) { said = text; if (text !== "") told.push(text); }
  }
  const goTo = (on) => editor.show(shown, (turner = on));
  const editor = new Editor({ edits, goTo, moved: (on) => (turner = on) }, own, pages);
  shown = await edits.read("r");
  goTo(0);
  return {
    editor, edits, drafts, told, sent, fields, goTo, steps,
    /** What stands there now. */
    said: () => said,
    made: () => steps.at(-1),
    /** As the page with this name. */
    open: (id) => goTo(at(shown.made, id)),
    sight: () => shown.made.pages[turner].id,
    focus: () => focus,
    enter: (key) => (focus = key),
    leave,
    keys: (more) => {
      if (focus === null) return;
      editor.went();
      drafts.type(focus, (fields[focus] += more));
    },
    answer: async (fail) => {
      await tick();
      const next = asked.shift();
      if (fail) next.fail({ code: fail });
      else next.answer();
      await tick();
    },
    waits: () => asked.length,
  };
}

/** "Fotoseite einfügen" and a tick of "Seiten im Buch", as `review-parts.ts` does it. */
const insert = (r) => r.editor.change(insertPage, pagesNews(true));
const hide = (r, page) => r.editor.change((now) => hidePage(now, page, true), pagesNews(false));

test("title, text and place are typed, each for its page, and all are stored by turning", async () => {
  const r = await rig();
  r.open("c0");
  r.enter("title");
  r.keys(" am Meer");
  r.enter("text");
  r.keys(" Und mehr.");
  r.open("c0-p0");
  r.enter("place");
  r.keys(" von Musterstadt");
  r.open("c1-p0");
  for (let i = 0; i < 3; i++) await r.answer();
  assert.deepEqual(r.sent, [
    { chapter_title: { chapter: 0, title: "Titel 1 am Meer" } },
    { chapter_text: { chapter: 0, text: "Text 1. Und mehr." } },
    { place: { chapter: 0, page: 0, place: "Am Hafen von Musterstadt" } },
  ]);
  // The other page has its own.
  assert.equal(r.fields.place, "Am Hafen");
  assert.equal(await r.drafts.unstored(), null);
});

test("before a PDF and when Base is closed what is typed is waited for, and a text that failed is named with its page", async () => {
  const r = await rig();
  r.open("c1-p1");
  r.enter("place");
  r.keys("!");
  r.drafts.commit("all");
  let text = "waits";
  void r.edits.settled("r").then(() => r.drafts.unstored()).then((one) => (text = one));
  await tick();
  assert.equal(text, "waits");
  await r.answer("io");
  assert.equal(logic.textName(r.made(), text), "Ort (Kapitel 2, Fotoseite 2)");
  // It is still in its field, and the next try stores it.
  assert.equal(r.fields.place, "Am Hafen!");
  r.drafts.commit("all");
  await r.answer();
  assert.equal(await r.drafts.unstored(), null);
});

test("a page that is put in comes into sight; who types stays and finds all of it there", async () => {
  const idle = await rig();
  idle.open("c0-p0");
  void insert(idle);
  await idle.answer();
  assert.deepEqual([idle.sight(), idle.fields.place, idle.told], ["c0-a0", "", ["Eingefügt: Kapitel 1, Fotoseite 2."]]);

  const r = await rig();
  r.open("c0-p0");
  void insert(r);
  await tick();
  r.enter("place");
  r.keys(" von");
  await r.answer();
  r.keys(" Musterstadt");
  assert.deepEqual([r.sight(), r.focus(), r.fields.place], ["c0-p0", "place", "Am Hafen von Musterstadt"]);
  r.drafts.commit();
  await r.answer();
  const place = (id) => r.made().pages[at(r.made(), id)].texts.find(({ what }) => what === "place").text;
  assert.deepEqual([place("c0-p0"), place("c0-a0")], ["Am Hafen von Musterstadt", ""]);
});

test("that a text was refused is not wiped by the page that is put in after it, and nobody is led away", async () => {
  const r = await rig();
  r.open("c0-p0");
  const count = r.made().pages.length;
  r.enter("place");
  r.keys("!");
  // The click on the button takes the focus from the field.
  r.leave();
  void insert(r);
  await r.answer("review_photo");
  await r.answer();
  assert.deepEqual([r.told, r.said()], [["failed review_photo"], "failed review_photo"]);
  assert.deepEqual([r.sight(), r.fields.place, r.made().pages.length], ["c0-p0", "Am Hafen!", count + 1]);
  // What is taken back is the page, not the text.
  assert.deepEqual([r.waits(), r.sent.length], [0, 2]);
  void r.editor.undo();
  await r.answer();
  assert.equal(r.made().pages.length, count);
});

test("a page is told when it is put in, and then what was refused behind it", async () => {
  const r = await rig();
  r.open("c0-p0");
  void insert(r);
  await tick();
  r.enter("place");
  r.keys("!");
  r.leave();
  await r.answer();
  assert.deepEqual(r.told, ["Eingefügt: Kapitel 1, Fotoseite 2."]);
  await r.answer("review_photo");
  assert.deepEqual([r.told.slice(1), r.said(), r.sight()], [["failed review_photo"], "failed review_photo", "c0-p0"]);
});

test("of quick clicks on the ticks the one that is refused is told, wherever it stands in the line", async () => {
  for (const refused of [0, 1, 2]) {
    const r = await rig();
    for (const page of ["numbers", "map", "closing"]) void hide(r, page);
    for (const i of [0, 1, 2]) await r.answer(i === refused ? "review_values_away" : undefined);
    assert.equal(r.said(), "failed review_values_away");
    assert.equal(r.told.length, refused + 1);
  }
});

test("of a page that is removed the next one takes the place, and nobody types on in its text", async () => {
  const r = await rig();
  r.open("c1-p0");
  void r.editor.change(removePage);
  await tick();
  r.enter("place");
  r.keys(" weg");
  await r.answer();
  r.keys(" und mehr");
  assert.deepEqual([r.sight(), r.focus(), r.fields.place, r.waits()], ["c1-p1", null, "Am Hafen", 0]);
  // What was typed for another page goes with that when it gets another number.
  assert.deepEqual(r.made().pages[at(r.made(), "c1-p1")].page, { photos: [1, 0] });
});

test("a text typed on a page behind is stored there though pages before it come and go", async () => {
  const r = await rig();
  r.open("c1-p0");
  void r.editor.change(removePage);
  await tick();
  r.open("c1-p1");
  r.enter("place");
  r.keys("!");
  r.drafts.commit();
  await r.answer();
  await r.answer();
  assert.deepEqual(r.sent[1], { place: { chapter: 1, page: 0, place: "Am Hafen!" } });
  assert.equal(r.sight(), "c1-p1");
});

test("the map hidden by its button makes room for the next page, and taken back it is shown again", async () => {
  const r = await rig();
  r.open("map");
  const here = at(r.made(), "map");
  void r.editor.change((now) => hidePage(now, "map", true));
  await r.answer();
  assert.equal(r.sight(), "c0");
  const before = r.made();
  void r.editor.undo();
  await r.answer();
  assert.deepEqual([r.sight(), at(before, "c0")], ["map", here]);
  assert.deepEqual(r.told, ["Zurückgenommen: ausgeblendete Seite"]);
});

test("after a change for a page that is not there any more the book is read again", async () => {
  const r = await rig();
  r.open("c1-p1");
  const before = r.made();
  // Somebody took the page out meanwhile, with another window of Base.
  void r.editor.change(removePage);
  await tick();
  r.steps.push(but(before, { "c1-p1": null }));
  await r.answer("review_not_in_book");
  assert.deepEqual([r.said(), r.sight(), r.waits()], ["failed review_not_in_book", "closing", 0]);
});

test("a title that is emptied comes back as it was proposed, a text stays empty", async () => {
  const r = await rig();
  r.open("c0");
  const write = async (key, text) => {
    r.editor.went();
    r.drafts.type(key, text);
    r.drafts.commit();
    await r.answer();
  };
  await write("title", "Anders");
  // The core puts the proposed one back for an empty one.
  await write("text", "");
  assert.deepEqual(r.sent[1], { chapter_text: { chapter: 0, text: "" } });
  r.drafts.put("title", logic.proposedText(r.made(), at(r.made(), "c0"), "title"));
  await r.answer();
  assert.deepEqual(r.sent[2], { chapter_title: { chapter: 0, title: null } });
  assert.deepEqual([r.fields.title, r.fields.text], ["Titel 1", ""]);
  assert.equal(logic.proposedText(r.made(), at(r.made(), "c0"), "text"), "Text 1.");
});
