import test from "node:test";
import assert from "node:assert/strict";

const {
  askTidy, factsLine, FOLDER_CODES, FolderList, folderName, isWaiting, leftOutLine, missingLine, moreLine, nothingToTidy, othersRead, problemLine,
  readingLine, removeQuestion, rowLine, rowProblem, shortPath, speakWith, spoken, tidied, tidyQuestion, UnreadableFiles,
} = await import("../src/folders-logic.ts");
const { de } = await import("../src/i18n/de.ts");

speakWith((key, values = {}) => de[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? "")), () => "de");

const NOW = new Date(2026, 11, 28, 18, 0).getTime();
const TODAY = new Date(2026, 11, 28, 14, 5).getTime();
const none = { videos: 0, raw: 0, links: 0, unreadable: 0 };
const folder = (more = {}) => ({
  id: "a", path: "/media/platte/Urlaub", photos: 12340, missing: 0, left_out: none, read_at_ms: TODAY, away: false, reading: null, ...more,
});

test("a folder says how many photos it has and when it was read", () => {
  assert.equal(factsLine(folder(), NOW), "12.340 Fotos · zuletzt eingelesen heute 14:05");
  assert.equal(factsLine(folder({ photos: 1 }), NOW), "1 Foto · zuletzt eingelesen heute 14:05");
  assert.equal(factsLine(folder({ photos: 0 }), NOW), "Keine Fotos · zuletzt eingelesen heute 14:05");
  const yesterday = new Date(2026, 11, 27, 9, 12).getTime();
  assert.equal(factsLine(folder({ read_at_ms: yesterday }), NOW), "12.340 Fotos · zuletzt eingelesen gestern 09:12");
  const before = new Date(2026, 11, 3, 9, 12).getTime();
  assert.equal(factsLine(folder({ read_at_ms: before }), NOW), "12.340 Fotos · zuletzt eingelesen am 03.12.2026");
});

test("yesterday is the day before, also when the clock changes and in a new year", () => {
  const at = (...parts) => new Date(...parts).getTime();
  const line = (read, now) => factsLine(folder({ read_at_ms: read }), now);
  assert.match(line(at(2026, 9, 24, 23, 30), at(2026, 9, 25, 23, 45)), /gestern 23:30$/);
  assert.match(line(at(2026, 11, 31, 23, 59), at(2027, 0, 1, 0, 1)), /gestern 23:59$/);
});

test("a folder that was not read to the end says so, but not while it is read", () => {
  assert.equal(factsLine(folder({ photos: 300, read_at_ms: null }), NOW), "300 Fotos · noch nicht zu Ende eingelesen");
  const reading = { done: 1, total: 2 };
  assert.equal(factsLine(folder({ photos: 300, read_at_ms: null, reading }), NOW), "300 Fotos");
  assert.equal(factsLine(folder({ photos: 0, read_at_ms: null, reading }), NOW), "");
});

test("what was left out is named, zeros are not; what cannot be read is apart, for its button", () => {
  assert.deepEqual(leftOutLine(none), { text: "", unreadable: "" });
  assert.deepEqual(leftOutLine({ videos: 210, raw: 35, links: 0, unreadable: 4 }), {
    text: "Ausgelassen: 210 Videos, 35 RAW-Dateien, ",
    unreadable: "4 nicht lesbar",
  });
  assert.deepEqual(leftOutLine({ ...none, unreadable: 1200 }), { text: "Ausgelassen: ", unreadable: "1.200 nicht lesbar" });
  assert.deepEqual(leftOutLine({ videos: 1, raw: 1, links: 1, unreadable: 0 }), {
    text: "Ausgelassen: 1 Video, 1 RAW-Datei, 1 Verknüpfung",
    unreadable: "",
  });
  assert.equal(leftOutLine({ ...none, videos: 1200, links: 2 }).text, "Ausgelassen: 1.200 Videos, 2 Verknüpfungen");
});

test("files that are not listed are counted", () => {
  assert.equal(moreLine(4, 4), "");
  assert.equal(moreLine(620, 500), "und 120 weitere");
  assert.equal(moreLine(2500, 500), "und 2.000 weitere");
  // The number on the card may be older than the list.
  assert.equal(moreLine(3, 4), "");
  assert.equal(moreLine(4, 0), "Welche es sind, weiß Base erst nach dem nächsten Einlesen.");
});

test("missing photos are counted only where tidying would take them", () => {
  assert.equal(missingLine(folder()), "");
  assert.equal(missingLine(folder({ missing: 1 })), "1 Foto fehlt");
  assert.equal(missingLine(folder({ missing: 1700 })), "1.700 Fotos fehlen");
  assert.equal(missingLine(folder({ missing: 17, away: true })), "");
  assert.equal(missingLine(folder({ missing: 17, read_at_ms: null })), "");
});

test("the question before tidying names the number and warns of a disk that is not connected", () => {
  const end =
    "Benannte Personen und bestätigte Gesichter bleiben erhalten. Die Fotos selbst bleiben, wo sie sind. Liegen sie auf einer Platte, die gerade nicht angeschlossen ist, schließ sie zuerst an.";
  const many = (n) => `Base vergisst, was es über ${n} fehlende Fotos weiß, auch wie sie eingeordnet sind. ${end}`;
  const one = `Base vergisst, was es über 1 fehlendes Foto weiß, auch wie es eingeordnet ist. ${end}`;
  const others = [folder({ id: "b", missing: 5, away: true }), folder({ id: "c" })];
  // The number is that of the core: the sum of `missing` can be more.
  assert.equal(tidyQuestion([folder({ missing: 1700 }), ...others], 1695), `„/media/platte/Urlaub“ aufräumen? ${many("1.695")}`);
  assert.equal(tidyQuestion([folder({ missing: 1 })], 1), `„/media/platte/Urlaub“ aufräumen? ${one}`);
  // The command tidies all folders.
  const two = [folder({ missing: 12 }), folder({ id: "b", missing: 5 })];
  assert.equal(tidyQuestion(two, 14), `Alle Ordner aufräumen? ${many(14)}`);
  assert.equal(tidyQuestion(two, 1), `Alle Ordner aufräumen? ${one}`);
  assert.equal(tidied(1), "Base hat 1 Foto vergessen.");
  assert.equal(tidied(1205), "Base hat 1.205 Fotos vergessen.");
});

test("without anything to tidy it says why, if photos are missing all the same", () => {
  assert.equal(nothingToTidy([folder()]), "Es gibt nichts aufzuräumen.");
  assert.equal(
    nothingToTidy([folder({ missing: 1 }), folder({ id: "b", away: true })]),
    "Base behält, was fehlt: Es gehört auch zu einem Ordner, der nicht angeschlossen oder noch nicht neu eingelesen ist.",
  );
});

test("the question before removing says what goes and what stays, with the missing photos", () => {
  const begin = "„/media/platte/Urlaub“ entfernen? Base vergisst den Ordner";
  const end = "Hast du Fotos von hier in einen anderen Ordner verschoben, lies den zuerst neu ein. Benannte Personen und bestätigte Gesichter bleiben erhalten. Die Fotos selbst bleiben, wo sie sind.";
  const many = (n) => `${begin} und was es über seine ${n} Fotos weiß, auch wie sie eingeordnet sind, außer sie liegen noch in einem anderen Ordner. ${end}`;
  assert.equal(removeQuestion(folder()), many("12.340"));
  assert.equal(removeQuestion(folder({ photos: 0, missing: 300 })), many(300));
  assert.equal(removeQuestion(folder({ photos: 5, missing: 2, away: true })), many(7));
  assert.equal(
    removeQuestion(folder({ photos: 1 })),
    `${begin} und was es über sein Foto weiß, auch wie es eingeordnet ist, außer es liegt noch in einem anderen Ordner. ${end}`,
  );
  // Of none nothing can be lost.
  assert.equal(removeQuestion(folder({ photos: 0 })), `${begin}. Die Fotos selbst bleiben, wo sie sind.`);
});

test("a folder cannot be removed while another one is read or waits", () => {
  const reads = folder({ id: "b", reading: { done: 0, total: 0 } });
  assert.equal(othersRead(folder(), [folder(), folder({ id: "c" })]), false);
  assert.equal(othersRead(folder(), [folder(), reads]), true);
  assert.equal(othersRead(reads, [folder(), reads]), false);
  // The code says what is so, not what was wanted.
  assert.doesNotMatch(problemLine("library_reading"), /[Rr]äum/);
});

test("two folders of the same name are told apart in the questions", () => {
  assert.match(removeQuestion(folder({ path: "/a/Fotos" })), /„\/a\/Fotos“/);
  assert.match(removeQuestion(folder({ path: `/a/${"lang/".repeat(20)}b/Fotos` })), /„…\/.*\/b\/Fotos“/);
});

/** Answers `count` and `confirm` in turn, and notes what was asked. */
function tidying(counts, answers, stays = () => true) {
  const asked = [];
  const core = {
    count: async () => counts.shift(),
    confirm: async (n) => (asked.push(n), answers.shift()),
    here: stays,
  };
  return { asked, wanted: askTidy(core) };
}

test("tidying is asked for again if the number is another one after the yes", async () => {
  const same = tidying([5, 5], [true]);
  assert.deepEqual([await same.wanted, same.asked], ["yes", [5]]);
  const other = tidying([5, 9, 9], [true, true]);
  assert.deepEqual([await other.wanted, other.asked], ["yes", [5, 9]]);
  const no = tidying([5, 9], [true, false]);
  assert.deepEqual([await no.wanted, no.asked], ["no", [5, 9]]);
  const gone = tidying([5, 0], [true]);
  assert.deepEqual([await gone.wanted, gone.asked], ["nothing", [5]]);
  const none = tidying([0], []);
  assert.deepEqual([await none.wanted, none.asked], ["nothing", []]);
});

test("tidying is given up when another account is open", async () => {
  let open = true;
  const core = { count: async () => 5, confirm: async () => ((open = false), true), here: () => open };
  assert.equal(await askTidy(core), "no");
});

test("a reading says how far it is", () => {
  assert.equal(readingLine({ done: 0, total: 0 }), "Sucht nach neuen Fotos …");
  assert.equal(readingLine({ done: 1200, total: 30000 }), "Liest ein: 1.200 von 30.000");
});

test("a folder waits while another one is read", () => {
  const at = (id, done, total) => folder({ id, reading: { done, total } });
  const [first, next] = [at("a", 3, 9), at("b", 0, 0)];
  assert.deepEqual([isWaiting(first, [first, next]), isWaiting(next, [first, next])], [false, true]);
  // Which of them is looked through is not known.
  const other = at("a", 0, 0);
  assert.equal(isWaiting(next, [other, next]), false);
  assert.equal(isWaiting(folder(), [first, folder()]), false);
  // Told of, it is.
  assert.deepEqual([isWaiting(next, [other, next], "a"), isWaiting(other, [other, next], "a")], [true, false]);
  // What was told is over by now.
  assert.equal(isWaiting(next, [folder({ id: "a" }), next], "a"), false);
  assert.equal(isWaiting(next, [next], "a"), false);
});

test("a path keeps its end", () => {
  assert.equal(folderName("/media/platte/Urlaub/"), "Urlaub");
  assert.equal(folderName("/"), "/");
  assert.equal(shortPath("/media/platte/Urlaub", 40), "/media/platte/Urlaub");
  assert.equal(shortPath("/media/jemand/Große Platte/Bilder/Familie/Urlaub", 30), "…/Bilder/Familie/Urlaub");
  // A single long name is cut itself, not in the middle of a character.
  assert.equal(shortPath(`/a/${"x".repeat(50)}`, 10), `…${"x".repeat(9)}`);
  assert.equal(shortPath(`/a/${"😀".repeat(50)}`, 10), `…${"😀".repeat(9)}`);
});

test("the row of the settings", () => {
  assert.equal(rowLine([]), "Noch keine Fotoordner");
  assert.equal(rowLine([folder()]), "1 Ordner");
  assert.equal(rowLine([folder(), folder({ id: "b", away: true })]), "2 Ordner, 1 nicht angeschlossen");
  assert.equal(rowLine([folder(), folder({ id: "b", reading: { done: 0, total: 0 } })]), "Wird eingelesen …");
});

test("the row says so if the list cannot be read, but nothing without an account", () => {
  assert.equal(rowProblem("library_broken"), "Nicht lesbar");
  assert.equal(rowProblem("storage"), "Nicht lesbar");
  assert.equal(rowProblem("not_signed_in"), "");
});

test("what to do is said where a folder is away or lies in another one", () => {
  assert.equal(de["folders.away"], "Nicht angeschlossen – Base hat sich alles gemerkt. Schließ die Platte an und wähle „Neu einlesen“.");
  assert.match(problemLine("folder_nested"), /„Ort ändern“.*bleibt alles erhalten/);
  // The names of the buttons.
  assert.equal(de["folders.read"], "Neu einlesen");
  assert.equal(de["folders.move"], "Ort ändern");
});

test("every code has a German text", () => {
  for (const code of ["library_newer", "library_broken", "library_unavailable", "library_left", "library_reading", "folder_moved", "folder_nested", "folder_missing", "folder_unreadable", "in_data_folder"]) {
    assert.ok(FOLDER_CODES.includes(code), code);
    assert.equal(problemLine(code), de[`error.${code}`]);
    assert.ok(de[`error.${code}`]?.length > 20, code);
  }
  for (const code of ["storage", "unknown", "whatever"]) assert.equal(problemLine(code), de["folders.problem.other"]);
});

test("only begin and end of a reading are said", () => {
  const seen = (folders, problems = {}, over = []) => ({ folders, problems, over });
  const reading = (done) => folder({ reading: { done, total: 9 }, read_at_ms: null });
  assert.equal(spoken(null, seen([reading(0)])), "");
  assert.equal(spoken(seen([folder()]), seen([reading(0)])), "Base liest „Urlaub“ ein.");
  assert.equal(spoken(seen([]), seen([reading(0)])), "Base liest „Urlaub“ ein.");
  assert.equal(spoken(seen([reading(1)]), seen([reading(5)])), "");
  assert.equal(spoken(seen([reading(5)]), seen([folder()])), "„Urlaub“ ist eingelesen: 12.340 Fotos.");
  assert.equal(spoken(seen([reading(5)]), seen([folder({ read_at_ms: null })])), "Einlesen von „Urlaub“ angehalten.");
  assert.equal(spoken(seen([reading(5)]), seen([folder({ away: true })])), "„Urlaub“ ist nicht angeschlossen.");
  assert.equal(spoken(seen([reading(5)]), seen([folder()], { a: "storage" })), `„Urlaub“: ${de["folders.problem.other"]}`);
  assert.equal(spoken(seen([reading(5)]), seen([])), "");
  // So short that no list had it as being read; without a word a click would seem to do nothing.
  const away = folder({ away: true });
  assert.equal(spoken(seen([away]), seen([away], {}, ["a"])), "„Urlaub“ ist nicht angeschlossen.");
  assert.equal(spoken(seen([folder()]), seen([folder({ read_at_ms: NOW })], {}, ["a"])), "„Urlaub“ ist eingelesen: 12.340 Fotos.");
  assert.equal(spoken(seen([folder()]), seen([folder()])), "");
});

// --- the list and the events -------------------------------------------------

function fakeCore() {
  const answers = [];
  return { answers, list: () => new Promise((resolve, reject) => answers.push({ resolve, reject })) };
}
const settle = () => new Promise((resolve) => setTimeout(resolve, 1));

async function filled(folders) {
  const core = fakeCore();
  let draws = 0;
  const list = new FolderList(core.list, () => draws++);
  const read = list.refresh();
  core.answers[0].resolve(folders);
  await read;
  return { core, list, draws: () => draws };
}

test("progress moves a folder that is being read without asking again", async () => {
  const { core, list } = await filled([folder({ reading: { done: 0, total: 0 } })]);
  list.told({ folder: "a", done: 3, total: 9 });
  assert.deepEqual(list.folders[0].reading, { done: 3, total: 9 });
  assert.equal(core.answers.length, 1);
});

test("progress of a folder nobody reads is not believed: the list decides", async () => {
  const { core, list } = await filled([folder()]);
  list.told({ folder: "a", done: 3, total: 9 });
  assert.equal(list.folders[0].reading, null);
  assert.equal(core.answers.length, 2);
  core.answers[1].resolve([folder()]);
  await settle();
  // Nor of one that is gone.
  list.told({ folder: "gone", done: 3, total: 9 });
  core.answers[2].resolve([folder()]);
  await settle();
  assert.deepEqual(list.folders, [folder()]);
});

test("an end while the list is read has it read once more", async () => {
  const { core, list } = await filled([folder({ reading: { done: 0, total: 9 } })]);
  const read = list.refresh();
  list.told({ folder: "a", over: true });
  list.told({ folder: "a", over: true });
  assert.equal(core.answers.length, 2);
  core.answers[1].resolve([folder({ reading: { done: 8, total: 9 } })]);
  await settle();
  assert.equal(core.answers.length, 3);
  core.answers[2].resolve([folder()]);
  await read;
  assert.equal(list.folders[0].reading, null);
  assert.equal(core.answers.length, 3);
  assert.deepEqual(list.over, ["a"]);
  const next = list.refresh();
  core.answers[3].resolve([folder()]);
  await next;
  assert.deepEqual(list.over, []);
});

test("the problem of a reading stays until the next one, and goes with its folder", async () => {
  const { core, list } = await filled([folder({ reading: { done: 0, total: 9 } })]);
  list.told({ folder: "a", over: true, problem: "storage" });
  core.answers[1].resolve([folder()]);
  await settle();
  assert.deepEqual(list.problems, { a: "storage" });
  const again = list.refresh();
  core.answers[2].resolve([folder({ reading: { done: 0, total: 0 } })]);
  await again;
  assert.deepEqual(list.problems, {});
});

test("why the list cannot be read is kept, until it can", async () => {
  const { core, list } = await filled([folder()]);
  const read = list.refresh();
  core.answers[1].reject({ code: "library_broken", message: "" });
  await read;
  assert.equal(list.failed, "library_broken");
  assert.deepEqual(list.folders, []);
  const again = list.refresh();
  core.answers[2].resolve([folder()]);
  await again;
  assert.equal(list.failed, null);
});

test("nothing of the last account comes after a reset", async () => {
  const { core, list } = await filled([folder()]);
  const late = list.refresh();
  const before = list.account;
  list.reset();
  assert.notEqual(list.account, before);
  assert.equal(list.folders, null);
  const now = list.refresh();
  core.answers[2].resolve([]);
  await now;
  core.answers[1].resolve([folder()]);
  await late;
  assert.deepEqual(list.folders, []);
});

// --- the files that cannot be read ------------------------------------------

function files() {
  const { answers, list } = fakeCore();
  const failed = [];
  return { answers, failed, shown: new UnreadableFiles(list, () => undefined, (e) => failed.push(e)) };
}

test("the files are read when they are opened, and again after a reading", async () => {
  const { answers, shown } = files();
  shown.again();
  assert.equal(answers.length, 0);
  shown.toggle();
  assert.deepEqual([shown.open, shown.files], [true, null]);
  answers[0].resolve(["a.jpg"]);
  await settle();
  assert.deepEqual(shown.files, ["a.jpg"]);
  shown.again();
  // The old ones stay until the new ones are there.
  assert.deepEqual(shown.files, ["a.jpg"]);
  answers[1].resolve(["b.jpg"]);
  await settle();
  assert.deepEqual(shown.files, ["b.jpg"]);
  shown.toggle();
  assert.deepEqual([shown.open, shown.files], [false, null]);
});

test("an answer that is late, or for a folder that is gone, is dropped", async () => {
  const { answers, failed, shown } = files();
  shown.toggle();
  shown.again();
  answers[1].resolve(["new.jpg"]);
  await settle();
  answers[0].resolve(["old.jpg"]);
  await settle();
  assert.deepEqual(shown.files, ["new.jpg"]);
  shown.again();
  shown.close();
  answers[2].reject({ code: "not_found", message: "" });
  await settle();
  assert.deepEqual([shown.open, shown.files, failed.length], [false, null, 0]);
});

test("files that cannot be asked for close again and say why", async () => {
  const { answers, failed, shown } = files();
  shown.toggle();
  answers[0].reject({ code: "storage", message: "" });
  await settle();
  assert.deepEqual([shown.open, failed[0].code], [false, "storage"]);
});

test("the folder that is read is the one told of last, until it is over or another account is open", () => {
  const list = new FolderList(() => new Promise(() => undefined), () => undefined);
  assert.equal(list.now, null);
  list.told({ folder: "a", done: 0, total: 0 });
  assert.equal(list.now, "a");
  list.told({ folder: "b", over: true });
  assert.equal(list.now, "a");
  list.told({ folder: "a", over: true });
  assert.equal(list.now, null);
  // Also out of sight, without asking for the list.
  list.hear({ folder: "b", done: 0, total: 0 });
  assert.equal(list.now, "b");
  list.reset();
  assert.equal(list.now, null);
});
