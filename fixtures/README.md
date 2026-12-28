# Fixtures

- `gpx/synthetic_*.gpx` – handwritten files with known content, used by parser tests.
- `gpx/real/` – real recorded tracks (to be added). Tests iterate over every file in
  this directory and check that it parses and yields plausible statistics.
- `osm/flying.osm` – handwritten OpenStreetMap objects for the `flying` layer test (`scripts/tiles/test-outdoor-overlay.sh`).
- `gpx/replay/*.gpx` – tracks that the UI tests of Trail play in place of the GPS (`-replayGPX`).
- `tours/zugspitze-mini.zip` – a small tour package as Trail exports it (3 sections with a rest, 4 photos, a voice note, a text note), written by the ignored test `write_tour_fixture` in `crates/core-app/tests/tour_import.rs` from the tiny media files in `tours/src/`.
- `tours/many-photos.zip` – the track and notes of `zugspitze-mini.zip` with 16 drawn photos of several shapes, for changing a photo book. Written byte for byte the same by `tours/make-many-photos.py`; do not edit by hand.
- `tours/broken.zip` – a text file, for the self-test of a failing import.
- `books/step-1.json` – the book that the code of step 1 (commit 23a2989e) made of the invented source in the tests of `crates/core-book/src/book.rs`. Without a model a book must stay like it; do not write it anew with later code.
- `heic/*.heic` – tiny HEIC pictures without any photo in them, drawn and put together by `heic/make.py`: cut into tiles as an iPhone does it (also turned, mirrored, with an odd size, with the tiles of another picture stored first, with the tiles stored backwards), one without tiles and two broken ones. The sizes and corner colours that the tests in `apps/base/src-tauri/src/media.rs` expect are those that libheif 1.21.2 decodes.
- `flights/*.igc` – invented flights over the Atlantic (14.11.2026) for reading IGC files from other apps: `gaggle.igc` (no pressure altitude), `second.igc` (same flight 2 s later, with pressure altitude), `sky.igc`, `sky-no-takeoff.igc` and `damaged.igc` (3 cut B lines). Written byte for byte the same by `cargo run -p flight-core --example make_flights`; do not edit by hand.
- `flights-map/` – for `OUTDOOR_SELFTEST_FLIGHTMAP`: `sylvenstein.igc` (invented flight inside the region `regions/mini`) and `sylvenstein-test.txt` (invented OpenAir airspaces over that region, NOT REAL AIRSPACE: a CTR and an `other` sector).
