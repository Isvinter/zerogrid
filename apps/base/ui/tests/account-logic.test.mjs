import test from "node:test";
import assert from "node:assert/strict";

const { claimQuestion, claimWhat, forgottenNote, speakWith } = await import("../src/account-logic.ts");
const { de } = await import("../src/i18n/de.ts");

speakWith((key, values = {}) => de[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? "")));

const none = { tours: 0, routes: 0, flights: 0, gear: 0, modules: 0, folders: 0, persons: 0 };

test("what is taken over is counted, photo folders last", () => {
  assert.equal(claimWhat({ ...none, tours: 2 }), "2 Touren");
  assert.equal(claimWhat({ ...none, tours: 2, folders: 1 }), "2 Touren und 1 Fotoordner");
  assert.equal(claimWhat({ ...none, tours: 1, flights: 1, folders: 3 }), "1 Tour, 1 Flug und 3 Fotoordner");
});

test("the question says that the photos themselves stay, if there are folders", () => {
  assert.equal(
    claimQuestion({ ...none, tours: 2 }, null),
    "Auf diesem Rechner sind 2 Touren. Sie gehören künftig zum Konto dieser Einladung. Fortfahren?",
  );
  assert.equal(
    claimQuestion({ ...none, routes: 1 }, "alex"),
    "Die Route auf diesem Rechner gehört künftig zum Konto ‚alex‘. Fortfahren?",
  );
  assert.equal(
    claimQuestion({ ...none, tours: 2, folders: 2 }, "alex"),
    "Auf diesem Rechner sind 2 Touren und 2 Fotoordner. Sie gehören künftig zum Konto ‚alex‘. " +
      "Die Fotos selbst bleiben, wo sie sind. Fortfahren?",
  );
  assert.equal(
    claimQuestion({ ...none, folders: 2 }, null),
    "Auf diesem Rechner sind 2 Fotoordner. Sie gehören künftig zum Konto dieser Einladung. " +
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

test("persons go along by their number, after everything else", () => {
  assert.equal(claimWhat({ ...none, tours: 1, persons: 1 }), "1 Tour und 1 benannte Person");
  assert.equal(claimWhat({ ...none, tours: 2, folders: 2, persons: 3 }), "2 Touren, 2 Fotoordner und 3 benannte Personen");
  assert.equal(
    claimQuestion({ ...none, folders: 1, persons: 2 }, "alex"),
    "Auf diesem Rechner sind 1 Fotoordner und 2 benannte Personen. Sie gehören künftig zum Konto ‚alex‘. " +
      "Die Fotos selbst bleiben, wo sie sind. Fortfahren?",
  );
});

test("persons alone are asked about too, without a word on photos", () => {
  assert.equal(
    claimQuestion({ ...none, persons: 3 }, "alex"),
    "Auf diesem Rechner sind 3 benannte Personen. Sie gehören künftig zum Konto ‚alex‘. Fortfahren?",
  );
  assert.equal(
    claimQuestion({ ...none, persons: 1 }, "alex"),
    "Die benannte Person auf diesem Rechner gehört künftig zum Konto ‚alex‘. Fortfahren?",
  );
  assert.equal(
    claimQuestion({ ...none, persons: 1 }, null),
    "Die benannte Person auf diesem Rechner gehört künftig zum Konto dieser Einladung. Fortfahren?",
  );
});

test("the removal names the photo folders and the persons", () => {
  const stay = "Die Fotos selbst bleiben, wo sie sind.";
  assert.equal(forgottenNote(0, 0), "");
  assert.equal(forgottenNote(1, 0), `Base vergisst 1 Fotoordner und alles, was es über dessen Fotos weiß. ${stay}`);
  assert.equal(forgottenNote(3, 0), `Base vergisst 3 Fotoordner und alles, was es über deren Fotos weiß. ${stay}`);
  assert.equal(forgottenNote(0, 1), `Base vergisst 1 benannte Person und auf welchen Fotos sie ist. ${stay}`);
  assert.equal(forgottenNote(0, 4), `Base vergisst 4 benannte Personen und auf welchen Fotos sie sind. ${stay}`);
  assert.equal(
    forgottenNote(3, 1),
    `Base vergisst 3 Fotoordner und alles, was es über deren Fotos weiß. Dazu vergisst es 1 benannte Person und auf welchen Fotos sie ist. ${stay}`,
  );
  assert.equal(
    forgottenNote(1, 4),
    `Base vergisst 1 Fotoordner und alles, was es über dessen Fotos weiß. Dazu vergisst es 4 benannte Personen und auf welchen Fotos sie sind. ${stay}`,
  );
});
