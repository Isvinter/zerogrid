/**
 * The self-test of the synchronisation (`OUTDOOR_SELFTEST_SYNC`): Base signs
 * in with an invitation, a second device (an app of the kind Trail, see
 * `selftest.rs`) signs in to the same account, and both change the same tour.
 * Everything in Base is done with real mouse and keyboard events; the second
 * device is driven through `selftest_peer`. The report holds only `true` or an
 * error code per step: no address, code, password or text of the page.
 */
import { invoke } from "@tauri-apps/api/core";
import { unsyncedWarning } from "./account";
import { api } from "./api";
import { clickElement, elementPng, errorCode, openView, sleep, text, until, untilCore } from "./diagnostics";
import { t } from "./i18n";
import { syncBacklogText } from "./sync";
import type { ToursPanel } from "./tours";

export interface SyncSelftestSetup {
  address: string;
  /** An invitation for `alex`. */
  code: string;
  /** A tour package, for a tour made in Base. */
  tour: string;
  /** Which picture `OUTDOOR_SNAPSHOT` takes: `account` or `tours`. */
  shot: string;
}

interface PeerTour {
  id: string;
  name: string | null;
  notes: string[];
  photos: number;
}

type PeerRequest =
  | { op: "sign_in"; address: string; password: string }
  | { op: "record_tour"; name: string }
  | { op: "rename"; tour: string; name: string }
  | { op: "add_photo"; tour: string }
  | { op: "delete"; tour: string }
  | { op: "state" };

const peer = <T = null>(request: PeerRequest) => invoke<T>("selftest_peer", { request });
const peerTours = async () => (await peer<{ tours: PeerTour[] }>({ op: "state" })).tours;

const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;

/** A password nobody knows: never part of the code or the report. */
function newPassword(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(12));
  return `Pw-${Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("")}`;
}

/** Types like a person: into the focused field, replacing what is in it, as one input. */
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

const row = (id: string) => document.querySelector<HTMLElement>(`#track-list li[data-id="${CSS.escape(id)}"]`);
const badgeOf = (id: string) => row(id)?.querySelector<HTMLElement>(".tour-sync")?.dataset.state ?? null;
const titleOf = (id: string) => row(id)?.querySelector(".name")?.textContent ?? null;
const listed = () => document.querySelectorAll("#track-list li[data-id]").length;
const menuName = () => ($("account-menu-box").hidden ? "" : text("account-menu"));

export async function syncSelfTest(tours: ToursPanel, setup: SyncSelftestSetup, shot: boolean): Promise<void> {
  const steps: Record<string, unknown> = {};
  const report: Record<string, unknown> = { steps };
  const run = async (name: string, check: () => Promise<boolean>) => {
    try {
      steps[name] = await check();
    } catch (e) {
      steps[name] = errorCode(e);
    }
  };
  const password = newPassword();
  const openMenu = async (entry: "account-open" | "account-lock") => {
    clickElement($("account-menu"));
    await until("menu open", () => !$("account-menu-list").hidden);
    clickElement($(entry));
  };
  const openTour = async (id: string) => {
    clickElement(row(id)!.querySelector<HTMLElement>(".name")!);
    await until("tour open", () => tours.selected()?.record.id === id);
  };
  let png: number[] = [];
  try {
    // One and two of each, as the page writes them.
    await run("count_texts", async () => {
      const backlog = (n: number) => syncBacklogText({ entries: n, uploads: n, downloads: n, elsewhere: n, problems: n });
      const warning = (n: number) => unsyncedWarning({ tours: n, media: n, routes: n, flights: n });
      return (
        backlog(1) ===
          "1 Änderung wird hochgeladen · 1 Datei wird hochgeladen · 1 Datei wird noch geholt · " +
            "1 Datei fehlt noch (auf einem anderen Gerät noch nicht hochgeladen) · " +
            "1 Eintrag mit Problem – „Jetzt abgleichen“ versucht es erneut" &&
        backlog(2) ===
          "2 Änderungen werden hochgeladen · 2 Dateien werden hochgeladen · 2 Dateien werden noch geholt · " +
            "2 Dateien fehlen noch (auf einem anderen Gerät noch nicht hochgeladen) · " +
            "2 Einträge mit Problem – „Jetzt abgleichen“ versucht es erneut" &&
        warning(1) ===
          "Noch nicht am Server: 1 Tour, 1 Foto oder Notiz, 1 Route (wird noch nicht abgeglichen), " +
            "1 Flug (wird noch nicht abgeglichen). Das geht dabei verloren." &&
        warning(2) ===
          "Noch nicht am Server: 2 Touren, 2 Fotos und Notizen, 2 Routen (werden noch nicht abgeglichen), " +
            "2 Flüge (werden noch nicht abgeglichen). Das geht dabei verloren." &&
        backlog(0) === "" &&
        warning(0) === ""
      );
    });

    await run("signed_in_status_shown", async () => {
      await openView("maps");
      await until("server overview", () => !$<HTMLButtonElement>("publish-check").disabled);
      typeInto($<HTMLInputElement>("publish-address"), setup.address);
      clickElement($("publish-check"));
      await until("links to sign in", () => !$("account-first").hidden, 20_000);
      clickElement($("account-first-invite"));
      await until("invitation form", () => !$("account-gate").hidden && !$("account-invite-form").hidden);
      typeInto($<HTMLInputElement>("account-invite-code"), setup.code);
      typeInto($<HTMLInputElement>("account-invite-password"), password);
      typeInto($<HTMLInputElement>("account-invite-repeat"), password);
      clickElement($("account-invite-submit"));
      await until("signed in", () => $("account-gate").hidden && menuName() === "Alex", 20_000);
      await openMenu("account-open");
      await until("section konto", () => !$("view-account").hidden);
      const status = () => text("sync-status");
      await until("sync status", () => status() === t("sync.never") || status().startsWith("✓ abgeglichen "), 20_000);
      const shown = !$("account-sync").hidden && !$("sync-now").hidden;
      // The second device signs in to the same account with the password typed here.
      await peer({ op: "sign_in", address: setup.address, password });
      return shown;
    });
    if (shot && setup.shot === "account") {
      // Both devices listed, after a round, and no message of a later step below.
      await openMenu("account-open");
      await until("two devices", () => document.querySelectorAll("#account-devices li").length === 2, 20_000);
      await until("synced", () => text("sync-status").startsWith("✓ abgeglichen ") && text("sync-backlog") === "", 20_000);
      png = await elementPng("sidebar");
    }

    let tourId = "";
    const firstName = "Tour vom Handy";
    await run("peer_tour_listed_synced", async () => {
      await openView("tours");
      tourId = (await peer<{ id: string }>({ op: "record_tour", name: firstName })).id;
      // No reload of the page, no click: the round brings it.
      await until("tour listed", () => row(tourId) !== null, 30_000);
      await until("tour synced", () => badgeOf(tourId) === "synced", 30_000);
      const tip = row(tourId)!.querySelector<HTMLElement>(".tour-sync")!.title;
      return titleOf(tourId) === firstName && tip === t("sync.badge.synced") && text("message") === "";
    });

    await run("peer_photo_shown", async () => {
      await openTour(tourId);
      const picture = () => document.querySelector<HTMLImageElement>("#filmstrip button[data-id] img");
      await until("photo", () => picture() !== null, 30_000);
      await until("photo drawn", () => picture()!.complete && picture()!.naturalWidth > 0, 15_000);
      return document.querySelectorAll("#filmstrip .photo-pending").length === 0;
    });

    const newName = "In Base benannt";
    const noteText = `Notiz aus Base ${Date.now()}`;
    await run("edits_reach_peer", async () => {
      typeInto($<HTMLInputElement>("track-name"), newName);
      // Leaving the field commits the name, as a person does with Tab.
      $("tab-button-notes").focus();
      clickElement($("tab-button-notes"));
      await until("name in list", () => titleOf(tourId) === newName);
      clickElement($("note-new"));
      await until("note editor", () => !$("note-editor").hidden && document.activeElement === $("note-text"));
      typeInto($<HTMLTextAreaElement>("note-text"), noteText);
      // Leaving the field saves the note.
      $("tab-button-notes").focus();
      await untilCore(
        "peer has name and note",
        async () => {
          const tour = (await peerTours()).find((one) => one.id === tourId);
          return tour?.name === newName && tour.notes.includes(noteText);
        },
        30_000,
      );
      return true;
    });

    const peerName = "Am Handy umbenannt";
    await run("renamed_while_typing", async () => {
      const field = $<HTMLTextAreaElement>("note-text");
      field.focus();
      field.setSelectionRange(field.value.length, field.value.length);
      let expected = field.value;
      let typing = true;
      // Keeps typing, a letter every 250 ms, so that the pause that saves never comes.
      const typist = (async () => {
        let n = 0;
        while (typing) {
          const letter = " abcdefghij"[n++ % 11]!;
          document.execCommand("insertText", false, letter);
          expected += letter;
          await sleep(250);
        }
      })();
      await peer({ op: "rename", tour: tourId, name: peerName });
      try {
        await until(
          "name from peer",
          () => $<HTMLInputElement>("track-name").value === peerName && titleOf(tourId) === peerName,
          30_000,
        );
      } finally {
        typing = false;
        await typist;
      }
      const kept = field.value === expected && document.activeElement === field && expected.length > noteText.length;
      const caret = field.selectionStart === field.value.length;
      // The text saved afterwards is the later change: it reaches the other device.
      $("tab-button-notes").focus();
      await untilCore(
        "peer has typed text",
        async () => {
          const tour = (await peerTours()).find((one) => one.id === tourId);
          return tour?.name === peerName && tour.notes.includes(expected);
        },
        30_000,
      );
      return kept && caret;
    });

    await run("deleted_on_peer", async () => {
      await peer({ op: "delete", tour: tourId });
      await until("tour gone", () => row(tourId) === null, 30_000);
      await until("view closed", () => tours.selected() === null);
      return $("track-detail").hidden && text("message").includes(t("sync.deleted_elsewhere"));
    });

    await run("sync_now", async () => {
      await openMenu("account-open");
      await until("section konto", () => !$("view-account").hidden);
      const button = $<HTMLButtonElement>("sync-now");
      let running = false;
      const watch = new MutationObserver(() => {
        if (button.disabled && text("sync-status") === t("sync.running")) running = true;
      });
      watch.observe(button, { attributes: true, attributeFilter: ["disabled"] });
      await until("button usable", () => !button.disabled, 10_000);
      clickElement(button);
      try {
        await until("round ran", () => running, 10_000);
        await until("synced now", () => !button.disabled && text("sync-status") === "✓ abgeglichen gerade eben", 10_000);
      } finally {
        watch.disconnect();
      }
      return true;
    });

    let baseTour = "";
    await run("base_tour_uploaded", async () => {
      await openView("tours");
      const second = (await peer<{ id: string }>({ op: "record_tour", name: "Zweite Tour vom Handy" })).id;
      await until("second tour", () => badgeOf(second) === "synced", 30_000);
      const before = new Set([...document.querySelectorAll<HTMLElement>("#track-list li[data-id]")].map((li) => li.dataset.id));
      await tours.importPaths([setup.tour]);
      await until("tour imported", () => listed() === before.size + 1);
      baseTour = [...document.querySelectorAll<HTMLElement>("#track-list li[data-id]")]
        .map((li) => li.dataset.id!)
        .find((id) => !before.has(id))!;
      // Uploaded with its photos and notes.
      await until("tour uploaded", () => badgeOf(baseTour) === "synced", 60_000);
      return true;
    });
    if (shot && setup.shot === "tours") png = await elementPng("sidebar");

    await run("remove_wrong_password", async () => {
      await openMenu("account-open");
      await until("section konto", () => !$("view-account").hidden);
      clickElement($("account-remove"));
      const dialog = $<HTMLDialogElement>("account-remove-dialog");
      await until("remove dialog", () => dialog.open);
      const confirm = $<HTMLButtonElement>("account-remove-confirm");
      const wanted = t("account.remove.text", { name: "Alex" });
      const asked = text("account-remove-text") === wanted && confirm.disabled;
      typeInto($<HTMLInputElement>("account-remove-password"), `${password}-falsch`);
      const enabled = !confirm.disabled;
      clickElement(confirm);
      await until("wrong password", () => text("account-remove-message") === t("account.error.wrong_password"), 20_000);
      return asked && enabled && dialog.open && menuName() === "Alex" && $<HTMLInputElement>("account-remove-password").value === "";
    });

    await run("removed_from_computer", async () => {
      typeInto($<HTMLInputElement>("account-remove-password"), password);
      pressEnter($("account-remove-password"));
      await until("no account", () => menuName() === "" && !$<HTMLDialogElement>("account-remove-dialog").open, 20_000);
      await openView("tours");
      await until("list empty", () => listed() === 0);
      const overview = await api.accountOverview();
      return overview.state === "no_accounts" && $("account-gate").hidden === true && $("account-sync").hidden === true;
    });

    await run("peer_has_base_tour", async () => {
      await untilCore("peer has the tour", async () => (await peerTours()).some((one) => one.id === baseTour), 30_000);
      return true;
    });

    report.ok = Object.values(steps).every((value) => value === true);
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
