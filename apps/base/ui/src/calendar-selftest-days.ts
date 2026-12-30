/** The self-test of the birthdays: they are typed on while they are being stored, and nothing is lost. */
import { calendars, type StoredPreset } from "./api";
import { click, seen } from "./books-selftest";
import { choose, clickTwice, input, instead, NO_MS, shown, SHOWN_MS } from "./calendar-selftest-tools";
import { pressKey, sleep, text, until } from "./diagnostics";
import { t } from "./i18n";
import { $, all, typeInto } from "./messages-selftest-tools";
import { allTrue } from "./photo-selftest-tools";

/** Fills in the fields of the dialog and presses "Hinzufügen". */
export function enterDay({ name, day, month }: { name: string; day: number; month: number }, kind: "birthday" | "yearly" | "once" = "birthday", year = ""): void {
  choose("days-kind", kind);
  typeInto(input("days-text"), name);
  // First the list of names, else it lies over the rest.
  if (shown($("days-fields").querySelector(".name-field-list"))) pressKey("Escape");
  choose("days-day", String(day));
  choose("days-month", String(month));
  if (year !== "") typeInto(input("days-year"), year);
  click($("days-add"));
}

/** What is typed right after Enter is not lost, however long storing takes and whether it works or not. */
export async function typedOn(): Promise<unknown> {
  const { setPreset } = calendars;
  const slowly = { setPreset: (...list: Parameters<typeof setPreset>) => sleep(NO_MS).then(() => setPreset(...list)) };
  const fails = { setPreset: () => sleep(NO_MS).then((): Promise<StoredPreset> => Promise.reject({ code: "io", message: "x" })) };
  const own = async () => (await calendars.preset()).own.map(({ text: name }) => name);
  const name = input("days-text");
  const day = (who: string) => ({ name: who, day: 5, month: 5 });

  click($("calendar-new-days-open"));
  await until("the dialog", () => $<HTMLDialogElement>("days-dialog").open && seen("days-fields"));
  const typed = await instead(calendars, slowly, async () => {
    enterDay(day("Tante"));
    typeInto(name, "On");
    // Another one before the first is there.
    enterDay(day("Onkel"));
    typeInto(name, "Pa");
    await until("both", () => all("#days-rows tr").length === 6, SHOWN_MS);
    return name.value === "Pa" && !seen("days-wrong");
  });
  // A held Enter asks for nothing in any of the fields.
  const held = ["days-text", "days-year", "days-day"].every((field) => {
    const key = new KeyboardEvent("keydown", { key: "Enter", repeat: true, bubbles: true, cancelable: true });
    return !$(field).dispatchEvent(key);
  });
  typeInto(name, "");
  const [lost, kept] = await instead(calendars, fails, async () => {
    enterDay(day("Nichte"));
    typeInto(name, "Pa");
    await until("what is not stored", () => text("days-unstored").includes("Nichte"), SHOWN_MS);
    const both = name.value === "Pa" && text("days-wrong").startsWith(t("error.io"));
    // With nothing new in the fields it comes back into them.
    typeInto(name, "");
    enterDay(day("Neffe"));
    await until("the fields as they were", () => name.value === "Neffe" && $<HTMLSelectElement>("days-day").value === "5", SHOWN_MS);
    return [both, text("days-wrong").startsWith(t("error.io")) && !(await own()).includes("Neffe")];
  });
  // "Fertig" stores what is in the fields and what is not.
  click($("days-done"));
  await until("the form", () => !$<HTMLDialogElement>("days-dialog").open, SHOWN_MS);
  const stored = ["Tante", "Onkel", "Nichte", "Neffe"];
  const names = await own();
  const once = stored.every((one) => names.filter((other) => other === one).length === 1);

  click($("calendar-new-days-open"));
  await until("the dialog", () => $<HTMLDialogElement>("days-dialog").open && all("#days-rows tr").length === 8);
  choose("days-kind", "yearly");
  typeInto(name, "Ausflug");
  choose("days-day", "6");
  choose("days-month", "5");
  clickTwice($("days-add"));
  await until("the ninth", () => all("#days-rows tr").length === 9);
  await sleep(NO_MS);
  const twice = !seen("days-wrong") && all("#days-rows tr").length === 9;
  for (const one of [...stored, "Ausflug"]) {
    const row = all("#days-rows tr").find((other) => other.querySelector(".days-text")!.textContent === one)!;
    click(row.querySelector<HTMLElement>(".icon")!);
    await until("that it is gone", () => !row.isConnected && !text("days-rows").includes(one));
  }
  click($("days-done"));
  await until("the form", () => !$<HTMLDialogElement>("days-dialog").open);
  return allTrue({ typed, held, lost, kept, once, twice, left: (await own()).length === 4 }, { names });
}
