import test from "node:test";
import assert from "node:assert/strict";

const { claimQuestion, claimWhat, foldersNote, speakWith } = await import("../src/account-logic.ts");
const { de } = await import("../src/i18n/de.ts");

speakWith((key, values = {}) => de[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? "")));

const none = { tours: 0, routes: 0, flights: 0, gear: 0, modules: 0, folders: 0 };

test("what is taken over is counted, photo folders last", () => {
  assert.equal(claimWhat({ ...none, tours: 2 }), "2 Touren");
  assert.equal(claimWhat({ ...none, tours: 2, folders: 1 }), "2 Touren und 1 Fotoordner");
  assert.equal(claimWhat({ ...none, tours: 1, flights: 1, folders: 3 }), "1 Tour, 1 Flug und 3 Fotoordner");
});

test("the question says that the photos themselves stay, if there are folders", () => {
  assert.equal(
    claimQuestion({ ...none, tours: 2 }, null),
    "Die 2 Touren auf diesem Rechner gehören künftig zum Konto dieser Einladung. Fortfahren?",
  );
  assert.equal(
    claimQuestion({ ...none, routes: 1 }, "alex"),
    "Die Route auf diesem Rechner gehört künftig zum Konto ‚alex‘. Fortfahren?",
  );
  assert.equal(
    claimQuestion({ ...none, tours: 2, folders: 2 }, "alex"),
    "Die 2 Touren und 2 Fotoordner auf diesem Rechner gehören künftig zum Konto ‚alex‘. " +
      "Die Fotos selbst bleiben, wo sie sind. Fortfahren?",
  );
  assert.equal(
    claimQuestion({ ...none, folders: 2 }, null),
    "Die 2 Fotoordner auf diesem Rechner gehören künftig zum Konto dieser Einladung. " +
      "Die Fotos selbst bleiben, wo sie sind. Fortfahren?",
  );
});

test("a single photo folder goes without its number", () => {
  const stay = "Die Fotos selbst bleiben, wo sie sind. Fortfahren?";
  assert.equal(
    claimQuestion({ ...none, folders: 1 }, "alex"),
    `Der Fotoordner auf diesem Rechner gehört künftig zum Konto ‚alex‘. ${stay}`,
  );
  assert.equal(
    claimQuestion({ ...none, folders: 1 }, null),
    `Der Fotoordner auf diesem Rechner gehört künftig zum Konto dieser Einladung. ${stay}`,
  );
});

test("the removal names the photo folders", () => {
  assert.equal(foldersNote(0), "");
  assert.equal(
    foldersNote(1),
    "Base vergisst 1 Fotoordner und alles, was es über dessen Fotos weiß. Die Fotos selbst bleiben, wo sie sind.",
  );
  assert.equal(
    foldersNote(3),
    "Base vergisst 3 Fotoordner und alles, was es über deren Fotos weiß. Die Fotos selbst bleiben, wo sie sind.",
  );
});
