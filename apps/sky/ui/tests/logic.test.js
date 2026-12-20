"use strict";
// Run with `node --test apps/sky/ui/tests/`.
const test = require("node:test");
const assert = require("node:assert/strict");
const L = require("../logic.js");

const ALLOWED = { location: "always", preciseLocation: true, motion: "authorized" };
const SETTINGS = {
  climbThresholdMps: 0.2, sinkThresholdMps: -2.5, volume: 0.8, dampingS: 1.5,
  toneAfterTakeoff: true, takeoffSpeedKmh: 15, glideWindowS: 20,
  assistantEnabled: true, circleViewHoldS: 20, thermalReturnMin: 5,
  hotspotsEnabled: false, hotspotReserveM: 150,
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
    kind: "permission", text: "Kein Standortzugriff", button: "Einstellungen", arrowDeg: null, cycle: false,
  });
  const hintOnly = { ...all, permission: { ...ALLOWED, location: "whenInUse" } };
  assert.deepEqual(L.assistLine(hintOnly), {
    kind: "interrupted", text: "Letzte Aufzeichnung wurde unerwartet beendet", button: "OK", arrowDeg: null, cycle: false,
  });
  assert.deepEqual(L.assistLine({ ...hintOnly, interrupted: false }), {
    kind: "hint", text: "Standort nur beim Verwenden", button: "Einstellungen", arrowDeg: null, cycle: false,
  });
  // The landing point lies north, the course is east: to the left.
  assert.deepEqual(L.assistLine({ permission: ALLOWED, interrupted: false, landing, fix }), {
    kind: "landing", text: "Landepunkt 1,2 km", button: null, arrowDeg: 270, cycle: false,
  });
  assert.equal(L.assistLine({ permission: ALLOWED, interrupted: false, landing, fix: { ...fix, courseDeg: null } }).arrowDeg, null);
  assert.equal(L.assistLine({ permission: ALLOWED, interrupted: false, landing, fix: null }).arrowDeg, null);
  const empty = { kind: "empty", text: "", button: null, arrowDeg: null, cycle: false };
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
    assistant: "Ein",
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
  assert.deepEqual(L.rowValues({}), { vario: "", warning: "", takeoff: "", maps: "", thermal: "", airspace: "", assistant: "" });
});

test("reset per page", () => {
  const current = {
    climbThresholdMps: 1, sinkThresholdMps: -4, volume: 0.1, dampingS: 3,
    toneAfterTakeoff: false, takeoffSpeedKmh: 30, glideWindowS: 60,
    assistantEnabled: false, circleViewHoldS: 60, thermalReturnMin: 10,
    hotspotsEnabled: true, hotspotReserveM: 300,
  };
  const before = JSON.stringify(current);
  assert.deepEqual(L.resetPage("vario", current, SETTINGS), {
    ...current, climbThresholdMps: 0.2, sinkThresholdMps: -2.5, volume: 0.8, dampingS: 1.5,
  });
  assert.deepEqual(L.resetPage("takeoff", current, SETTINGS), {
    ...current, toneAfterTakeoff: true, takeoffSpeedKmh: 15, glideWindowS: 20,
  });
  assert.deepEqual(L.resetPage("assistant", current, SETTINGS), {
    ...current, assistantEnabled: true, circleViewHoldS: 20, thermalReturnMin: 5,
    hotspotsEnabled: false, hotspotReserveM: 150,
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

// ---- The thermal assistant ----
const CIRCLING = { circling: true, headingDeg: 0, advice: "shift", shiftEastM: 10, shiftNorthM: 10, meanClimbMps: 1.4 };

test("the assist line advises a shift relative to the heading", () => {
  assert.deepEqual(L.assistLine({ thermal: { view: CIRCLING, back: null } }),
    { kind: "thermal", text: "Verlagern", button: null, arrowDeg: 45, cycle: false });
  assert.equal(L.assistLine({ thermal: { view: { ...CIRCLING, headingDeg: 90 }, back: null } }).arrowDeg, 315);
});

test("centred shows the mean climb, no advice shows nothing", () => {
  const centred = L.assistLine({ thermal: { view: { ...CIRCLING, advice: "centred", meanClimbMps: 1.44 }, back: null } });
  assert.equal(centred.text, "Zentriert · Ø +1,4");
  assert.equal(centred.arrowDeg, null);
  assert.equal(centred.kind, "thermal");
  const sinking = L.assistLine({ thermal: { view: { ...CIRCLING, advice: "centred", meanClimbMps: -0.26 }, back: null } });
  assert.equal(sinking.text, "Zentriert · Ø −0,3");
  const none = L.assistLine({ thermal: { view: { ...CIRCLING, advice: "none", meanClimbMps: null }, back: null } });
  assert.equal(none.kind, "thermal");
  assert.equal(none.text, "");
  assert.equal(none.arrowDeg, null);
});

test("during the hold time the line goes back to the thermal, then the landing point", () => {
  const back = { latitudeDeg: 47.002, longitudeDeg: 11, distanceM: 238, meanClimbMps: 1.84 };
  const fix = { latitudeDeg: 47, longitudeDeg: 11, courseDeg: 90 };
  const thermal = { view: { ...CIRCLING, circling: false }, back };
  assert.deepEqual(L.assistLine({ thermal, fix }),
    { kind: "back", text: "Bart +1,8 · 240 m", button: null, arrowDeg: 270, cycle: false });
  assert.equal(L.assistLine({ thermal, fix: { ...fix, courseDeg: null } }).arrowDeg, null);
  const landing = { latitudeDeg: 47.001, longitudeDeg: 11, distanceM: 111 };
  assert.equal(L.assistLine({ thermal: { view: null, back }, fix }).kind, "back");
  assert.equal(L.assistLine({ thermal: { view: null, back: null }, landing, fix }).kind, "landing");
});

test("permission, interruption and the location hint still come first", () => {
  const thermal = { view: CIRCLING, back: null };
  const denied = { ...ALLOWED, location: "denied" };
  assert.equal(L.assistLine({ thermal, permission: denied }).kind, "permission");
  assert.equal(L.assistLine({ thermal, interrupted: true }).kind, "interrupted");
  assert.equal(L.assistLine({ thermal, permission: { ...ALLOWED, location: "whenInUse" } }).kind, "hint");
});

test("a missing thermal changes nothing", () => {
  const landing = { latitudeDeg: 47, longitudeDeg: 11, distanceM: 850 };
  const expected = L.assistLine({ landing });
  assert.equal(expected.kind, "landing");
  assert.deepEqual(L.assistLine({ landing, thermal: null }), expected);
  assert.deepEqual(L.assistLine({ landing, thermal: undefined }), expected);
  assert.deepEqual(L.assistLine({ thermal: null }), { kind: "empty", text: "", button: null, arrowDeg: null, cycle: false });
});

const near = (actual, expected) => assert.ok(Math.abs(actual - expected) < 0.01, `${actual} is not ${expected}`);
const VIEW = {
  circling: true, headingDeg: 90, radiusM: 25, dots: [{ eastM: 25, northM: 0, climbRateMps: 2 }],
  ownEastM: 0, ownNorthM: 0, advice: "none", shiftEastM: null, shiftNorthM: null, meanClimbMps: null,
};

test("the picture turns the heading up and scales to the radius", () => {
  const picture = L.circlePicture(VIEW, 200, 25);
  near(picture.dots[0].x, 100);
  near(picture.dots[0].y, 18);
  assert.equal(picture.dots[0].r, 8);
  assert.equal(picture.dots[0].hollow, false);
  const dots = (climb) => L.circlePicture({ ...VIEW, dots: [{ eastM: 0, northM: 0, climbRateMps: climb }] }, 200, 25).dots[0];
  assert.equal(dots(9).r, 13);
  assert.deepEqual([dots(-1).hollow, dots(-1).r], [true, 3]);
  assert.equal(picture.arrow, null);
  const shifted = L.circlePicture({ ...VIEW, advice: "shift", shiftEastM: 10, shiftNorthM: 0 }, 200, 25);
  near(shifted.arrow.x1, 100);
  near(shifted.arrow.y1, 100);
  near(shifted.arrow.x2, 100);
  near(shifted.arrow.y2, 67.2);
});

test("own position outside the picture is left out", () => {
  assert.notEqual(L.circlePicture(VIEW, 200, 25).own, null);
  assert.equal(L.circlePicture({ ...VIEW, ownEastM: 500 }, 200, 25).own, null);
});

test("an empty or degenerate view draws nothing and no NaN", () => {
  const empty = L.circlePicture({ ...VIEW, dots: [], radiusM: 0 }, 200, 0);
  assert.deepEqual(empty.dots, []);
  assert.equal(empty.arrow, null);
  assert.ok(Number.isFinite(empty.own.x) && Number.isFinite(empty.own.y));
  const odd = L.circlePicture({ ...VIEW, radiusM: 0, advice: "shift", shiftEastM: 1, shiftNorthM: 1 }, 200, 0);
  assert.deepEqual(odd.dots, []);
  assert.equal(odd.arrow, null);
  const bad = L.circlePicture({ ...VIEW, dots: [{ eastM: NaN, northM: 0, climbRateMps: 1 }] }, 200, 25);
  assert.deepEqual(bad.dots, []);
  assert.deepEqual(L.circlePicture(null, 200, 25), { dots: [], arrow: null, own: null });
});

test("the radius follows gently", () => {
  assert.equal(L.smoothRadius(null, 30), 30);
  assert.equal(L.smoothRadius(20, 30), 21);
});

test("the overview row and the defaults of the assistant page", () => {
  assert.equal(L.rowValues({ settings: SETTINGS }).assistant, "Ein");
  assert.equal(L.rowValues({ settings: { ...SETTINGS, assistantEnabled: false } }).assistant, "Aus");
  const current = { ...SETTINGS, assistantEnabled: false, circleViewHoldS: 60, thermalReturnMin: 10, volume: 0.1 };
  assert.deepEqual(L.resetPage("assistant", current, SETTINGS), { ...SETTINGS, volume: 0.1 });
  for (const page of ["vario", "takeoff"]) {
    const reset = L.resetPage(page, current, SETTINGS);
    assert.deepEqual([reset.assistantEnabled, reset.circleViewHoldS, reset.thermalReturnMin], [false, 60, 10]);
  }
});

test("thermal label: comma, sign, real minus", () => {
  assert.equal(L.thermalLabel(1.84), "+1,8");
  assert.equal(L.thermalLabel(0.5), "+0,5");
  assert.equal(L.thermalLabel(-0.26), "−0,3");
});

test("thermal points key: stable below the rounding, changes above it, empty equals null", () => {
  const p = { latitudeDeg: 47.12341, longitudeDeg: 11.56781, meanClimbMps: 1.84, ageS: 61 };
  const key = L.thermalPointsKey([p]);
  assert.equal(L.thermalPointsKey([{ ...p, latitudeDeg: 47.12343, ageS: 63, meanClimbMps: 1.83 }]), key);
  assert.notEqual(L.thermalPointsKey([{ ...p, latitudeDeg: 47.1236 }]), key);
  assert.notEqual(L.thermalPointsKey([{ ...p, meanClimbMps: 1.9 }]), key);
  assert.notEqual(L.thermalPointsKey([{ ...p, ageS: 75 }]), key);
  assert.notEqual(L.thermalPointsKey([p, p]), key);
  assert.equal(L.thermalPointsKey([]), L.thermalPointsKey(null));
});

test("thermal points key: missing numbers neither throw nor match a real point", () => {
  const p = { latitudeDeg: 47.12341, longitudeDeg: 11.56781, meanClimbMps: 1.84, ageS: 61 };
  const key = L.thermalPointsKey([p]);
  for (const field of ["latitudeDeg", "longitudeDeg", "meanClimbMps", "ageS"]) {
    for (const value of [null, undefined, NaN, Infinity]) {
      const odd = L.thermalPointsKey([{ ...p, [field]: value }]);
      assert.equal(typeof odd, "string");
      assert.notEqual(odd, key, `${field} ${value}`);
    }
  }
  assert.equal(typeof L.thermalPointsKey([null]), "string");
});

test("a shift of (0, 0) gives no arrow, in the line or in the picture", () => {
  const still = { ...CIRCLING, shiftEastM: 0, shiftNorthM: 0 };
  const line = L.assistLine({ thermal: { view: still, back: null } });
  assert.equal(line.kind, "thermal");
  assert.equal(line.text, "Verlagern");
  assert.equal(line.arrowDeg, null);
  const picture = L.circlePicture({ ...VIEW, advice: "shift", shiftEastM: 0, shiftNorthM: 0 }, 200, 25);
  assert.equal(picture.arrow, null);
});

// ---- The next thermal point in the assist row ----
const NEXT_FIX = { latitudeDeg: 47, longitudeDeg: 11, courseDeg: 90 };
const NEXT_BACK = { latitudeDeg: 47.002, longitudeDeg: 11, distanceM: 238, meanClimbMps: 1.84 };
const NEXT_POINT = { latitudeDeg: 47.01, longitudeDeg: 11, distanceM: 1234 };
const NEXT_LANDING = { latitudeDeg: 47.001, longitudeDeg: 11, distanceM: 111 };
const rowState = (extra = {}) => ({
  permission: ALLOWED, interrupted: false, fix: NEXT_FIX, landing: NEXT_LANDING,
  thermal: { view: { ...CIRCLING, circling: false }, back: NEXT_BACK, next: NEXT_POINT }, ...extra,
});
const withThermal = (thermal, extra = {}) => rowState({ thermal: { view: null, ...thermal }, ...extra });

test("assist row order without a pick: Bart, Thermik, Landepunkt", () => {
  assert.equal(L.assistLine(rowState()).kind, "back");
  const noBack = L.assistLine(withThermal({ back: null, next: NEXT_POINT }));
  assert.deepEqual(noBack, { kind: "next", text: "Thermik 1,2 km", button: null, arrowDeg: 270, cycle: true });
  const noNext = L.assistLine(withThermal({ back: null, next: null }));
  assert.equal(noNext.kind, "landing");
  assert.equal(noNext.cycle, false);
});

test("assist row: pick chooses the line, a missing one falls back to the first", () => {
  assert.equal(L.assistLine(rowState({ pick: "landing" })).kind, "landing");
  assert.equal(L.assistLine(rowState({ pick: "next" })).kind, "next");
  assert.equal(L.assistLine(rowState({ pick: "back" })).kind, "back");
  assert.equal(L.assistLine(withThermal({ back: null, next: NEXT_POINT }, { pick: "back" })).kind, "next");
  assert.equal(L.assistLine(withThermal({ back: NEXT_BACK, next: null }, { pick: "next" })).kind, "back");
});

test("assist row: cycle is true with two or three lines only", () => {
  assert.equal(L.assistLine(rowState()).cycle, true);
  assert.equal(L.assistLine(withThermal({ back: NEXT_BACK, next: null })).cycle, true);
  assert.equal(L.assistLine(withThermal({ back: null, next: NEXT_POINT })).cycle, true);
  assert.equal(L.assistLine(withThermal({ back: NEXT_BACK, next: NEXT_POINT }, { landing: null })).cycle, true);
  assert.equal(L.assistLine(withThermal({ back: NEXT_BACK, next: null }, { landing: null })).cycle, false);
  assert.equal(L.assistLine(withThermal({ back: null, next: NEXT_POINT }, { landing: null })).cycle, false);
  // Permission, interruption, hint and the centring help never cycle, whatever is available.
  assert.equal(L.assistLine(rowState({ permission: { ...ALLOWED, location: "denied" } })).cycle, false);
  assert.equal(L.assistLine(rowState({ interrupted: true })).cycle, false);
  assert.equal(L.assistLine(rowState({ permission: { ...ALLOWED, location: "whenInUse" } })).cycle, false);
  const circling = rowState({ pick: "landing", thermal: { view: CIRCLING, back: NEXT_BACK, next: NEXT_POINT } });
  const line = L.assistLine(circling);
  assert.equal(line.kind, "thermal");
  assert.equal(line.cycle, false);
  assert.deepEqual(L.assistKinds(circling), []);
});

test("assistKinds lists the available lines in order", () => {
  assert.deepEqual(L.assistKinds(rowState()), ["back", "next", "landing"]);
  assert.deepEqual(L.assistKinds(withThermal({ back: null, next: NEXT_POINT })), ["next", "landing"]);
  assert.deepEqual(L.assistKinds(withThermal({ back: NEXT_BACK, next: null }, { landing: null })), ["back"]);
  assert.deepEqual(L.assistKinds({}), []);
  assert.deepEqual(L.assistKinds(rowState({ interrupted: true })), []);
});

test("nextAssistPick goes round and needs two lines", () => {
  const all = ["back", "next", "landing"];
  assert.equal(L.nextAssistPick(all, "back"), "next");
  assert.equal(L.nextAssistPick(all, "next"), "landing");
  assert.equal(L.nextAssistPick(all, "landing"), "back");
  assert.equal(L.nextAssistPick(["next", "landing"], "landing"), "next");
  assert.equal(L.nextAssistPick(["next", "landing"], "next"), "landing");
  assert.equal(L.nextAssistPick(["next"], "next"), null);
  assert.equal(L.nextAssistPick([], "next"), null);
});

test("keepAssistPick drops a pick whose line is gone or after a new thermal", () => {
  const all = ["back", "next", "landing"];
  assert.equal(L.keepAssistPick("next", all, "k1", "k1"), "next");
  assert.equal(L.keepAssistPick("next", ["back", "landing"], "k1", "k1"), null);
  assert.equal(L.keepAssistPick("next", all, "k2", "k1"), null);
  assert.equal(L.keepAssistPick(null, all, "k1", "k1"), null);
});

test("the next thermal point never shows a broken number or a wrong arrow", () => {
  const broken = [
    { ...NEXT_POINT, distanceM: null }, { ...NEXT_POINT, distanceM: NaN },
    { distanceM: 500 }, { latitudeDeg: 47, distanceM: 500 }, { latitudeDeg: NaN, longitudeDeg: 11, distanceM: 500 },
  ];
  for (const next of broken) {
    const state = withThermal({ back: null, next });
    assert.deepEqual(L.assistKinds(state), ["landing"]);
    assert.ok(!/NaN|undefined|Thermik/.test(L.assistLine(state).text));
  }
  const noCourse = L.assistLine(withThermal({ back: null, next: NEXT_POINT }, { fix: { ...NEXT_FIX, courseDeg: null } }));
  assert.equal(noCourse.kind, "next");
  assert.equal(noCourse.text, "Thermik 1,2 km");
  assert.equal(noCourse.arrowDeg, null);
});

test("the next thermal point's distance is rounded like the landing point's", () => {
  const text = (distanceM) => L.assistLine(withThermal({ back: null, next: { ...NEXT_POINT, distanceM } })).text;
  assert.equal(text(840), "Thermik 840 m");
  assert.equal(text(844), "Thermik 840 m");
  // distanceText rounds to 10 m first: 999 m becomes 1000 m, which is shown as kilometres.
  assert.equal(text(999), "Thermik 1,0 km");
  assert.equal(L.distanceText(999), "1,0 km");
  assert.equal(text(1234), "Thermik 1,2 km");
});

// ---- Thermal points (kk7): the page ----

test("the defaults of the assistant page also reset the thermal points", () => {
  const defaults = { ...SETTINGS, hotspotsEnabled: false, hotspotReserveM: 150 };
  const current = { ...defaults, hotspotsEnabled: true, hotspotReserveM: 300, assistantEnabled: false, volume: 0.1 };
  assert.deepEqual(L.resetPage("assistant", current, defaults), { ...defaults, volume: 0.1 });
  for (const page of ["vario", "takeoff"]) {
    const reset = L.resetPage(page, current, defaults);
    assert.deepEqual([reset.hotspotsEnabled, reset.hotspotReserveM], [true, 300]);
  }
  // The overview row of the page stays as it is.
  assert.equal(L.rowValues({ settings: current }).assistant, "Aus");
});

test("noted thermals key: a new thermal changes it, wind drift and age do not", () => {
  const a = { latitudeDeg: 47.1234, longitudeDeg: 11.5678, meanClimbMps: 1.84, ageS: 60 };
  const b = { latitudeDeg: 47.1500, longitudeDeg: 11.6000, meanClimbMps: 1.2, ageS: 400 };
  const key = L.notedThermalsKey([a, b]);
  // The wind moves every remembered thermal; the age grows.
  const drift = (p, s) => ({ ...p, latitudeDeg: p.latitudeDeg + 0.003, longitudeDeg: p.longitudeDeg + 0.002, ageS: p.ageS + s });
  assert.equal(L.notedThermalsKey([drift(a, 30), drift(b, 30)]), key);
  // A new thermal in front of them.
  const c = { latitudeDeg: 47.2, longitudeDeg: 11.7, meanClimbMps: 2.1, ageS: 5 };
  assert.notEqual(L.notedThermalsKey([c, a, b]), key);
  // The memory is full: the oldest falls out, the count stays the same.
  assert.notEqual(L.notedThermalsKey([c, a]), key);
  assert.equal(L.notedThermalsKey([]), L.notedThermalsKey(null));
  assert.notEqual(L.notedThermalsKey([a]), L.notedThermalsKey([]));
  // A missing number never throws.
  assert.equal(typeof L.notedThermalsKey([{}]), "string");
});

test("the stock line of the thermal points", () => {
  const now = new Date(2026, 11, 18, 14, 5);
  const at = (date) => Math.round(date.getTime() / 1000);
  assert.equal(L.hotspotInfoText({ points: 0, positionFetchedUnixS: null }, now),
    "Noch keine Punkte. Braucht Netz am Boden, bei laufendem Vario.");
  assert.equal(L.hotspotInfoText(null, now), "Noch keine Punkte. Braucht Netz am Boden, bei laufendem Vario.");
  assert.equal(L.hotspotInfoText({ points: 412, positionFetchedUnixS: at(new Date(2026, 11, 18, 9, 40)) }, now),
    "412 Punkte · Umgebung zuletzt heute 9:40");
  assert.equal(L.hotspotInfoText({ points: 412, positionFetchedUnixS: at(new Date(2026, 11, 17, 18, 3)) }, now),
    "412 Punkte · Umgebung zuletzt 17.12.2026");
  assert.equal(L.hotspotInfoText({ points: 412, positionFetchedUnixS: null }, now), "412 Punkte");
  assert.equal(L.hotspotInfoText({ points: 1, positionFetchedUnixS: null }, now), "1 Punkt");
});

test("the opacity of a thermal point on the map follows its probability", () => {
  const near = (actual, expected) => assert.ok(Math.abs(actual - expected) < 1e-9, `${actual} != ${expected}`);
  near(L.hotspotOpacity(0.15), 0.45);
  near(L.hotspotOpacity(0.275), 0.725);
  near(L.hotspotOpacity(0.4), 1);
  near(L.hotspotOpacity(0.9), 1);
  near(L.hotspotOpacity(NaN), 0.45);
  near(L.hotspotOpacity(0.05), 0.45);
});

test("the thermal points tick with any fix, not only on the ground", () => {
  const fix = { latitudeDeg: 47.1, longitudeDeg: 11.2 };
  const place = { latitude: 47.1, longitude: 11.2 };
  // Standing still, walking, in the air: the stored points reach the engine all the same
  // (Rust asks kk7 only on the ground).
  assert.deepEqual(L.hotspotTickPlace({ groundStill: true, fix }), place);
  assert.deepEqual(L.hotspotTickPlace({ groundStill: false, fix }), place);
  assert.deepEqual(L.hotspotTickPlace({ groundStill: false, fix, flight: { phase: "airborne" } }), place);
  // Without a usable fix there is no place to choose the layer for.
  assert.equal(L.hotspotTickPlace({ groundStill: true, fix: null }), null);
  assert.equal(L.hotspotTickPlace({ groundStill: true, fix: { latitudeDeg: NaN, longitudeDeg: 11 } }), null);
  assert.equal(L.hotspotTickPlace(null), null);
});

test("the thermal points tick: at once with a place, then every 10 s, reset without one", () => {
  // First true: tick at once.
  assert.deepEqual(L.hotspotTickStep(null, true, 1000), { tick: true, lastTickMs: 1000 });
  // Within 10 s: no tick, the time of the last one stays.
  assert.deepEqual(L.hotspotTickStep(1000, true, 10999), { tick: false, lastTickMs: 1000 });
  // After 10 s: tick.
  assert.deepEqual(L.hotspotTickStep(1000, true, 11000), { tick: true, lastTickMs: 11000 });
  // No place (no fix): no tick, the timer resets, so the next status with one ticks at once.
  assert.deepEqual(L.hotspotTickStep(11000, false, 12000), { tick: false, lastTickMs: null });
  assert.deepEqual(L.hotspotTickStep(null, true, 12200), { tick: true, lastTickMs: 12200 });
  // A clock that went back never blocks the tick for long.
  assert.deepEqual(L.hotspotTickStep(50000, true, 20000), { tick: true, lastTickMs: 20000 });
});

// ---- 3D replay ----

const REPLAY_FLIGHT = {
  points: [
    { timeMs: 1000, latitudeDeg: 47.6, longitudeDeg: 11.5, altitudeM: 1500, groundM: 1490 },
    { timeMs: 2000, latitudeDeg: 47.61, longitudeDeg: 11.51, altitudeM: 1480, groundM: null },
    { timeMs: 5000, latitudeDeg: 47.62, longitudeDeg: 11.52, altitudeM: 800, groundM: 795 },
  ],
  startGrounded: true,
  endGrounded: false,
};

test("replay points: camelCase into the core's shape, ends from the first and last point", () => {
  const { points, ends } = L.replayPoints(REPLAY_FLIGHT);
  assert.deepEqual(points[0], { t: 1000, lon: 11.5, lat: 47.6, ele: 1500, ground: 1490 });
  assert.deepEqual(points[1], { t: 2000, lon: 11.51, lat: 47.61, ele: 1480, ground: null });
  assert.equal(points.length, 3);
  assert.deepEqual(ends, { startMs: 1000, endMs: 5000, startGrounded: true, endGrounded: false });
});

test("replay refusal: running wins over everything", () => {
  assert.equal(L.replayRefusal(REPLAY_FLIGHT, true), "running");
  assert.equal(L.replayRefusal({ points: [], startGrounded: false, endGrounded: false }, true), "running");
  assert.equal(L.replayRefusal(null, true), "running");
});

test("replay refusal: no points, no ground, one point with ground is enough", () => {
  assert.equal(L.replayRefusal({ points: [], startGrounded: false, endGrounded: false }, false), "no_points");
  const noGround = { ...REPLAY_FLIGHT, points: REPLAY_FLIGHT.points.map((p) => ({ ...p, groundM: null })) };
  assert.equal(L.replayRefusal(noGround, false), "no_terrain");
  const oneGround = { ...noGround, points: noGround.points.map((p, i) => (i === 2 ? { ...p, groundM: 795 } : p)) };
  assert.equal(L.replayRefusal(oneGround, false), null);
  assert.equal(L.replayRefusal(REPLAY_FLIGHT, false), null);
});

const replayState = (moment, aligned) => ({
  ms: 0, durationMs: 1000, playing: false, speed: 10, camera: "follow", aligned,
  moment: { t: new Date(2026, 6, 1, 11, 1, 39).getTime(), lon: 11.5, lat: 47.6, ele: 1119.4,
    shown: 1100, agl: 406.2, climb: -1.6, speedMps: 32 / 3.6, ...moment },
});

test("replay values: aligned height with ca., minus sign and comma", () => {
  assert.equal(L.replayValues(replayState({}, true)), "11:01:39 · 1.119 m · ca. 406 m ü. G. · −1,6 m/s · 32 km/h");
});

test("replay values: not aligned, climbing, unknown ground", () => {
  assert.equal(L.replayValues(replayState({ climb: 2.04 }, false)), "11:01:39 · 1.119 m · 406 m ü. G. · +2,0 m/s · 32 km/h");
  assert.equal(L.replayValues(replayState({ agl: null, climb: -0.04 }, true)), "11:01:39 · 1.119 m · – ü. G. · 0,0 m/s · 32 km/h");
});
