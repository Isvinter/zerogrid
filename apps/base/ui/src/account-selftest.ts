/**
 * The self-test of accounts (`OUTDOOR_SELFTEST_ACCOUNTS`): signs in with an
 * invitation from "Verbindungen → Server", takes over two tours, a photo folder, a photo
 * calendar and a birthday, looks at the section "Konto", signs out with the calendar
 * open, locks right after typing into a note, tries a wrong
 * password, redeems a second invitation, switches back, and unlocks while
 * the address points elsewhere — all with real mouse and keyboard events.
 * The report holds only `true` or an error code per step: no address, code,
 * password or text of the page. The passwords are made up for this run.
 */
import { calendarsNote, claimQuestion, forgottenNote } from "./account-logic";
import { api, books, calendars, photoFolders } from "./api";
import {
  clickElement,
  elementPng,
  errorCode,
  layoutProblems,
  openConnections,
  openTour,
  openView,
  text,
  until,
  untilCore,
} from "./diagnostics";
import { t } from "./i18n";
import type { ToursPanel } from "./tours";

export interface AccountSelftestSetup {
  address: string;
  /** Invitations for `alex` and `kim`. */
  codes: string[];
  /** Files with two tours, imported before anyone signs in. */
  tours: string[];
  /** Which picture `OUTDOOR_SNAPSHOT` takes: `signin` or `account`. */
  shot: string;
}

const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;

/** A password nobody knows: never part of the code or the report. */
function newPassword(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(12));
  return `Pw-${Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("")}`;
}

/** Types like a person: into the focused field, as one input. */
function typeInto(input: HTMLInputElement | HTMLTextAreaElement, value: string): void {
  input.focus();
  input.select();
  document.execCommand(value === "" ? "delete" : "insertText", false, value);
}

/** Presses Enter in the focused field. */
function pressEnter(input: HTMLElement): void {
  input.focus();
  const init = { key: "Enter", code: "Enter", bubbles: true, cancelable: true };
  input.dispatchEvent(new KeyboardEvent("keydown", init));
  input.dispatchEvent(new KeyboardEvent("keyup", init));
}

/** A real click at this point of the window: it lands on whatever lies on top there. */
function clickAt(x: number, y: number): Element | null {
  const target = document.elementFromPoint(x, y);
  if (!target) return null;
  const init = { clientX: x, clientY: y, bubbles: true, cancelable: true, button: 0 };
  target.dispatchEvent(new MouseEvent("mousedown", { ...init, buttons: 1 }));
  target.dispatchEvent(new MouseEvent("mouseup", init));
  target.dispatchEvent(new MouseEvent("click", init));
  return target;
}

const gateShown = () => !$("account-gate").hidden;
/** Who is signed in, as the account entry at the foot of the rail says; empty while it is hidden. */
const menuName = () => ($("rail-account").hidden ? "" : ($("rail-account").querySelector(".rail-label")?.textContent ?? ""));
const listed = () => document.querySelectorAll("#track-list li[data-id]").length;
const confirmOpen = () => $<HTMLDialogElement>("account-confirm").open;

export async function accountSelfTest(tours: ToursPanel, setup: AccountSelftestSetup, shot: boolean): Promise<void> {
  const steps: Record<string, unknown> = {};
  const report: Record<string, unknown> = { steps };
  const run = async (name: string, check: () => Promise<boolean>) => {
    try {
      steps[name] = await check();
    } catch (e) {
      steps[name] = errorCode(e);
    }
  };
  const alexPassword = newPassword();
  const kimPassword = newPassword();
  const [alexCode = "", kimCode = ""] = setup.codes;
  // Every question of the page is counted.
  let questions = 0;
  new MutationObserver(() => {
    if (confirmOpen()) questions++;
  }).observe($("account-confirm"), { attributes: true, attributeFilter: ["open"] });
  const openAccount = async () => {
    clickElement($("rail-account"));
    await until("section konto", () => !$("view-account").hidden);
  };
  // "Abmelden" is in the section "Konto".
  const lock = async () => {
    await openAccount();
    clickElement($("account-lock"));
  };
  const redeem = async (code: string, password: string) => {
    typeInto($<HTMLInputElement>("account-invite-code"), code);
    typeInto($<HTMLInputElement>("account-invite-password"), password);
    typeInto($<HTMLInputElement>("account-invite-repeat"), password);
    clickElement($("account-invite-submit"));
  };
  const unlock = async (password: string) => {
    typeInto($<HTMLInputElement>("account-password"), password);
    pressEnter($("account-password"));
  };
  const pickChecked = () =>
    document.querySelector<HTMLElement>('#account-picks .account-pick[aria-checked="true"]')?.textContent ?? "";
  const noteTour = async () => {
    for (const li of document.querySelectorAll<HTMLElement>("#track-list li[data-id]")) {
      const detail = await api.trackDetail(li.dataset.id!);
      if (detail.media.some((media) => media.record.kind === "text")) return li.dataset.id!;
    }
    throw new Error("timed out waiting for a tour with a note");
  };
  let calendar = "";
  /** What the open account has: its calendars and birthdays. */
  const ofCalendars = async () => [(await calendars.overview()).calendars.length, (await calendars.preset()).own.length].join();
  const openCalendar = async () => {
    await openView("creative");
    const row = () => document.querySelector<HTMLElement>(`#books-list > li[data-calendar="${calendar}"] .zg-list-head`);
    await until("the calendar in the list", () => row() !== null);
    clickElement(row()!);
    await until("its cover", () => !$("calendar-pane").hidden && $("calendar-stage").querySelector("img") !== null, 60_000);
  };
  const typed = `Vor dem Abmelden getippt ${Date.now()}`;
  let png: number[] = [];
  try {
    await run("seeded_without_owner", async () => {
      await openView("tours");
      await tours.importPaths(setup.tours);
      await until("two tours", () => listed() === 2);
      await photoFolders.add(setup.tours[0].replace(/\/[^/]*$/, ""));
      // Nobody listens there: the real Ollama is not asked.
      await books.setModels("http://127.0.0.1:9", null, null);
      const sources = { tours: true, folders: null };
      const holidays = { land: null, regional: [] };
      await calendars.setPreset({ own: [{ text: "Emma", month: 3, day: 12, kind: { birthday: { born: null } } }], holidays, period: "all", sources });
      const order = { first: [2028, 1] as [number, number], title: "Unser Jahr", below: "", persons: [], holidays };
      calendar = await calendars.create({ order, period: "all", sources }, true);
      await untilCore("the calendar", async () => (await calendars.open(calendar)).entry.stage === "finished", 120_000);
      return !gateShown() && $("rail-account").hidden === true && (await photoFolders.count()) === 1;
    });

    await run("server_offers_accounts", async () => {
      await openConnections();
      await until("server overview", () => !$<HTMLButtonElement>("publish-check").disabled);
      const offeredBefore = !$("account-first").hidden;
      typeInto($<HTMLInputElement>("publish-address"), setup.address);
      clickElement($("publish-check"));
      await until("links to sign in", () => !$("account-first").hidden, 20_000);
      return !offeredBefore;
    });

    await run("claim_asked", async () => {
      clickElement($("account-first-invite"));
      await until("invitation form", () => gateShown() && !$("account-invite-form").hidden);
      const cancelShown = !$("account-gate-cancel").hidden;
      await redeem(alexCode, alexPassword);
      await until("question to take over", confirmOpen, 20_000);
      const wanted = claimQuestion({ tours: 2, routes: 0, flights: 0, gear: 0, modules: 0, folders: 1, persons: 0, calendars: 1, own_days: 1, days_unread: false, reviews: 0 }, null);
      return cancelShown && text("account-confirm-text") === wanted && wanted.includes("2 Touren, 1 Fotoordner, 1 Fotokalender und 1 Eintrag der Geburtstagsliste");
    });

    await run("signed_in_as_alex", async () => {
      clickElement($("account-confirm-yes"));
      await until("signed in", () => !gateShown() && menuName() === "Alex", 20_000);
      report.rail_account = menuName();
      await openView("tours");
      await until("tours of alex", () => listed() === 2);
      return $("account-first").hidden === true && (await photoFolders.count()) === 1 && (await ofCalendars()) === "1,1";
    });

    await run("account_section", async () => {
      await openAccount();
      await until("devices", () => document.querySelectorAll("#account-devices li").length > 0, 20_000);
      const rows = [...document.querySelectorAll("#account-devices li")];
      const here = rows[0]?.querySelector(".this")?.textContent ?? "";
      const line = text("account-line");
      // The account entry stands in the rail below "Einstellungen", which stays pressed; it never is.
      const entry = $("rail-account").getBoundingClientRect();
      const settings = $("rail-settings").getBoundingClientRect();
      const placed =
        $("rail").contains($("rail-account")) &&
        entry.top >= settings.bottom &&
        $("rail-settings").getAttribute("aria-pressed") === "true" &&
        $("rail-account").getAttribute("aria-pressed") !== "true" &&
        $("rail-account").getAttribute("aria-label") === t("account.menu", { name: "Alex" });
      report.lock_in_panel = $("account-panel").contains($("account-lock"));
      report.layout_problems = layoutProblems();
      // "Zurück" of the section is its own button, not the link of the sign-in page.
      const back = document.querySelector<HTMLElement>("#view-account .zg-back")!;
      const backShown = back.offsetParent !== null;
      return (
        placed &&
        backShown &&
        (report.layout_problems as string[]).length === 0 &&
        !$("view-account").hidden &&
        rows.length === 1 &&
        here === t("account.device.this") &&
        rows[0]?.querySelector("button") === null &&
        line.startsWith("Alex (alex) · Server ")
      );
    });
    if (shot && setup.shot === "account") png = await elementPng("sidebar");

    await run("removal_names_the_folder", async () => {
      clickElement($("account-remove"));
      const dialog = $<HTMLDialogElement>("account-remove-dialog");
      await until("remove dialog", () => dialog.open);
      const said = !$("account-remove-folders").hidden && text("account-remove-folders") === forgottenNote(1, 0);
      const calendarToo = text("account-remove-calendars") === calendarsNote({ calendars: 1, own_days: 1, days_unread: false });
      clickElement($("account-remove-cancel"));
      await until("dialog closed", () => !dialog.open);
      return said && calendarToo;
    });

    await run("device_code", async () => {
      clickElement($("account-add-device"));
      await until("device code", () => !$("account-device-code").hidden, 20_000);
      const code = text("account-device-code-text");
      const svg = $("account-device-qr").querySelector("svg") !== null;
      const format = /^[A-HJ-NP-Z2-9]{4}-[A-HJ-NP-Z2-9]{4}-[A-HJ-NP-Z2-9]{4}$/.test(code);
      // The code says what it is for, apart from the one of "Gerät verbinden".
      report.device_code_title = text("account-device-code-title");
      report.device_code_purpose = text("account-device-code-purpose");
      clickElement($("account-device-code-close"));
      return (
        svg &&
        format &&
        text("account-device-code-text") === "" &&
        report.device_code_title === "Gerät am Konto anmelden · Server" &&
        report.device_code_purpose ===
          "Dieser Code meldet Trail oder Sky an deinem Konto am Server an, für den Abgleich unterwegs. Am Gerät: Einstellungen → Konto → „Code scannen“."
      );
    });

    await run("signed_out_with_a_calendar_open", async () => {
      await openCalendar();
      clickElement(document.querySelector<HTMLElement>('#calendar-stage [data-place="title"]')!);
      await until("the field of the title", () => document.activeElement === $("calendar-edit-title"));
      typeInto($<HTMLInputElement>("calendar-edit-title"), "Beim Abmelden getippt");
      await lock();
      await until("sign-in page", gateShown, 20_000);
      const refused = await calendars.open(calendar).then(
        () => false,
        () => true,
      );
      // Nothing of it stays, also not out of sight.
      const left = $("calendar-stage").childElementCount + document.querySelectorAll("#books-list > li, #calendar-entries input").length;
      const fields = ["calendar-edit-title", "calendar-edit-below"].map((id) => $<HTMLInputElement>(id).value).join("");
      const gone = $("calendar-pane").hidden === true && left === 0 && fields === "" && text("calendar-title") === "";
      await unlock(alexPassword);
      await until("signed in as alex", () => !gateShown() && menuName() === "Alex", 20_000);
      const stored = (await calendars.open(calendar)).made?.title === "Beim Abmelden getippt";
      await openCalendar();
      return refused && gone && stored;
    });

    let noteTourId = "";
    await run("locked_right_after_typing", async () => {
      await openView("tours");
      noteTourId = await noteTour();
      await openTour(noteTourId);
      await until("tour open", () => tours.selected()?.record.id === noteTourId);
      // Who was out on the tour: the signed-in person.
      report.subtitle_has_person = text("track-subtitle").endsWith(" · Alex") || text("track-subtitle");
      clickElement($("tab-button-notes"));
      clickElement(document.querySelector<HTMLElement>('#note-list li[data-kind="text"]')!);
      await until("note editor", () => !$("note-editor").hidden);
      typeInto($<HTMLTextAreaElement>("note-text"), typed);
      // At once, without waiting for the note to be saved.
      await lock();
      await until("sign-in page", gateShown, 20_000);
      await until("nothing of alex behind", () => listed() === 0);
      report.rail_account_after_lock = $("rail-account").hidden ? "hidden" : menuName();
      return menuName() === "" && tours.selected() === null && pickChecked() === "Alex";
    });

    await run("list_behind_is_covered", async () => {
      const list = $("track-list").getBoundingClientRect();
      const x = list.left + list.width / 2;
      const y = list.top + Math.min(list.height, 40) / 2;
      const target = clickAt(x, y);
      await new Promise((resolve) => setTimeout(resolve, 300));
      const keys = new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true, cancelable: true });
      document.body.dispatchEvent(keys);
      return (
        target !== null &&
        $("account-gate").contains(target) &&
        $("sidebar").inert &&
        $("main-column").inert &&
        keys.defaultPrevented &&
        tours.selected() === null
      );
    });

    await run("wrong_password", async () => {
      await unlock(`${alexPassword}-falsch`);
      await until("message", () => text("account-message") === t("account.error.wrong_password"), 20_000);
      return gateShown() && $<HTMLInputElement>("account-password").value === "";
    });

    await run("kim_without_claim", async () => {
      const asked = questions;
      clickElement($("account-invite"));
      await until("invitation form", () => !$("account-invite-form").hidden);
      // The link back to the known accounts, and the form again.
      const back = document.querySelector<HTMLElement>("#account-gate .gate-links button[data-i18n='account.back']")!;
      await until("link back", () => !back.hidden, 5000);
      clickElement(back);
      await until("known accounts", () => !$("account-unlock-part").hidden && back.hidden === true);
      clickElement($("account-invite"));
      await until("invitation form", () => !$("account-invite-form").hidden);
      await redeem(kimCode, kimPassword);
      await until("signed in as kim", () => !gateShown() && menuName() === "Kim", 20_000);
      await until("no tours of alex", () => tours.selected() === null && listed() === 0);
      const folders = await photoFolders.count();
      return questions === asked && $("account-gate-cancel").hidden === true && folders === 0 && (await ofCalendars()) === "0,0";
    });

    await run("alex_again_with_note", async () => {
      await lock();
      await until("sign-in page", gateShown, 20_000);
      const picks = [...document.querySelectorAll<HTMLElement>("#account-picks .account-pick")];
      const alex = picks.find((pick) => pick.textContent === "Alex");
      const both = picks.map((pick) => pick.textContent).join(",") === "Alex,Kim" && pickChecked() === "Kim";
      if (shot && setup.shot === "signin") png = await elementPng("account-gate");
      clickElement(alex!);
      await until("alex chosen", () => pickChecked() === "Alex");
      await unlock(alexPassword);
      await until("signed in as alex", () => !gateShown() && menuName() === "Alex", 20_000);
      await until("tours of alex", () => listed() === 2);
      const saved = async () => (await api.trackDetail(noteTourId)).media.some((media) => media.record.text === typed);
      await untilCore("typed note saved", saved, 5000);
      return both && (await ofCalendars()) === "1,1";
    });

    await run("other_server_unlocks_here", async () => {
      await openConnections();
      // Port 1 of this machine: nothing listens there.
      typeInto($<HTMLInputElement>("publish-address"), "127.0.0.1:1");
      clickElement($("publish-check"));
      await until("closed port", () => text("publish-status") === t("publish.problem.unreachable"), 20_000);
      await lock();
      await until("sign-in page", gateShown, 20_000);
      // Signed in last, by the time the core keeps.
      const preselected = pickChecked() === "Alex";
      await unlock(alexPassword);
      await until("signed in as alex", () => !gateShown() && menuName() === "Alex", 20_000);
      await openAccount();
      await until("notice", () => !$("account-notice").hidden);
      // Where the account was made, written as the page writes addresses; never reported.
      const made = /^https?:\/\//i.test(setup.address) ? setup.address : `http://${setup.address}`;
      const server = made.replace(/\/$/, "");
      await until("tours of alex", () => listed() === 2);
      return preselected && text("account-notice") === t("account.other_server", { server });
    });

    // A lock that comes without a change of section, as from outside: the open tour with its
    // menu "⋯" open closes, and no menu stays open behind the sign-in page. No row with the bar
    // of actions can be selected here (no region, no saved route), so the bar is not exercised:
    // it is hidden all along.
    await run("nothing_open_behind_gate", async () => {
      await openView("tours");
      await until("tours of alex", () => listed() === 2);
      await openTour(document.querySelector<HTMLElement>("#track-list li[data-id]")!.dataset.id!);
      clickElement($("track-more"));
      await until("menu of the tour", () => document.querySelector(".zg-menu") !== null);
      const before = !$("view-tours").hidden && tours.selected() !== null;
      await api.accountLock();
      await until("sign-in page", gateShown, 20_000);
      await until("tour closed", () => tours.selected() === null);
      const shown = (selector: string) =>
        [...document.querySelectorAll<HTMLElement>(selector)].some((el) => el.offsetParent !== null);
      report.nothing_open_behind_gate = !shown(".zg-menu") && !shown(".zg-action-bar");
      // Still the same section: only `accountChanged` closed the menu.
      return before && !$("view-tours").hidden && report.nothing_open_behind_gate === true;
    });

    report.ok =
      Object.values(steps).every((value) => value === true) &&
      report.rail_account === "Alex" &&
      report.rail_account_after_lock === "hidden" &&
      report.lock_in_panel === true &&
      report.nothing_open_behind_gate === true &&
      report.subtitle_has_person === true;
  } catch (e) {
    report.ok = false;
    report.error = errorCode(e);
  }
  if (shot) {
    api.log("info", JSON.stringify(report));
    await api.snapshotSave(png);
  } else {
    await api.probeReport(report);
  }
}
