import test from "node:test";
import assert from "node:assert/strict";

const { FolderPhotos, folderHits, folderQuery, labelsOf, pinsOf, speakWith, tourPhotos } = await import("../src/tour-photos.ts");
const { de } = await import("../src/i18n/de.ts");

const HOUR = 3_600_000;
const MINUTE = 60_000;
/** 11:05 is `at(11, 5)`, whatever the time zone of this computer. */
const at = (hour, minute = 0) => hour * HOUR + minute * MINUTE;
const clock = (ms) => new Date(ms).toISOString().slice(11, 16);
speakWith((key, values = {}) => de[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? "")), clock);

/** A photo or note of the tour itself. */
const own = (id, time_ms, { lat = null, lon = null, section = null, file_state = "here", kind = "photo" } = {}) => ({
  record: { id, kind, time_ms, lat, lon, original_name: `${id}.jpg` },
  section,
  file_state,
});
/** A photo of a folder that was taken on the tour. */
const folder = (id, time_ms, { lat = 47.5, lon = 11.1, section = 0 } = {}) => ({ id, time_ms, lat, lon, section });
const tour = (media, sections = [], line = []) => ({ record: { id: "seeweg" }, media, sections, line });
const ids = (photos) => photos.map(({ id }) => id);

/** The photos of folders, with questions that are answered by hand. */
function asking() {
  const asked = [];
  const logged = [];
  let changes = 0;
  const photos = new FolderPhotos(
    (track) => new Promise((answer, fail) => asked.push({ track, answer, fail })),
    () => changes++,
    (code) => logged.push(code),
  );
  return { photos, asked, logged, changes: () => changes };
}
const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

test("own_and_folder_photos_stand_by_time", () => {
  const detail = tour([own("b", at(12)), own("undated", null), own("note", at(9), { kind: "text" }), own("a", at(10))]);
  const shown = tourPhotos(detail, [folder("x", at(9, 30)), folder("y", at(11)), folder("z", at(13))]);
  assert.deepEqual(ids(shown), ["x", "a", "y", "b", "z", "undated"]);
  assert.deepEqual(shown.map((photo) => photo.folder), [true, false, true, false, true, false]);
  assert.deepEqual(shown[2], {
    id: "y", folder: true, time_ms: at(11), lat: 47.5, lon: 11.1, section: 0, file_state: "here", name: null,
  });
  assert.equal(shown[1].name, "a.jpg");
});

test("own photos of one moment keep their order and stand before those of folders", () => {
  const detail = tour([own("late", null), own("b", at(10)), own("a", at(10)), own("later", null)]);
  assert.deepEqual(ids(tourPhotos(detail, [folder("x", at(10))])), ["b", "a", "x", "late", "later"]);
});

test("a photo of the tour keeps what is known of its file", () => {
  const [photo] = tourPhotos(tour([own("a", at(10), { file_state: "on_demand" })]), []);
  assert.equal(photo.file_state, "on_demand");
});

test("labels_count_both", () => {
  const detail = tour([own("a", at(10)), own("b", at(12)), own("undated", null)]);
  const labels = labelsOf(tourPhotos(detail, [folder("x", at(11, 5))]));
  assert.deepEqual([...labels], [["a", "Foto 1 · 10:00"], ["x", "Foto 2 · 11:05"], ["b", "Foto 3 · 12:00"], ["undated", "Foto 4"]]);
  assert.equal(labelsOf(tourPhotos(detail, [])).get("b"), "Foto 2 · 12:00");
});

test("pins_of_folder_photos_stand_where_they_were_taken", () => {
  const sections = [{ index: 0, reason: "start" }, { index: 1, reason: "rest" }];
  const line = [[[11, 47], [11.2, 47.2]], [[11.2, 47.2], [11.4, 47.4]]];
  const detail = tour([own("a", at(10), { lat: 47.1, lon: 11.1, section: 0 }), own("lunch", at(12), { lat: 47.2, lon: 11.2, section: 1 })], sections, line);
  const photos = tourPhotos(detail, [
    folder("x", at(11), { lat: 47.15, lon: 11.15 }),
    folder("soup", at(12, 5), { lat: 47.3, lon: 11.3, section: 1 }),
    folder("nowhere", at(12, 30), { lat: null, lon: null }),
    folder("before", at(8), { lat: 46.9, lon: 10.9, section: null }),
  ]);
  const pins = pinsOf(detail, photos);
  assert.deepEqual(pins.slice(0, 3), [
    { ids: ["before"], lat: 46.9, lon: 10.9 },
    { ids: ["a"], lat: 47.1, lon: 11.1 },
    { ids: ["x"], lat: 47.15, lon: 11.15 },
  ]);
  // Those of a rest share one pin, whoever has them.
  assert.equal(pins.length, 4);
  assert.deepEqual(pins[3].ids, ["lunch", "soup"]);
  assert.ok(Math.abs(pins[3].lat - 47.3) < 1e-9 && Math.abs(pins[3].lon - 11.3) < 1e-9);
});

test("an_answer_for_another_tour_is_dropped", async () => {
  const { photos, asked, changes } = asking();
  photos.of("a");
  photos.of("b");
  assert.deepEqual(asked.map(({ track }) => track), ["a", "b"]);
  asked[1].answer([folder("of b", at(10))]);
  await settle();
  asked[0].answer([folder("of a", at(10))]);
  await settle();
  assert.deepEqual(ids(photos.now), ["of b"]);
  assert.equal(changes(), 1);
  // Those of the tour before go at once, and without a tour nobody is asked.
  photos.of(null);
  assert.deepEqual(photos.now, []);
  photos.again();
  assert.equal(asked.length, 2);
});

test("again_keeps_the_shown_ones_until_the_answer", async () => {
  const { photos, asked, changes } = asking();
  photos.of("a");
  asked[0].answer([folder("x", at(10))]);
  await settle();
  photos.again();
  // The tour itself was read anew.
  photos.of("a");
  assert.equal(asked.length, 3);
  assert.deepEqual(ids(photos.now), ["x"]);
  // The same once more is no change: nothing is drawn for it.
  asked[1].answer([folder("old answer", at(10))]);
  asked[2].answer([folder("x", at(10))]);
  await settle();
  assert.equal(changes(), 1);
  photos.again();
  asked[3].answer([folder("x", at(10)), folder("y", at(11))]);
  await settle();
  assert.deepEqual(ids(photos.now), ["x", "y"]);
  assert.equal(changes(), 2);
});

test("a_failed_question_shows_none_and_says_nothing", async () => {
  const { photos, asked, changes } = asking();
  photos.of("a");
  asked[0].fail({ code: "busy", message: "" });
  await settle();
  assert.deepEqual(photos.now, []);
  assert.equal(changes(), 0);
  photos.again();
  asked[1].answer([folder("x", at(10))]);
  await settle();
  photos.again();
  asked[2].fail(new Error("gone"));
  await settle();
  assert.deepEqual(photos.now, []);
  assert.equal(changes(), 2);
});

test("reset_drops_what_is_on_its_way", async () => {
  const { photos, asked, changes } = asking();
  photos.of("a");
  photos.reset();
  asked[0].answer([folder("x", at(10))]);
  await settle();
  assert.deepEqual(photos.now, []);
  assert.equal(changes(), 0);
  // After it nobody is asked for the tour of the last account.
  photos.again();
  assert.equal(asked.length, 1);
  // The same tour again is asked for as a new one, and what is shown goes with the account.
  photos.of("a");
  asked[1].answer([folder("x", at(10))]);
  await settle();
  photos.reset();
  assert.deepEqual(photos.now, []);
  assert.equal(changes(), 2);
});

test("the search asks for the years of the folder photos and takes only those", () => {
  const taken = (year) => new Date(year, 5, 1, 12).getTime();
  const photos = [folder("x", taken(2023)), folder("y", taken(2024))];
  assert.deepEqual(folderQuery({ text: "See", shows: "landscape" }, photos), {
    text: "See", shows: "landscape", source: "all", years: [2023, 2024], month: null, person: null,
  });
  const months = [
    { month: "2024-06", photos: [{ id: "y", tour: false }, { id: "elsewhere", tour: false }] },
    // One of a tour is none of a folder, whatever its id.
    { month: "2023-06", photos: [{ id: "x", tour: true }] },
  ];
  assert.deepEqual(folderHits({ months }, photos), ["y"]);
});

test("a question that fails logs its code alone", async () => {
  const { photos, asked, logged } = asking();
  const errors = [
    { code: "database", message: "/home/emma/Seeweg.jpg" },
    { code: "busy", message: "" },
    { code: "not_found", message: "" },
    new Error("Seeweg"),
  ];
  for (const [i, error] of errors.entries()) {
    photos.of("seeweg");
    asked[i].fail(error);
    await settle();
  }
  assert.deepEqual(logged, ["database", "failed"]);
  assert.deepEqual(photos.now, []);
});
