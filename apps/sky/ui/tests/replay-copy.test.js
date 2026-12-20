// The replay core lives once in ui-shared/replay; Sky ships a byte-identical copy.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const root = path.join(__dirname, "..", "..", "..", "..");

for (const file of ["replay-core.js", "replay-view.js"]) {
  test(`Sky's copy of ${file} equals the shared source`, () => {
    const source = fs.readFileSync(path.join(root, "ui-shared/replay", file));
    const copy = fs.readFileSync(path.join(root, "apps/sky/ui/replay", file));
    assert.ok(source.equals(copy), `apps/sky/ui/replay/${file} differs. Refresh it: cp ui-shared/replay/*.js apps/sky/ui/replay/`);
  });
}

test("the vendored MapLibre has everything the replay core relies on", () => {
  const maplibre = fs.readFileSync(path.join(root, "apps/sky/ui/vendor/maplibre-gl/maplibre-gl.js"), "utf8");
  for (const name of [
    "setCenterClampedToGround", "transformCameraUpdate", "freezeElevation", "setTerrain",
    "setSky", "getSky", "defaultProjectionData", "mainMatrix", "isMoving",
  ]) {
    assert.ok(maplibre.includes(name), `the vendored maplibre-gl.js lacks "${name}", which the replay core uses`);
  }
});
