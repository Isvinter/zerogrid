import test from "node:test";
import assert from "node:assert/strict";
import { at, but, closing, cover, madeOf, map, numbers, opener, photos, usual } from "./review-pages.mjs";

const logic = await import("../src/review-edit-logic.ts");
const pages = await import("../src/page-edit-logic.ts");
const { de } = await import("../src/i18n/de.ts");

const say = (key, values = {}) => de[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? ""));
logic.speakWith(say);
pages.speakWith(say, () => "de");
const { reviewKind: kind, pageActions, proposedText } = logic;

const on = (made, id) => pageActions(made, at(made, id));
/** The buttons of a page by their names, without those it does not have. */
const buttons = (made, id) => Object.entries(on(made, id)).filter(([name, is]) => name !== "hint" && is !== null && is !== false).map(([name]) => name);

// --- which buttons on which page -----------------------------------------------------------

test("each page has the buttons for what can be changed on it", () => {
  const made = usual();
  assert.deepEqual(buttons(made, "cover"), ["photo", "colour", "ticks"]);
  assert.deepEqual(buttons(made, "numbers"), ["photo", "hide"]);
  assert.deepEqual(buttons(made, "map"), ["hide"]);
  assert.deepEqual(buttons(made, "closing"), ["hide"]);
  assert.deepEqual(buttons(made, "c0"), ["photo", "colour", "insert", "rewrite"]);
  assert.deepEqual(buttons(made, "c0-p0"), ["count", "cut", "colour", "insert", "remove"]);
  assert.equal(on(made, "c0-p0").count, 2);
  assert.equal(on(made, "map").hide, "map");
  assert.equal(on(made, "c1").rewrite, 1);
});

test("a page that takes a photo says so, and one with a photo offers to exchange it", () => {
  const made = usual();
  assert.deepEqual([on(made, "cover").photo, on(made, "c0").photo], ["exchange", "exchange"]);
  assert.deepEqual([on(made, "c1").photo, on(made, "numbers").photo], ["choose", "choose"]);
  // On a page for photos they are on the page itself.
  assert.deepEqual([on(made, "c0-p0").photo, on(made, "map").photo], [null, null]);
});

test("a month has no text of its own, and so none to be written anew", () => {
  const month = opener(0, [], { texts: [{ what: "title", text: "Mai", own: false, proposed: "Mai", cut_off: false }] });
  assert.equal(on(madeOf(cover([]), month), "c0").rewrite, null);
});

test("a page is put back as it was proposed only if that is known and it is not so", () => {
  const as = (as_proposed) => pageActions(madeOf(cover([], { can: { as_proposed } })), 0).proposed;
  assert.deepEqual([as(true), as(false), as(null)], [false, true, false]);
});

test("the ticks are there for the pages the book has something for", () => {
  const made = { ...usual(), optional: [] };
  assert.equal(pageActions(made, 0).ticks, false);
});

test("only a page for photos can do without one of them", () => {
  const made = usual();
  const can = (id) => kind.canLeaveOut(made, at(made, id));
  assert.deepEqual(["cover", "numbers", "c0", "c0-p0"].map(can), [false, false, false, true]);
});

// --- what is sent -----------------------------------------------------------------------------

test("each change names its page as the core does", () => {
  const made = usual();
  const [first, second] = [at(made, "c0-p0"), at(made, "c1-p1")];
  assert.deepEqual(kind.put(made, second, 2, "x", "h"), { photo: { page: { photos: [1, 1] }, field: 2, with: "x", seen: "h" } });
  assert.deepEqual(kind.put(made, 0, 0, "x", "a"), { photo: { page: "cover", field: 0, with: "x", seen: "a" } });
  assert.deepEqual(kind.leaveOut(made, first, 1, "d"), { leave_out: { chapter: 0, page: 0, field: 1, seen: "d" } });
  assert.deepEqual(kind.crop("c", null), { crop: { photo: "c", crop: null } });
  assert.deepEqual(logic.countTo(made, second, 4), { count: { chapter: 1, page: 1, count: 4 } });
  assert.equal(logic.countTo(made, second, 3), null);
  assert.equal(logic.countTo(made, 0, 3), null);
  assert.deepEqual(logic.nextCut(made, first), { next_cut: { chapter: 0, page: 0 } });
  assert.deepEqual(logic.nextColour(made, second), { next_colour: { page: { photos: [1, 1] } } });
  assert.deepEqual(logic.removePage(made, second), { remove_page: { chapter: 1, page: 1 } });
  assert.deepEqual(logic.insertPage(made, second), { insert_page: { chapter: 1, after: 1 } });
  assert.deepEqual(logic.insertPage(made, at(made, "c1")), { insert_page: { chapter: 1, after: null } });
  assert.equal(logic.insertPage(made, 0), null);
});

test("the only page of a month is not removed, as the core says", () => {
  const made = madeOf(cover([]), photos(0, 0, ["a"], { can: { remove: false } }));
  assert.equal(pageActions(made, 1).remove, false);
  // It was asked for while there still was another one.
  assert.equal(logic.removePage(made, 1), null);
});

test("a second press is no change any more", () => {
  const made = usual();
  assert.deepEqual(logic.hidePage(made, "map", true), { hide: { page: "map", hidden: true } });
  assert.equal(logic.hidePage(made, "map", false), null);
  assert.equal(logic.asProposed(made, 0), null);
  const changed = madeOf(cover([], { can: { as_proposed: false } }));
  assert.deepEqual(logic.asProposed(changed, 0), { as_proposed: { page: "cover" } });
});

test("a text is the one of the book on the cover, else of its chapter or page", () => {
  const made = madeOf(cover([]), opener(0, []), photos(0, 0, ["a"]), photos(1, 0, ["b"], { title: "Mai" }));
  const write = (id, key, text) => kind.write(made, at(made, id), key, text);
  assert.deepEqual(write("cover", "title", "Unser Jahr"), { title: "Unser Jahr" });
  assert.deepEqual(write("cover", "below", ""), { below: "" });
  assert.deepEqual(write("c0", "title", "Am Meer"), { chapter_title: { chapter: 0, title: "Am Meer" } });
  assert.deepEqual(write("c0", "text", ""), { chapter_text: { chapter: 0, text: "" } });
  assert.deepEqual(write("c0-p0", "place", ""), { place: { chapter: 0, page: 0, place: "" } });
  // The first page of a month has its title.
  assert.deepEqual(write("c1-p0", "title", "Wonnemonat"), { chapter_title: { chapter: 1, title: "Wonnemonat" } });
  // What was proposed is none of one's own, whoever typed it: so it goes on with the photos.
  assert.deepEqual(write("c0", "title", "Titel 1"), { chapter_title: { chapter: 0, title: null } });
  assert.deepEqual(write("c0", "text", "Text 1."), { chapter_text: { chapter: 0, text: null } });
  assert.deepEqual(write("c0-p0", "place", "Am Hafen"), { place: { chapter: 0, page: 0, place: null } });
});

test("the proposed text is offered for one's own only", () => {
  const made = madeOf(cover([]), photos(0, 0, ["a"], { place: "Am Kai", own: true }), photos(0, 1, ["b"]));
  assert.equal(proposedText(made, 1, "place"), "Am Hafen");
  assert.equal(proposedText(made, 2, "place"), null);
  // There is none of that name.
  assert.equal(proposedText(made, 1, "title"), null);
  const lost = madeOf(cover([], { texts: [{ what: "title", text: "x", own: true, proposed: null, cut_off: false }] }));
  assert.equal(proposedText(lost, 0, "title"), null);
  // An empty one is one, too.
  const silent = madeOf(cover([], { texts: [{ what: "below", text: "x", own: true, proposed: "", cut_off: false }] }));
  assert.equal(proposedText(silent, 0, "below"), "");
});

// --- the page in sight, and what is chosen, after a change ----------------------------------------

test("a page is found again by its name that lasts", () => {
  const made = usual();
  const less = but(made, { "c1-p0": null, "c1-p1": [photos(1, 0, ["f", "g", "h"], { id: "c1-p1" })] });
  assert.equal(kind.pageAfter(made, less, at(made, "c1-p1")), at(made, "c1-p1") - 1);
  assert.equal(kind.pageAfter(made, less, at(made, "c1-p0")), null);
  const more = but(made, { "c0-p0": [photos(0, 0, ["c", "d"]), photos(0, 1, [null], { id: "c0-a0" })] });
  assert.equal(kind.pageAfter(made, more, at(made, "c0-p0")), at(made, "c0-p0"));
  assert.equal(kind.pageAfter(made, more, at(made, "closing")), at(made, "closing") + 1);
  assert.equal(kind.pageAfter(made, more, 99), null);
});

test("the choice goes with its photo when the page gets another number", () => {
  const made = usual();
  const on = at(made, "c1-p1");
  const less = but(made, { "c1-p0": null, "c1-p1": [photos(1, 0, ["h", "f", "g"], { id: "c1-p1" })] });
  assert.deepEqual(pages.followed(kind, made, less, { at: on, key: "photo:g" }), { at: on - 1, key: "photo:g" });
  // Changed for one of another page the choice stays at its place.
  const swapped = but(made, { "c0-p0": [photos(0, 0, ["f", "d"])], "c1-p1": [photos(1, 1, ["c", "g", "h"])] });
  assert.deepEqual(pages.followed(kind, made, swapped, { at: on, key: "photo:f" }), { at: on, key: "photo:c" });
});

test("a page without a field takes a photo, which is chosen then", () => {
  const made = usual();
  const on = at(made, "c1");
  assert.equal(pages.isThere(kind, made, on, "empty:0"), true);
  // There is nothing to click on the page itself.
  assert.deepEqual(pages.spotsOn(kind, { entry: { id: "r" }, undo: false, made }, on).spots, []);
  assert.equal(pages.photoActions(kind, made, on, "empty:0").other, "choose");
  assert.equal(pages.photoActions(kind, made, on, "empty:0").out, false);
  assert.deepEqual(pages.exchange(kind, made, on, "empty:0", "x"), { photo: { page: { opener: 1 }, field: 0, with: "x", seen: null } });
  const filled = but(made, { c1: [opener(1, ["x"])] });
  assert.deepEqual(pages.followed(kind, made, filled, { at: on, key: "empty:0" }, "x"), { at: on, key: "photo:x" });
  assert.deepEqual(pages.followed(kind, filled, made, { at: on, key: "photo:x" }), { at: on, key: "empty:0" });
  // The map takes none.
  assert.equal(pages.isThere(kind, made, at(made, "map"), "empty:0"), false);
});

// --- what "Rückgängig" took back, and where that is seen ---------------------------------------------

const undone = (before, after, on) => pages.undoneText(after, pages.whatChanged(kind, before, after, on), on);

test("taken back is told what it was, and on which page", () => {
  const made = usual();
  const here = at(made, "c1-p1");
  const told = (changes, on = here) => undone(but(made, changes), made, on);
  assert.equal(told({ "c1-p1": [photos(1, 1, ["f", "g", "h"], { place: "Am Kai", own: true })] }), "Zurückgenommen: Ort");
  assert.equal(told({ "c1-p1": [photos(1, 1, ["f", "g", "h"], { place: "Am Kai", own: true })] }, 0), "Zurückgenommen: Ort (Kapitel 2, Fotoseite 2)");
  const text = (what, its) => ({ texts: opener(0, []).texts.map((one) => (one.what === what ? { ...one, text: its, own: true } : one)) });
  assert.equal(told({ c0: [opener(0, ["b"], text("text", "Neu."))] }), "Zurückgenommen: Text (Kapitel 1, Anfang)");
  assert.equal(told({ c0: [opener(0, ["b"], text("title", "Neu"))] }), "Zurückgenommen: Titel (Kapitel 1, Anfang)");
  const named = cover(["a"]);
  named.texts[1] = { ...named.texts[1], text: "Emma und Paul" };
  assert.equal(told({ cover: [named] }, 0), "Zurückgenommen: Zeile darunter");
  assert.equal(undone(made, made, 0), "Zurückgenommen.");
});

test("another photo brings another place with it: taken back was the photo", () => {
  const made = usual();
  const before = but(made, { "c1-p1": [photos(1, 1, ["x", "g", "h"], { place: "Am Joch" })] });
  assert.equal(undone(before, made, at(made, "c1-p1")), "Zurückgenommen: Foto");
});

test("a page that came or went is named, and led to where it is or was", () => {
  const made = usual();
  const what = (before, after) => kind.changed(before, after);
  const less = but(made, { "c1-p1": null });
  assert.deepEqual(what(less, made), { what: "entfernte Fotoseite", at: at(made, "c1-p1") });
  assert.deepEqual(what(made, less), { what: "eingefügte Fotoseite", at: at(made, "c1-p1") });
  const hidden = but(made, { map: null });
  assert.deepEqual(what(hidden, made), { what: "ausgeblendete Seite", at: at(made, "map") });
  // Shown again it was with the tick beside the cover: who undoes it stays there.
  assert.deepEqual(what(made, hidden), { what: "eingeblendete Seite „Das Jahr auf der Karte“" });
  // The last page of the book that goes.
  const short = madeOf(cover([]), opener(0, []));
  assert.equal(what(madeOf(cover([]), opener(0, []), photos(0, 0, [null])), short).at, 1);
});

test("what was made of the pages is told, also where to find a hidden one again", () => {
  const made = usual();
  const { pagesText } = logic;
  assert.equal(pagesText(made, but(made, { "c0-p0": null }), 4), "Entfernt: Kapitel 1, Fotoseite 1.");
  assert.equal(pagesText(but(made, { "c0-p0": null }), made, 4), "Eingefügt: Kapitel 1, Fotoseite 1.");
  assert.equal(pagesText(made, but(made, { map: null }), 2), "Ausgeblendet: Das Jahr auf der Karte. Neben dem Deckblatt lässt sich die Seite wieder einblenden.");
  // There the tick is at hand.
  assert.equal(pagesText(made, but(made, { map: null }), 0), "Ausgeblendet: Das Jahr auf der Karte.");
  assert.equal(pagesText(but(made, { map: null }), made, 0), "Eingeblendet: Das Jahr auf der Karte.");
  // It was not made, which is told already.
  assert.equal(pagesText(made, made, 0), "");
});

// --- the photos to choose from -----------------------------------------------------------------------

test("the lists are called after what is in them", () => {
  const made = usual();
  const heads = (id) => kind.lists.map(({ head }) => head(made, at(made, id)));
  assert.deepEqual(heads("c0-p0"), ["Vorauswahl", "Aus diesem Kapitel"]);
  assert.equal(heads("cover")[0], "Fotos aus dem Rückblick");
  assert.match(kind.noOther(made, at(made, "c0")), /Kapitel/);
  assert.match(kind.noOther(made, at(made, "numbers")), /Rückblick/);
});

test("in the preselection of a page those come first that stand nowhere yet", () => {
  const one = (photo, page) => ({ photo, taken: null, picture: {}, at: page && { page, field: 0 } });
  const offer = { kept: [one("a", "cover"), one("b", null), one("c", { opener: 0 }), one("d", null)], chapter: [one("e", null)] };
  const made = usual();
  const names = (id) => logic.listsOf(offer, made, at(made, id)).kept.map(({ photo }) => photo).join("");
  assert.equal(names("c0-p0"), "bdac");
  assert.equal(names("cover"), "abcd");
});

test("the tile of a photo says where it stands", () => {
  const made = usual();
  const here = at(made, "c1-p1");
  const mark = (photo) => pages.markOf(kind, made, photo, here, "photo:f");
  assert.deepEqual(mark("f"), { short: "gewählt", long: "" });
  assert.deepEqual(mark("g"), { short: "diese Seite", long: "steht auf dieser Seite" });
  assert.deepEqual(mark("c"), { short: "Kapitel 1", long: "steht auf Kapitel 1, Fotoseite 1" });
  assert.deepEqual(mark("a"), { short: "Deckblatt", long: "steht auf dem Deckblatt" });
  assert.equal(mark("x"), null);
});

// --- a text written anew ------------------------------------------------------------------------------

const writing = (rewrite, more = {}) => logic.writing(rewrite, { lock: "", why: "", unchecked: false, ...more });

test("before it is asked the wish is explained, or why the model cannot write", () => {
  assert.deepEqual(writing(undefined), { says: de["reviews.write.about"], buttons: "ask", can: true, room: null, text: null });
  const locked = writing(undefined, { lock: "Kein Modell." });
  assert.deepEqual([locked.says, locked.can], ["Kein Modell.", false]);
});

test("while the model writes there is room for the proposal, and it can be stopped once", () => {
  const writes = writing({ state: "writes" });
  assert.deepEqual([writes.buttons, writes.can, writes.room, writes.text], ["stop", true, de["reviews.write.coming"], null]);
  const stopping = writing({ state: "writes", stopping: true });
  assert.deepEqual([stopping.buttons, stopping.can, stopping.says], ["stop", false, de["reviews.write.stopping"]]);
});

test("a proposal waits for its answer, and says if nobody checked it for places near home", () => {
  const ready = writing({ state: "proposal", text: "Neu." });
  assert.deepEqual([ready.buttons, ready.text, ready.says], ["take", "Neu.", de["reviews.write.ready"]]);
  const unchecked = writing({ state: "proposal", text: "Neu." }, { unchecked: true });
  assert.deepEqual([unchecked.buttons, unchecked.text, unchecked.says], ["take", "Neu.", de["reviews.text.home_unchecked"]]);
});

test("without a new text the old one stays, and the room with it: nothing moves by itself", () => {
  for (const [rewrite, says, more] of [
    [{ state: "nothing" }, de["reviews.write.nothing"]],
    [{ state: "stopped" }, de["error.review_rewrite_stopped"]],
    [{ state: "failed", error: {} }, "Das Modell antwortet nicht.", { why: "Das Modell antwortet nicht." }],
  ]) {
    const shown = writing(rewrite, more);
    assert.deepEqual([shown.says, shown.buttons, shown.can, shown.room], [says, "ask", true, de["reviews.write.none"]]);
  }
});

test("the beginning of a chapter is found by its number", () => {
  const made = usual();
  assert.equal(logic.openerOf(made, 1), at(made, "c1"));
  assert.equal(logic.openerOf(made, 7), null);
});

test("the text that holds up a PDF is named with its page", () => {
  const made = usual();
  assert.equal(logic.textName(made, { at: at(made, "c0"), key: "text" }), "Text (Kapitel 1, Anfang)");
  assert.equal(logic.textName(made, { at: 0, key: "below" }), "Zeile darunter (Deckblatt)");
});

test("none of the new texts says du", () => {
  for (const [key, text] of Object.entries(de)) {
    if (key.startsWith("reviews.edit") || key.startsWith("reviews.write") || key.startsWith("reviews.photo") || key.startsWith("reviews.copy")) {
      assert.doesNotMatch(text, /\b([Dd]u|[Dd]ein\w*|[Dd]ir|[Dd]ich|[Ss]chau|[Vv]ersuch es)\b/, key);
    }
  }
});

// Used above only for some pages.
test("numbers, map and closing are pages without texts", () => {
  const made = madeOf(cover([]), numbers(["x"]), map(), closing());
  assert.deepEqual([1, 2, 3].map((page) => kind.texts(made, page)), [[], [], []]);
  assert.equal(pageActions(made, 1).photo, "exchange");
});
