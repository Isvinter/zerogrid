# Fixtures

- `gpx/synthetic_*.gpx` – handwritten files with known content, used by parser tests.
- `gpx/real/` – real recorded tracks (to be added). Tests iterate over every file in
  this directory and check that it parses and yields plausible statistics.
- `osm/flying.osm` – handwritten OpenStreetMap objects for the `flying` layer test (`scripts/tiles/test-outdoor-overlay.sh`).
- `gpx/replay/*.gpx` – tracks that the UI tests of Trail play in place of the GPS (`-replayGPX`).
- `tours/zugspitze-mini.zip` – a small tour package as Trail exports it (3 sections with a rest, 4 photos, a voice note, a text note), written by the ignored test `write_tour_fixture` in `crates/core-app/tests/tour_import.rs` from the tiny media files in `tours/src/`.
- `tours/broken.zip` – a text file, for the self-test of a failing import.
- `heic/*.heic` – tiny HEIC pictures without any photo in them, drawn and put together by `heic/make.py`: cut into tiles as an iPhone does it (also turned, mirrored, with an odd size, with the tiles of another picture stored first, with the tiles stored backwards), one without tiles and two broken ones. The sizes and corner colours that the tests in `apps/base/src-tauri/src/media.rs` expect are those that libheif 1.21.2 decodes.
