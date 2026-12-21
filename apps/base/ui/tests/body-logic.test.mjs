import test from "node:test";
import assert from "node:assert/strict";

const { parseKg, loadGrams, kgText, todayStartMs, energyLine, sectionEnergy, syncLine, bodyErrorCode, statsEnergyValue, statsEnergyText, statsEnergyNotes } = await import("../src/body-logic.ts");
const { de } = await import("../src/i18n/de.ts");

/** The page's words: the German texts as `t` fills them. */
const words = {
  say: (key, values = {}) => de[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? "")),
  locale: "de",
};

const view = (changes) => ({
  status: "value",
  net_kcal: 410,
  net_kj: 1720,
  gross_kcal: 540,
  sections: [410],
  partial: false,
  extra_load_g: null,
  asks_load: true,
  load_activity: "hike",
  ...changes,
});

test("parseKg reads a comma or a point, nothing else", () => {
  assert.equal(parseKg("64,5"), 64.5);
  assert.equal(parseKg("64.5"), 64.5);
  assert.equal(parseKg(" 70 "), 70);
  assert.equal(parseKg("0"), 0);
  assert.equal(parseKg(""), null);
  assert.equal(parseKg("  "), null);
  for (const bad of ["abc", "-1", "1,2,3", "1e3", "64,", ",5", "6 4", "12kg"]) {
    assert.equal(parseKg(bad), null, bad);
  }
});

test("loadGrams: empty is none, kilograms become grams between 0 and 100 kg", () => {
  assert.equal(loadGrams(""), null);
  assert.equal(loadGrams("  "), null);
  assert.equal(loadGrams("3"), 3000);
  assert.equal(loadGrams("2,5"), 2500);
  assert.equal(loadGrams("0"), 0);
  assert.equal(loadGrams("100"), 100000);
  assert.equal(loadGrams("0,0004"), 0);
  for (const bad of ["101", "100,1", "-1", "abc", "1e2"]) {
    assert.equal(loadGrams(bad), "invalid", bad);
  }
});

test("kgText writes one decimal with a comma, without a zero one", () => {
  assert.equal(kgText(3), "3");
  assert.equal(kgText(64.5), "64,5");
  assert.equal(kgText(2.25), "2,3");
  assert.equal(kgText(70.04), "70");
});

test("todayStartMs is the local midnight of the day, also a minute before the next", () => {
  const midnight = new Date(2026, 11, 20).getTime();
  assert.equal(todayStartMs(new Date(2026, 11, 20, 23, 59)), midnight);
  assert.equal(todayStartMs(new Date(2026, 11, 20, 0, 1)), midnight);
  assert.equal(todayStartMs(new Date(2026, 11, 21, 0, 1)), new Date(2026, 11, 21).getTime());
});

test("energyLine with a value: kcal and kJ about, the gross total below", () => {
  assert.deepEqual(energyLine(view({}), words), {
    main: "ca. 410 kcal · 1.720 kJ",
    sub: "zusätzlich zum Grundumsatz · gesamt ca. 540 kcal",
  });
});

test("energyLine says when sections have no value", () => {
  assert.deepEqual(energyLine(view({ partial: true, net_kcal: 1050, net_kj: 4400, gross_kcal: 1300 }), words), {
    main: "ca. 1.050 kcal · 4.400 kJ",
    sub: "zusätzlich zum Grundumsatz · gesamt ca. 1.300 kcal · ohne Abschnitte ohne Angabe",
  });
});

test("energyLine without body data, while waiting, and without a line", () => {
  const without = { net_kcal: null, net_kj: null, gross_kcal: null, sections: [null] };
  assert.deepEqual(energyLine(view({ ...without, status: "no_body" }), words), { main: "Körperdaten fehlen", sub: null });
  assert.deepEqual(energyLine(view({ ...without, status: "waiting" }), words), { main: "wird berechnet", sub: null });
  assert.equal(energyLine(view({ ...without, status: "no_model", asks_load: false, load_activity: null }), words), null);
  assert.equal(energyLine(view({ ...without, status: "not_counted", asks_load: false, load_activity: null }), words), null);
});

test("energyLine never shows 0 kcal for a missing number", () => {
  assert.deepEqual(energyLine(view({ net_kcal: null }), words), { main: "wird berechnet", sub: null });
});

test("energyLine says when no number can be computed: no number, no button", () => {
  const without = { net_kcal: null, net_kj: null, gross_kcal: null, sections: [null] };
  assert.deepEqual(energyLine(view({ ...without, status: "unavailable" }), words), { main: "nicht berechenbar", sub: null });
});

test("a tour under 5 kcal never shows ca. 0 kcal", () => {
  const tiny = energyLine(view({ net_kcal: 0, net_kj: 10, gross_kcal: 0, sections: [0] }), words);
  assert.deepEqual(tiny, { main: "unter 10 kcal", sub: "zusätzlich zum Grundumsatz · gesamt unter 10 kcal" });
  assert.equal(sectionEnergy(0, words), "unter 10 kcal");
  for (const text of [tiny.main, tiny.sub, sectionEnergy(0, words)]) assert.ok(!text.includes("ca. 0"), text);
  // From 10 kcal on the number shows as usual.
  assert.deepEqual(energyLine(view({ net_kcal: 10, net_kj: 40, gross_kcal: 30 }), words), {
    main: "ca. 10 kcal · 40 kJ",
    sub: "zusätzlich zum Grundumsatz · gesamt ca. 30 kcal",
  });
  assert.equal(sectionEnergy(10, words), "ca. 10 kcal");
});

test("sectionEnergy shows a value and nothing for a rest", () => {
  assert.equal(sectionEnergy(120, words), "ca. 120 kcal");
  assert.equal(sectionEnergy(1050, words), "ca. 1.050 kcal");
  assert.equal(sectionEnergy(null, words), null);
  assert.equal(sectionEnergy(undefined, words), null);
});

test("bodyErrorCode knows the body errors of the core and nothing else", () => {
  assert.equal(bodyErrorCode({ code: "body_height", message: "height" }), "body_height");
  assert.equal(bodyErrorCode({ code: "body_extra_load", message: "load" }), "body_extra_load");
  assert.equal(bodyErrorCode({ code: "wrong_password", message: "wrong" }), null);
  assert.equal(bodyErrorCode("body_height"), null);
  assert.equal(bodyErrorCode(null), null);
  for (const code of ["body_birth_year", "body_height", "body_weight", "body_bike", "body_extra_load", "body_damaged"]) {
    assert.ok(`error.${code}` in de, code);
  }
});

test("syncLine names each state; only the password state has a button", () => {
  assert.deepEqual(syncLine("ready", words), {
    text: "Verschlüsselt auf dem Server · auf diesem Gerät lesbar",
    action: false,
  });
  assert.deepEqual(syncLine("device_only", words), { text: "Nur auf diesem Gerät", action: false });
  assert.deepEqual(syncLine("needs_password", words), {
    text: "Passwort nötig, um mit dem Server abzugleichen",
    action: true,
  });
  assert.deepEqual(syncLine("unreadable", words), {
    text: "Die Körperdaten auf dem Server sind mit einem früheren Passwort verschlüsselt. Öffne ein Gerät, das sie noch hat, oder trage sie hier neu ein.",
    action: false,
  });
});

test("statsEnergyValue: no value is a dash, a tiny one below 10, else about the rounded kcal", () => {
  assert.deepEqual(statsEnergyValue(null, words), { value: "–", unit: "" });
  assert.deepEqual(statsEnergyValue(4, words), { value: "unter 10", unit: "kcal" });
  assert.deepEqual(statsEnergyValue(0, words), { value: "unter 10", unit: "kcal" });
  assert.deepEqual(statsEnergyValue(12400, words), { value: "ca. 12.400", unit: "kcal" });
});

test("statsEnergyText: the energy as one text, null without a value", () => {
  assert.equal(statsEnergyText(null, words), null);
  assert.equal(statsEnergyText(1200, words), "ca. 1.200 kcal");
  assert.equal(statsEnergyText(4, words), "unter 10 kcal");
});

test("statsEnergyNotes: net first, then missing body data or the tours left out", () => {
  const sums = (energy_missing) => ({
    distance_m: 0, ascent_m: 0, descent_m: 0, moving_s: 0, pause_s: 0, tours: 3,
    energy_kcal: 1200, energy_missing,
  });
  assert.deepEqual(statsEnergyNotes(sums(2), false, words), ["zusätzlich zum Grundumsatz", "Körperdaten fehlen"]);
  assert.deepEqual(statsEnergyNotes(sums(1), true, words), ["zusätzlich zum Grundumsatz", "ohne 1 Tour"]);
  assert.deepEqual(statsEnergyNotes(sums(3), true, words), ["zusätzlich zum Grundumsatz", "ohne 3 Touren"]);
  assert.deepEqual(statsEnergyNotes(sums(0), true, words), ["zusätzlich zum Grundumsatz"]);
});
