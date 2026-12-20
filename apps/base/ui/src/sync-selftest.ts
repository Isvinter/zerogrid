/**
 * The self-test of the synchronisation (`OUTDOOR_SELFTEST_SYNC`): Base signs
 * in with an invitation, a second device (an app of the kind Trail, see
 * `selftest.rs`) signs in to the same account, and both change the same tour
 * and the same route. With its access the second device also sends and
 * deletes flight recordings, as Sky does.
 * Everything in Base is done with real mouse and keyboard events; the second
 * device is driven through `selftest_peer`. The report holds only `true` or an
 * error code per step: no address, code, password or text of the page.
 */
import { invoke } from "@tauri-apps/api/core";
import { unsyncedWarning } from "./account";
import { api, type LatLon } from "./api";
import {
  barAction,
  barState,
  clickElement,
  deleteInMenu,
  elementPng,
  errorCode,
  gate,
  openConnections,
  openTour as openTourRow,
  openView,
  selectRow,
  sleep,
  text,
  until,
  untilCore,
} from "./diagnostics";
import { distance } from "./format";
import { t } from "./i18n";
import type { MapView } from "./map";
import type { RoutePanel } from "./route";
import { syncBacklogText } from "./sync";
import type { ToursPanel } from "./tours";

export interface SyncSelftestSetup {
  address: string;
  /** An invitation for `alex`. */
  code: string;
  /** A tour package, for a tour made in Base. */
  tour: string;
  /** Which picture `OUTDOOR_SNAPSHOT` takes: `account`, `tours` or `routes`. */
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
  | { op: "state" }
  | { op: "save_route"; route: string | null; name: string; waypoints: LatLon[] }
  | { op: "routes" }
  | { op: "delete_route"; route: string }
  | { op: "send_recording"; file: string }
  | { op: "delete_recording"; recording: string }
  | { op: "server_item"; id: string }
  | { op: "change_flight"; id: string; fields: Record<string, string> }
  | { op: "add_gear"; name: string }
  | { op: "delete_gear"; gear: string }
  | { op: "add_module"; name: string; gear: string[] }
  | { op: "pack_checked"; route: string; gear: string; checked: boolean }
  | { op: "pack_ticks"; route: string };

/** An entry as the server has it. */
interface PeerItem {
  kind: string;
  deleted: boolean;
  data: Record<string, unknown> | null;
}

const peer = <T = null>(request: PeerRequest) => invoke<T>("selftest_peer", { request });
const peerTours = async () => (await peer<{ tours: PeerTour[] }>({ op: "state" })).tours;
/** Holds `sync:routes` back (`true`, answers what is held) or sends what was held (`false`). */
const holdRouteEvents = (hold: boolean) => invoke<string[]>("selftest_hold_routes", { hold });
const peerRoutes = async () => (await peer<{ routes: { id: string; distance_m: number }[] }>({ op: "routes" })).routes;
/** Sends a recording of `fixtures/flights` from the second device, as Sky does; with the flight Base makes of it. */
const peerSendRecording = (file: string) =>
  peer<{ recording: string; flight: string }>({ op: "send_recording", file });
/** What the server has of an entry; `null` for nothing. */
const serverItem = async (id: string) => (await peer<{ item: PeerItem | null }>({ op: "server_item", id })).item;
/** Saves a straight route at the second device; a new one if `route` is `null`. */
const peerSaveRoute = (route: string | null, name: string, waypoints: LatLon[]) =>
  peer<{ id: string; distance_m: number }>({ op: "save_route", route, name, waypoints });

/** Makes a piece of gear (without weight) at the second device. */
const peerAddGear = async (name: string) => (await peer<{ id: string }>({ op: "add_gear", name })).id;
/** The gear ticked in the packing list of `route` at the second device. */
const peerTicks = async (route: string) => (await peer<{ ticked: string[] }>({ op: "pack_ticks", route })).ticked;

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
const titleOf = (id: string) => row(id)?.querySelector(".zg-list-title")?.textContent ?? null;
const listed = () => document.querySelectorAll("#track-list li[data-id]").length;
/** Who is signed in, as the account entry at the foot of the rail says; empty while it is hidden. */
const menuName = () => ($("rail-account").hidden ? "" : ($("rail-account").querySelector(".rail-label")?.textContent ?? ""));
const routeRow = (id: string) => document.querySelector<HTMLElement>(`#route-list li[data-id="${CSS.escape(id)}"]`);
const routeBadge = (id: string) => routeRow(id)?.querySelector<HTMLElement>(".tour-sync") ?? null;
const routeTitle = (row: HTMLElement) => row.querySelector(".zg-list-title")?.textContent ?? null;

/** Loads a saved route as a user does: select its row, then "Laden" in the bar. */
async function loadRoute(id: string): Promise<void> {
  await selectRow("route-list", id);
  await barAction("load");
}

/** Clicks the map at `at` with real mouse events on its canvas, as `clickMap` in `diagnostics.ts`. */
async function clickMapAt(view: MapView, at: LatLon): Promise<void> {
  const canvas = view.map.getCanvas();
  const box = canvas.getBoundingClientRect();
  const { x, y } = view.map.project([at.lon, at.lat]);
  for (const type of ["mousedown", "mouseup", "click"]) {
    canvas.dispatchEvent(new MouseEvent(type, { clientX: box.left + x, clientY: box.top + y, bubbles: true, button: 0 }));
  }
  await sleep(150);
}

export async function syncSelfTest(
  view: MapView,
  route: RoutePanel,
  tours: ToursPanel,
  setup: SyncSelftestSetup,
  shot: boolean,
): Promise<void> {
  const steps: Record<string, unknown> = {};
  const report: Record<string, unknown> = { steps };
  const run = async (name: string, check: () => Promise<unknown>) => {
    try {
      steps[name] = await check();
    } catch (e) {
      steps[name] = errorCode(e);
    }
  };
  const password = newPassword();
  const openAccount = async () => {
    clickElement($("rail-account"));
    await until("section konto", () => !$("view-account").hidden);
  };
  const openTour = async (id: string) => {
    await openTourRow(id);
    await until("tour open", () => tours.selected()?.record.id === id);
  };
  let png: number[] = [];
  try {
    // One and two of each, as the page writes them.
    await run("count_texts", async () => {
      const backlog = (n: number) => syncBacklogText({ entries: n, uploads: n, downloads: n, elsewhere: n, problems: n });
      const warning = (n: number, body = false) =>
        unsyncedWarning({ tours: n, media: n, routes: n, flights: n, gear: n, modules: n, lists: n, body });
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
          "Noch nicht am Server: 1 Tour, 1 Foto oder Notiz, 1 Route, 1 Flug, 1 Gegenstand, 1 Modul, 1 Packliste. " +
            "Das geht dabei verloren." &&
        warning(2) ===
          "Noch nicht am Server: 2 Touren, 2 Fotos und Notizen, 2 Routen, 2 Flüge, 2 Gegenstände, 2 Module, 2 Packlisten. " +
            "Das geht dabei verloren." &&
        warning(0) === "" &&
        warning(0, true) ===
          "Die Körperdaten auf diesem Rechner liegen nicht sicher lesbar am Server und gehen dabei verloren." &&
        warning(1, true) ===
          "Noch nicht am Server: 1 Tour, 1 Foto oder Notiz, 1 Route, 1 Flug, 1 Gegenstand, 1 Modul, 1 Packliste. " +
            "Das geht dabei verloren. " +
            "Die Körperdaten auf diesem Rechner liegen nicht sicher lesbar am Server und gehen dabei verloren." &&
        t("flights.delete.everywhere") === "Er wird auch am Server und in Sky gelöscht." &&
        t("pane.pending") === "Die Aufzeichnung wird noch geholt …" &&
        t("route.changed_elsewhere") ===
          "Diese Route wurde auf einem anderen Gerät geändert. „Speichern“ legt deine Fassung als neue Route an." &&
        t("route.deleted_elsewhere") === "Diese Route wurde auf einem anderen Gerät gelöscht." &&
        t("route.saved_as_new") ===
          "Diese Route wurde auf einem anderen Gerät geändert. Deine Fassung ist als neue Route gespeichert." &&
        t("route.not_saved") === "Nicht gespeichert: Vor dem Speichern wurde eine andere Route geöffnet oder neu begonnen" &&
        t("route.saved_after_delete") ===
          "Diese Route wurde auf einem anderen Gerät gelöscht. Deine Fassung ist als neue Route gespeichert." &&
        backlog(0) === "" &&
        warning(0) === ""
      );
    });

    await run("signed_in_status_shown", async () => {
      await openConnections();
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
      await openAccount();
      const status = () => text("sync-status");
      await until("sync status", () => status() === t("sync.never") || status().startsWith("✓ abgeglichen "), 20_000);
      const shown = !$("account-sync").hidden && !$("sync-now").hidden;
      // The second device signs in to the same account with the password typed here.
      await peer({ op: "sign_in", address: setup.address, password });
      return shown;
    });
    if (shot && setup.shot === "account") {
      // Both devices listed, after a round, and no message of a later step below.
      await openAccount();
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

    await run("name_follows", async () =>
      $<HTMLInputElement>("track-name").value === peerName && titleOf(tourId) === peerName,
    );

    // A photo from the other device: the tab and its grid count it, the note being typed stays.
    await run("photos_tab_label_follows", async () => {
      const field = $<HTMLTextAreaElement>("note-text");
      field.focus();
      field.setSelectionRange(field.value.length, field.value.length);
      document.execCommand("insertText", false, " weiter");
      const typed = field.value;
      const label = () => $("tab-button-photos").textContent;
      const before = label();
      await peer({ op: "add_photo", tour: tourId });
      await until("photo counted", () => label() === "Fotos (2)", 30_000);
      const grid = $("tab-photos").querySelectorAll("button[data-id]").length;
      const kept = field.value === typed && document.activeElement === field;
      $("tab-button-notes").focus();
      return (before === "Fotos (1)" && grid === 2 && kept) || { before, now: label(), grid, kept };
    });

    await run("back_on_list_after_remote_delete", async () => {
      // The menu "⋯" is open when the tour goes.
      clickElement($("track-more"));
      const menuOpen = document.querySelector(".zg-menu") !== null;
      await peer({ op: "delete", tour: tourId });
      await until("tour gone", () => row(tourId) === null, 30_000);
      await until("view closed", () => tours.selected() === null);
      return (
        menuOpen &&
        $("track-detail").hidden &&
        !$("tours").hidden &&
        document.querySelector(".zg-menu") === null &&
        text("message").includes(t("sync.deleted_elsewhere"))
      );
    });

    await run("sync_now", async () => {
      await openAccount();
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

    // Straight routes in a corner of the Alps: each plan of the second device is longer.
    const a = { lat: 47.42, lon: 10.98 };
    const b = { lat: 47.43, lon: 10.99 };
    const c = { lat: 47.44, lon: 10.99 };
    const d = { lat: 47.44, lon: 11.01 };
    const e = { lat: 47.45, lon: 11.0 };
    const routeName = "Route vom Handy";
    let routeId = "";
    const shownDistance = () => document.querySelector("#route-stats")?.textContent ?? "";
    const waypoints = () => view.waypointPositions();
    const sameWaypoints = (one: LatLon[], other: LatLon[]) =>
      one.length === other.length &&
      one.every((p, i) => Math.abs(p.lat - other[i]!.lat) < 1e-9 && Math.abs(p.lon - other[i]!.lon) < 1e-9);
    await run("peer_route_listed_synced", async () => {
      await openView("plan");
      routeId = (await peerSaveRoute(null, routeName, [a, b])).id;
      // The section stays open, nothing is clicked: the round brings it.
      await until("route listed", () => routeRow(routeId) !== null, 30_000);
      await until("route synced", () => routeBadge(routeId)?.dataset.state === "synced", 30_000);
      const name = routeTitle(routeRow(routeId)!);
      return name === routeName && routeBadge(routeId)!.title === t("sync.badge.synced");
    });
    if (shot && setup.shot === "routes") png = await elementPng("sidebar");

    await run("peer_plan_followed", async () => {
      await loadRoute(routeId);
      await until("route loaded", () => waypoints().length === 2 && !$("route-result").hidden);
      const longer = await peerSaveRoute(routeId, routeName, [a, b, c]);
      await until("new plan shown", () => waypoints().length === 3 && shownDistance().includes(distance(longer.distance_m)), 30_000);
      const planned = await api.routePlanned();
      // The list was drawn again by the round: the loaded route stays selected with its bar.
      const selected = routeRow(routeId)?.hasAttribute("data-selected") === true && barState()?.title === routeName;
      return (
        selected &&
        longer.id === routeId &&
        planned?.id === routeId &&
        !text("message").includes(t("route.changed_elsewhere"))
      );
    });

    let third = { id: "", distance_m: 0 };
    await run("edited_route_detached", async () => {
      const before = shownDistance();
      clickElement($("route-edit"));
      await until("picking", () => $("route-edit").textContent === t("route.edit.stop"));
      view.map.jumpTo({ center: [d.lon, d.lat] });
      await sleep(250);
      await clickMapAt(view, d);
      clickElement($("route-edit"));
      // The plan with the new waypoint is computed: the core holds it as edited.
      await until("waypoint added", () => waypoints().length === 4 && shownDistance() !== before, 15_000);
      const edited = waypoints();
      third = await peerSaveRoute(routeId, routeName, [a, c]);
      await until("told", () => text("message") === t("route.changed_elsewhere"), 30_000);
      const planned = await api.routePlanned();
      return sameWaypoints(waypoints(), edited) && planned !== null && planned.id === null;
    });

    const ownName = "Meine Fassung";
    let ownId = "";
    await run("saved_as_new_route", async () => {
      const kept = waypoints();
      typeInto($<HTMLInputElement>("route-name"), ownName);
      clickElement($("route-save"));
      const own = () =>
        [...document.querySelectorAll<HTMLElement>("#route-list li[data-id]")].find(
          (li) => routeTitle(li) === ownName,
        );
      await until("own route listed", () => own() !== undefined);
      ownId = own()!.dataset.id!;
      // The plan of the other device stays as it is, here and there.
      await untilCore(
        "peer has both",
        async () => {
          const routes = await peerRoutes();
          const theirs = routes.find((one) => one.id === routeId);
          return routes.some((one) => one.id === ownId) && theirs?.distance_m === third.distance_m;
        },
        30_000,
      );
      const planned = await api.routePlanned();
      return (
        ownId !== routeId &&
        routeRow(routeId) !== null &&
        planned?.id === ownId &&
        sameWaypoints(waypoints(), kept) &&
        text("message") === t("route.saved")
      );
    });

    await run("loaded_deleted_on_peer", async () => {
      const kept = waypoints();
      // Selected while it goes: the bar goes with it.
      await selectRow("route-list", ownId);
      const barBefore = barState()?.title === ownName;
      await peer({ op: "delete_route", route: ownId });
      await until("told", () => text("message") === t("route.deleted_elsewhere"), 30_000);
      const planned = await api.routePlanned();
      return (
        barBefore &&
        barState() === null &&
        routeRow(ownId) === null &&
        sameWaypoints(waypoints(), kept) &&
        planned !== null &&
        planned.id === null
      );
    });

    // A change undone is still a change here: the core takes the new plan in
    // (its plan is the saved one again), and the page lets the route go all
    // the same. The same as the core taking it in while a plan is computed here.
    let fourth = { id: "", distance_m: 0 };
    await run("undone_edit_detached", async () => {
      await loadRoute(routeId);
      await until("route loaded", () => waypoints().length === 2 && shownDistance().includes(distance(third.distance_m)));
      // What the page saves after loading is the saved request itself.
      if (await api.routeIsUnsaved(route.shownRequest())) return false;
      const before = shownDistance();
      const kept = waypoints();
      clickElement($("route-edit"));
      await until("picking", () => $("route-edit").textContent === t("route.edit.stop"));
      view.map.jumpTo({ center: [e.lon, e.lat] });
      await sleep(250);
      await clickMapAt(view, e);
      clickElement($("route-edit"));
      await until("waypoint added", () => waypoints().length === 3 && shownDistance() !== before, 15_000);
      clickElement($("route-undo"));
      await until("waypoint removed", () => waypoints().length === 2 && shownDistance() === before, 15_000);
      const asSaved = await api.routePlanned();
      const unedited = asSaved?.id === routeId && !(await api.routeIsUnsaved(asSaved.plan.request));
      fourth = await peerSaveRoute(routeId, routeName, [a, b]);
      await until("told", () => text("message") === t("route.changed_elsewhere"), 30_000);
      const planned = await api.routePlanned();
      return (
        unedited &&
        sameWaypoints(waypoints(), kept) &&
        planned !== null &&
        planned.id === null &&
        sameWaypoints(planned.plan.request.waypoints, kept)
      );
    });

    let copyId = "";
    // "Speichern" after the core took a newer plan in, before the page is told
    // (the event is held back): the screen's version is stored as a new route.
    await run("save_before_round_told", async () => {
      await loadRoute(routeId);
      await until("route loaded", () => waypoints().length === 2 && shownDistance().includes(distance(fourth.distance_m)));
      const kept = waypoints();
      const ids = () => [...document.querySelectorAll<HTMLElement>("#route-list li[data-id]")].map((li) => li.dataset.id!);
      const before = new Set(ids());
      let newer = { id: "", distance_m: 0 };
      let own = "";
      let inCore: string | null = null;
      try {
        await holdRouteEvents(true);
        newer = await peerSaveRoute(routeId, routeName, [a, b, d]);
        await untilCore("round took it", async () => (await holdRouteEvents(true)).includes(routeId), 30_000);
        clickElement($("route-save"));
        await until("told", () => text("message") === t("route.saved_as_new"), 15_000);
        await until("own listed", () => ids().some((id) => !before.has(id)));
        own = ids().find((id) => !before.has(id))!;
        copyId = own;
        inCore = await api.routeLoaded();
      } finally {
        await holdRouteEvents(false);
      }
      // The held event names the route the page no longer stands for: nothing changes.
      await sleep(1000);
      await untilCore(
        "peer keeps its plan and has the new route",
        async () => {
          const routes = await peerRoutes();
          return routes.some((one) => one.id === own) && routes.find((one) => one.id === routeId)?.distance_m === newer.distance_m;
        },
        30_000,
      );
      return (
        inCore === own &&
        (await api.routeLoaded()) === own &&
        text("message") === t("route.saved_as_new") &&
        sameWaypoints(waypoints(), kept)
      );
    });

    // "Speichern" while a round is handled, after the page read the newer plan
    // (the core takes it as shown) and before it shows it: the newer plan is
    // shown and stays the saved one, no old plan is written over it.
    await run("save_while_plan_read", async () => {
      const old = (await peerRoutes()).find((one) => one.id === routeId)?.distance_m ?? 0;
      await loadRoute(routeId);
      await until("route loaded", () => waypoints().length === 3 && shownDistance().includes(distance(old)));
      const listedBefore = document.querySelectorAll("#route-list li[data-id]").length;
      const realPlanned = api.routePlanned;
      const answer = gate();
      let reads = 0;
      let newest = { id: "", distance_m: 0 };
      try {
        await holdRouteEvents(true);
        newest = await peerSaveRoute(routeId, routeName, [a, b, c]);
        await untilCore("round took it", async () => (await holdRouteEvents(true)).includes(routeId), 30_000);
        api.routePlanned = async () => {
          const planned = await realPlanned();
          reads++;
          await answer.opened;
          return planned;
        };
        await holdRouteEvents(false);
        await until("plan read", () => reads === 1, 15_000);
        clickElement($("route-save"));
        answer.open();
        await until("saved", () => text("message") === t("route.saved"), 15_000);
      } finally {
        api.routePlanned = realPlanned;
        answer.open();
        await holdRouteEvents(false);
      }
      const stored = (await api.routesList()).find((one) => one.id === routeId);
      await until("uploaded", () => routeBadge(routeId)?.dataset.state === "synced", 30_000);
      await sleep(1000);
      const atPeer = (await peerRoutes()).find((one) => one.id === routeId);
      return (
        newest.distance_m !== old &&
        reads === 1 &&
        document.querySelectorAll("#route-list li[data-id]").length === listedBefore &&
        (await api.routeLoaded()) === routeId &&
        sameWaypoints(waypoints(), [a, b, c]) &&
        shownDistance().includes(distance(newest.distance_m)) &&
        stored !== undefined &&
        Math.abs(stored.distance_m - newest.distance_m) < 1 &&
        atPeer?.distance_m === newest.distance_m
      );
    });

    // "Speichern" while another route is being loaded (the core has loaded it,
    // the page does not show it yet): neither saved route is overwritten, the
    // screen is stored as a new route.
    await run("save_while_loading", async () => {
      const shown = waypoints();
      const record = async (id: string) => (await api.routesList()).find((one) => one.id === id);
      const [pageBefore, otherBefore] = [await record(routeId), await record(copyId)];
      const ids = () => [...document.querySelectorAll<HTMLElement>("#route-list li[data-id]")].map((li) => li.dataset.id!);
      const before = new Set(ids());
      const realLoad = api.routeLoad;
      const answer = gate();
      let loads = 0;
      let inCoreWhileLoading: string | null = null;
      try {
        api.routeLoad = async (id) => {
          const plan = await realLoad(id);
          loads++;
          await answer.opened;
          return plan;
        };
        await loadRoute(copyId);
        await until("load held", () => loads === 1, 15_000);
        inCoreWhileLoading = await api.routeLoaded();
        clickElement($("route-save"));
        answer.open();
        await until("own listed", () => ids().some((id) => !before.has(id)), 15_000);
      } finally {
        api.routeLoad = realLoad;
        answer.open();
      }
      const stored = ids().find((id) => !before.has(id))!;
      await untilCore("core on the new route", async () => (await api.routeLoaded()) === stored);
      const [pageAfter, otherAfter, storedRecord] = [await record(routeId), await record(copyId), await record(stored)];
      const planned = await api.routePlanned();
      return (
        inCoreWhileLoading === copyId &&
        pageBefore !== undefined &&
        otherBefore !== undefined &&
        pageBefore.distance_m !== otherBefore.distance_m &&
        pageAfter?.distance_m === pageBefore.distance_m &&
        pageAfter.name === pageBefore.name &&
        otherAfter?.distance_m === otherBefore.distance_m &&
        otherAfter.name === otherBefore.name &&
        storedRecord !== undefined &&
        Math.abs(storedRecord.distance_m - pageBefore.distance_m) < 1 &&
        ids().length === before.size + 1 &&
        sameWaypoints(waypoints(), shown) &&
        planned?.id === stored &&
        sameWaypoints(planned.plan.request.waypoints, shown)
      );
    });

    // Gear, a module and the packing list of the synced route from the second
    // device: they come while a form is typed in, without a click.
    const peerGear = { lamp: "", jacket: "", bivy: "", spare: "" };
    const gearRow = (id: string) => document.querySelector<HTMLElement>(`#gear-list li[data-gear="${CSS.escape(id)}"]`);
    const gearTab = (tab: "items" | "modules") => clickElement(document.querySelector<HTMLElement>(`#gear-tabs [data-tab="${tab}"]`)!);
    await run("peer_gear_shown_while_typing", async () => {
      await openView("gear");
      clickElement($("gear-add"));
      const name = $<HTMLInputElement>("gear-name");
      await until("form open", () => document.activeElement === name);
      const typed = "Halb getippt";
      typeInto(name, typed);
      peerGear.lamp = await peerAddGear("Stirnlampe vom Handy");
      peerGear.jacket = await peerAddGear("Regenjacke vom Handy");
      peerGear.bivy = await peerAddGear("Biwaksack vom Handy");
      peerGear.spare = await peerAddGear("Ersatzakku vom Handy");
      const module = (
        await peer<{ id: string }>({ op: "add_module", name: "Basis vom Handy", gear: [peerGear.lamp, peerGear.jacket] })
      ).id;
      await peer({ op: "pack_checked", route: routeId, gear: peerGear.lamp, checked: true });
      await until("gear listed", () => gearRow(peerGear.spare) !== null, 30_000);
      const kept = name.value === typed && document.activeElement === name && name.selectionStart === typed.length;
      clickElement($("gear-cancel"));
      gearTab("modules");
      const moduleRow = () => document.querySelector(`#module-list li[data-module="${CSS.escape(module)}"]`);
      await until("module listed", () => !$("gear-modules").hidden && moduleRow() !== null, 30_000);
      const moduleName = moduleRow()?.querySelector(".zg-list-title")?.textContent;
      gearTab("items");
      await until("items tab", () => !$("gear-items").hidden);
      return kept && gearRow(peerGear.lamp) !== null && gearRow(peerGear.jacket) !== null && moduleName === "Basis vom Handy";
    });

    // The second device deletes the item whose form is open here with typed
    // text: the form closes, the message line says why, the focus is on "+".
    await run("gear_form_closed_when_deleted_elsewhere", async () => {
      clickElement(gearRow(peerGear.spare)!.querySelector<HTMLElement>(".zg-list-head")!);
      const name = $<HTMLInputElement>("gear-name");
      await until("form open", () => document.activeElement === name);
      typeInto(name, "Ersatzakku, geändert");
      await peer({ op: "delete_gear", gear: peerGear.spare });
      await until("form closed", () => document.getElementById("gear-form") === null, 30_000);
      return (
        gearRow(peerGear.spare) === null &&
        text("message") === "Dieser Gegenstand wurde auf einem anderen Gerät gelöscht." &&
        $("message").className !== "error" &&
        document.activeElement === $("gear-add")
      );
    });

    const tick = (gear: string) => document.getElementById(`pack-item-${gear}`) as HTMLInputElement | null;
    await run("peer_list_shown", async () => {
      await openView("plan");
      await selectRow("route-list", routeId);
      await barAction("pack");
      await until("packing list shown", () => !$("view-plan-pack").hidden && text("pack-route") === routeName);
      await until("tick shown", () => tick(peerGear.lamp)?.checked === true, 30_000);
      return tick(peerGear.jacket)?.checked === false && text("pack-progress") === "1 von 2 gepackt";
    });

    await run("base_tick_reaches_peer", async () => {
      clickElement(tick(peerGear.jacket)!);
      await until("ticked", () => tick(peerGear.jacket)?.checked === true && text("pack-progress") === "2 von 2 gepackt");
      await untilCore(
        "peer has both ticks",
        async () => {
          const ticked = await peerTicks(routeId);
          return ticked.length === 2 && ticked.includes(peerGear.lamp) && ticked.includes(peerGear.jacket);
        },
        30_000,
      );
      return tick(peerGear.lamp)?.checked === true && tick(peerGear.jacket)?.checked === true;
    });

    // The second device deletes the gear the open panel offers: it goes from
    // there by itself, without a message, and the list stays open.
    await run("deleted_gear_leaves_open_panel", async () => {
      clickElement($("pack-add"));
      const offered = () => document.getElementById(`pack-add-${peerGear.bivy}`) !== null;
      await until("bivy offered", offered);
      const message = text("message");
      await peer({ op: "delete_gear", gear: peerGear.bivy });
      await until("bivy gone", () => !offered(), 30_000);
      const right =
        !$("view-plan-pack").hidden &&
        !$("pack-add-panel").hidden &&
        text("message") === message &&
        tick(peerGear.lamp)?.checked === true;
      clickElement($("pack-add-close"));
      clickElement(document.querySelector<HTMLElement>("#view-plan-pack [data-back]")!);
      await until("back in plan", () => !$("view-plan").hidden);
      return right;
    });

    await run("route_deleted_reaches_peer", async () => {
      // With an account "Löschen" asks first: it deletes on all devices.
      const asked: string[] = [];
      route.autoConfirm = (question) => (asked.push(question), true);
      try {
        await selectRow("route-list", routeId);
        await barAction("delete");
        await until("route gone", () => routeRow(routeId) === null);
      } finally {
        route.autoConfirm = null;
      }
      if (JSON.stringify(asked) !== JSON.stringify([t("route.delete.confirm", { name: routeName })])) return false;
      if (barState() !== null) return false;
      await untilCore("peer lost the route", async () => !(await peerRoutes()).some((one) => one.id === routeId), 30_000);
      return true;
    });

    // Flights: the second device sends recordings as Sky does.
    let flight = { recording: "", flight: "" };
    await run("peer_flight_listed_synced", async () => {
      await openView("tours");
      const message = text("message");
      flight = await peerSendRecording("gaggle.igc");
      // No reload of the page, no click: the round brings it.
      await until("flight listed", () => row(flight.flight) !== null, 30_000);
      await until("flight synced", () => badgeOf(flight.flight) === "synced", 30_000);
      const tip = row(flight.flight)!.querySelector<HTMLElement>(".tour-sync")!.title;
      // Base sends the flight it made of the recording.
      await untilCore("flight at the server", async () => (await serverItem(flight.flight))?.kind === "flight", 30_000);
      return tip === t("sync.badge.synced") && text("message") === message;
    });

    const site = "Startplatz aus Base";
    await run("takeoff_site_reaches_server", async () => {
      await openTour(flight.flight);
      clickElement($("tab-button-logbook"));
      await until("logbook", () => !$("tab-logbook").hidden && !$<HTMLInputElement>("flight-takeoff-site").disabled);
      typeInto($<HTMLInputElement>("flight-takeoff-site"), site);
      // Leaving the field saves it, as a person does with Tab.
      $("track-name").focus();
      await untilCore(
        "server has the site",
        async () => (await serverItem(flight.flight))?.data?.takeoff_site === site,
        30_000,
      );
      await until("site in list", () => titleOf(flight.flight) === site, 30_000);
      await until("flight synced", () => badgeOf(flight.flight) === "synced", 30_000);
      return true;
    });

    // Another Base changes the open flight while "Startplatz" is being typed:
    // the view shows its pilot, the typed text stays and is the later change.
    await run("typing_kept_while_flight_synced", async () => {
      const field = $<HTMLInputElement>("flight-takeoff-site");
      const typed = "Startplatz, gerade getippt";
      const fromPeer = { pilot: "Pilot vom anderen Gerät", takeoff_site: "Startplatz vom anderen Gerät" };
      typeInto(field, typed);
      await peer({ op: "change_flight", id: flight.flight, fields: fromPeer });
      // No reload, no click: the round brings the pilot into the open view.
      await until("pilot shown", () => $<HTMLInputElement>("flight-pilot").value === fromPeer.pilot, 30_000);
      const loaded = tours.selected()?.flight?.fields;
      const arrived = loaded?.pilot === fromPeer.pilot && loaded.takeoff_site === fromPeer.takeoff_site;
      const kept = field.value === typed && document.activeElement === field && field.selectionStart === typed.length;
      // Leaving the field saves what was typed: it is later than the other Base's site.
      $("track-name").focus();
      await untilCore(
        "server has typed site and peer's pilot",
        async () => {
          const data = (await serverItem(flight.flight))?.data;
          return data?.takeoff_site === typed && data.pilot === fromPeer.pilot;
        },
        30_000,
      );
      await until("flight synced", () => badgeOf(flight.flight) === "synced", 30_000);
      return arrived && kept && field.value === typed && $<HTMLInputElement>("flight-pilot").value === fromPeer.pilot;
    });

    await run("flight_deleted_everywhere", async () => {
      let asked = "";
      tours.autoConfirm = (question) => {
        asked = question;
        return true;
      };
      try {
        deleteInMenu();
        await until("flight gone", () => row(flight.flight) === null, 15_000);
      } finally {
        tours.autoConfirm = null;
      }
      await untilCore(
        "server deleted both",
        async () => {
          const [recording, entry] = [await serverItem(flight.recording), await serverItem(flight.flight)];
          return recording?.deleted === true && entry?.deleted === true;
        },
        30_000,
      );
      return asked.endsWith(` ${t("flights.delete.everywhere")}`) && tours.selected() === null;
    });

    await run("peer_deleted_recording", async () => {
      const other = await peerSendRecording("sky.igc");
      await until("flight listed", () => row(other.flight) !== null, 30_000);
      await until("flight synced", () => badgeOf(other.flight) === "synced", 30_000);
      await peer({ op: "delete_recording", recording: other.recording });
      // The list follows by itself.
      await until("flight gone", () => row(other.flight) === null, 30_000);
      await untilCore("flight deleted at the server", async () => (await serverItem(other.flight))?.deleted === true, 30_000);
      return true;
    });

    await run("remove_wrong_password", async () => {
      await openAccount();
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
