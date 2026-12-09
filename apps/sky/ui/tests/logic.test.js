"use strict";
// Run with `node --test apps/sky/ui/tests/`.
const test = require("node:test");
const assert = require("node:assert/strict");
const L = require("../logic.js");

const ALLOWED = { location: "always", preciseLocation: true, motion: "authorized" };
const SETTINGS = {
  climbThresholdMps: 0.2, sinkThresholdMps: -2.5, volume: 0.8, dampingS: 1.5,
  toneAfterTakeoff: true, takeoffSpeedKmh: 15, glideWindowS: 20,
};

test("bearing: north, east, across the date line", () => {
  assert.equal(L.bearingDeg({ latitude: 47, longitude: 11 }, { latitude: 48, longitude: 11 }), 0);
  assert.ok(Math.abs(L.bearingDeg({ latitude: 0, longitude: 11 }, { latitude: 0, longitude: 12 }) - 90) < 0.5);
  assert.ok(Math.abs(L.bearingDeg({ latitude: 0, longitude: 179.5 }, { latitude: 0, longitude: -179.5 }) - 90) < 0.5);
});

test("relative direction wraps to 0–360", () => {
  assert.equal(L.relativeDeg(10, 350), 20);
  assert.equal(L.relativeDeg(350, 10), 340);
});

test("distances", () => {
  assert.equal(L.distanceText(849), "850 m");
  assert.equal(L.distanceText(999), "1,0 km");
  assert.equal(L.distanceText(1249), "1,2 km");
  assert.equal(L.distanceText(4), "0 m");
});

test("permissions: the most urgent problem, short", () => {
  assert.equal(L.permissionShort(ALLOWED), null);
  assert.equal(L.permissionShort(null), null);
  assert.deepEqual(L.permissionShort({ location: "denied", preciseLocation: true, motion: "denied" }), {
    text: "Kein Standortzugriff (+1)", hint: false,
  });
  assert.deepEqual(L.permissionShort({ ...ALLOWED, preciseLocation: false }), {
    text: "Genauer Standort ist aus", hint: false,
  });
  assert.deepEqual(L.permissionShort({ ...ALLOWED, motion: "restricted" }), {
    text: "Bewegung & Fitness nicht erlaubt", hint: false,
  });
  assert.deepEqual(L.permissionShort({ ...ALLOWED, location: "whenInUse" }), {
    text: "Standort nur beim Verwenden", hint: true,
  });
  // A real problem goes before the hint.
  assert.deepEqual(L.permissionShort({ location: "whenInUse", preciseLocation: false, motion: "authorized" }), {
    text: "Genauer Standort ist aus (+1)", hint: false,
  });
});

test("assist line: the order of what it shows", () => {
  const landing = { latitudeDeg: 48, longitudeDeg: 11, distanceM: 1249 };
  const fix = { latitudeDeg: 47, longitudeDeg: 11, courseDeg: 90 };
  const all = {
    permission: { location: "denied", preciseLocation: true, motion: "authorized" },
    interrupted: true, landing, fix,
  };
  assert.deepEqual(L.assistLine(all), {
    kind: "permission", text: "Kein Standortzugriff", button: "Einstellungen", arrowDeg: null,
  });
  const hintOnly = { ...all, permission: { ...ALLOWED, location: "whenInUse" } };
  assert.deepEqual(L.assistLine(hintOnly), {
    kind: "interrupted", text: "Letzte Aufzeichnung wurde unerwartet beendet", button: "OK", arrowDeg: null,
  });
  assert.deepEqual(L.assistLine({ ...hintOnly, interrupted: false }), {
    kind: "hint", text: "Standort nur beim Verwenden", button: "Einstellungen", arrowDeg: null,
  });
  // The landing point lies north, the course is east: to the left.
  assert.deepEqual(L.assistLine({ permission: ALLOWED, interrupted: false, landing, fix }), {
    kind: "landing", text: "Landepunkt 1,2 km", button: null, arrowDeg: 270,
  });
  assert.equal(L.assistLine({ permission: ALLOWED, interrupted: false, landing, fix: { ...fix, courseDeg: null } }).arrowDeg, null);
  assert.equal(L.assistLine({ permission: ALLOWED, interrupted: false, landing, fix: null }).arrowDeg, null);
  const empty = { kind: "empty", text: "", button: null, arrowDeg: null };
  assert.deepEqual(L.assistLine({ permission: ALLOWED, interrupted: false, landing: null, fix }), empty);
  assert.deepEqual(L.assistLine({ permission: null, interrupted: false, landing: null, fix: null }), empty);
  assert.deepEqual(L.assistLine({}), empty);
});

test("assist line never shows a broken number", () => {
  const line = L.assistLine({
    permission: null, interrupted: false,
    landing: { latitudeDeg: 48, longitudeDeg: 11, distanceM: undefined },
    fix: { latitudeDeg: 47, longitudeDeg: 11, courseDeg: 10 },
  });
  assert.ok(!/NaN|undefined/.test(line.text), line.text);
});

test("row values", () => {
  const state = {
    settings: SETTINGS,
    warning: { enabled: true, horizontalM: 1000, verticalM: 100 },
    mapStyle: "flying",
    mapLook: { dark: true, relief: false },
    regions: [{ installedVersion: "1" }, { installedVersion: "2" }, { installedVersion: "3" }, { installedVersion: null }],
    thermal: { season: "jul", dayTime: "midday" },
    airspaceFiles: [{ airspaces: 400 }, { airspaces: 12 }],
  };
  assert.deepEqual(L.rowValues(state), {
    vario: "Steigen ab +0,2 · Sinken ab −2,5",
    warning: "an · 1000 m / 100 m",
    takeoff: "Ton erst ab Start",
    maps: "Flugkarte · Dunkel · 3 Regionen",
    thermal: "Sommer · Mittags",
    airspace: "2 Dateien · 412 Lufträume",
  });
  const other = L.rowValues({
    settings: { ...SETTINGS, toneAfterTakeoff: false },
    warning: { enabled: false, horizontalM: 1000, verticalM: 100 },
    mapStyle: "topo",
    mapLook: { dark: false, relief: false },
    regions: [],
    thermal: { season: "auto", dayTime: "all" },
    airspaceFiles: [],
  });
  assert.equal(other.warning, "aus");
  assert.equal(other.takeoff, "Ton sofort");
  assert.equal(other.maps, "Topo · Hell · keine Region");
  assert.equal(other.thermal, "Automatisch · Ganzer Tag");
  assert.equal(other.airspace, "Keine Daten");
  assert.equal(L.rowValues({ ...state, regions: [{ installedVersion: "1" }] }).maps, "Flugkarte · Dunkel · 1 Region");
  assert.equal(L.rowValues({ ...state, airspaceFiles: [{ error: "x" }] }).airspace, "1 Datei · 0 Lufträume");
});

test("row values before anything is loaded", () => {
  assert.deepEqual(L.rowValues({}), { vario: "", warning: "", takeoff: "", maps: "", thermal: "", airspace: "" });
});

test("reset per page", () => {
  const current = {
    climbThresholdMps: 1, sinkThresholdMps: -4, volume: 0.1, dampingS: 3,
    toneAfterTakeoff: false, takeoffSpeedKmh: 30, glideWindowS: 60,
  };
  const before = JSON.stringify(current);
  assert.deepEqual(L.resetPage("vario", current, SETTINGS), {
    ...SETTINGS, toneAfterTakeoff: false, takeoffSpeedKmh: 30, glideWindowS: 60,
  });
  assert.deepEqual(L.resetPage("takeoff", current, SETTINGS), {
    ...current, toneAfterTakeoff: true, takeoffSpeedKmh: 15, glideWindowS: 20,
  });
  assert.deepEqual(L.resetPage("nothing", current, SETTINGS), current);
  assert.notEqual(L.resetPage("nothing", current, SETTINGS), current);
  assert.equal(JSON.stringify(current), before);
});

test("sendView: a flight without an account keeps the direct send as it is", () => {
  for (const status of ["not_sent", "sent", "confirm_in_base", "deleted_in_base"]) {
    assert.deepEqual(L.sendView({ status, in_batch: true }, undefined), {
      showStatus: true,
      inBatch: true,
      title: "An Base senden",
    });
  }
  assert.equal(L.sendView({ status: "sent", in_batch: false }, undefined).inBatch, false);
});

test("sendView: a flight the account does not synchronise counts as without account", () => {
  assert.deepEqual(L.sendView({ status: "not_sent", in_batch: true }, "not_synced"), {
    showStatus: true,
    inBatch: true,
    title: "An Base senden",
  });
});

test("sendView: a synchronised flight is not 'nicht gesendet' and leaves the batch", () => {
  for (const sync of ["synced", "waiting", "problem"]) {
    assert.deepEqual(L.sendView({ status: "not_sent", in_batch: true }, sync), {
      showStatus: false,
      inBatch: false,
      title: "Direkt an Base senden",
    });
  }
});

test("sendView: what a direct send left behind stays visible", () => {
  for (const status of ["sent", "confirm_in_base", "deleted_in_base"]) {
    assert.equal(L.sendView({ status, in_batch: false }, "synced").showStatus, true);
  }
});
