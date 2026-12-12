/**
 * The part of the messages self-test about attachments: pictures, places,
 * routes and tours in both directions, "Übernehmen", "Senden an …" and the
 * menu of the right mouse button. Base is signed in as Anna, the second device
 * as Ben. Like the rest it is done with mouse and keyboard events; the dialog
 * to choose a file is replaced by a fixed path.
 */
import { invoke } from "@tauri-apps/api/core";
import { api, messages, type AttachmentView, type LatLon } from "./api";
import { clickElement, listItem, openTour, openView, pressKey, selectRow, sleep, text, until, untilCore } from "./diagnostics";
import { t } from "./i18n";
import type { MapView } from "./map";
import { $, all, peer, peerMessages, pressEnter, typeInto, type PeerMessage } from "./messages-selftest-tools";
import type { MessagesView } from "./messages-view";

export interface AttachmentStepsSetup {
  view: MapView;
  messagesView: MessagesView;
  /** Runs a step: `true`, or the names of what did not hold. */
  run(name: string, check: () => Promise<unknown>): Promise<void>;
  annaId: string;
  benName: string;
  picture: string;
  /** Opens the conversation with Ben, which has no messages. */
  openBen(): Promise<string>;
  /** Whether the sign-in page is in sight. */
  signedOut(): boolean;
  signInAsBen(): Promise<void>;
}

type Kind = AttachmentView["kind"];
type Of<K extends Kind> = Extract<AttachmentView, { kind: K }>;

/** The place the steps on the map are about; far from any region, the map is empty there. */
const HERE: LatLon = { lat: 47.575, lon: 11.55 };
/** Longer than a text may be: what is sent with it fails. */
const TOO_LONG = "x".repeat(4001);

/** `true` if all hold, else the names of those that do not. */
function holds(conditions: Record<string, boolean>): true | string[] {
  const failed = Object.keys(conditions).filter((name) => !conditions[name]);
  return failed.length === 0 || failed;
}

const near = (a: LatLon, b: LatLon) => Math.abs(a.lat - b.lat) < 0.001 && Math.abs(a.lon - b.lon) < 0.001;
/** Something a person wrote stands there as text: no element was made of it. */
const asText = (node: HTMLElement, written: string) =>
  (node.textContent ?? "").includes(written) && node.querySelector("b") === null;

const field = () => $<HTMLTextAreaElement>("messages-input");
/** The last attachment of this kind that Anna (`mine`) or Ben (`theirs`) sent. */
const attachment = (kind: Kind, side: "mine" | "theirs") =>
  all(`#messages-thread .${side} [data-attachment="${kind}"]`).at(-1) ?? null;
const action = (kind: Kind, side: "mine" | "theirs", name: string) =>
  attachment(kind, side)?.querySelector<HTMLButtonElement>(`[data-action="${name}"]:not(:disabled)`) ?? null;
const messageId = (node: HTMLElement) => node.closest<HTMLElement>("[data-message]")!.dataset.message!;
const pictureShown = (side: "mine" | "theirs") =>
  (attachment("image", side)?.querySelector("img")?.naturalWidth ?? 0) > 0;

const dialog = () => $<HTMLDialogElement>("send-to");
const viewer = () => $<HTMLDialogElement>("messages-viewer");
const previewBar = () => !$("message-preview-bar").hidden;
const person = (name: string) =>
  all("#send-to-list [data-contact]").find((row) => row.querySelector(".zg-list-title")?.textContent === name)!;
const contextMenu = () => document.getElementById("map-context-menu");

/** A click of the left button on the map at `at`. */
function clickMap(view: MapView, at: LatLon): void {
  const canvas = view.map.getCanvas();
  const box = canvas.getBoundingClientRect();
  const { x, y } = view.map.project([at.lon, at.lat]);
  const init = { clientX: box.left + x, clientY: box.top + y, bubbles: true, cancelable: true, button: 0 };
  canvas.dispatchEvent(new MouseEvent("mousedown", { ...init, buttons: 1 }));
  canvas.dispatchEvent(new MouseEvent("mouseup", init));
  canvas.dispatchEvent(new MouseEvent("click", init));
}

/** The right button at `at`, moved by `by` pixels while down; in the order GTK tells it. */
function rightButton(view: MapView, at: LatLon, by = 0): void {
  const canvas = view.map.getCanvas();
  const box = canvas.getBoundingClientRect();
  const { x, y } = view.map.project([at.lon, at.lat]);
  const init = { clientX: box.left + x, clientY: box.top + y, bubbles: true, cancelable: true, button: 2 };
  canvas.dispatchEvent(new MouseEvent("mousedown", { ...init, buttons: 2 }));
  canvas.dispatchEvent(new MouseEvent("contextmenu", init));
  for (let i = 1; i <= 5 && by !== 0; i++) {
    canvas.dispatchEvent(new MouseEvent("mousemove", { ...init, buttons: 2, clientX: init.clientX + (by * i) / 5 }));
  }
  canvas.dispatchEvent(new MouseEvent("mouseup", { ...init, clientX: init.clientX + by }));
}

export async function attachmentSteps(setup: AttachmentStepsSetup): Promise<void> {
  const { view, messagesView, run, annaId, benName } = setup;

  /** What Ben's device has from Anna. */
  const atBen = async () => (await peerMessages(annaId)).filter((one) => !one.from_me);
  const arrives = async (what: string, matches: (one: PeerMessage) => boolean) => {
    await untilCore(what, async () => (await atBen()).some(matches), 30_000);
    return (await atBen()).filter(matches).at(-1)!;
  };
  /** An entry of the menu "+" below the conversation. */
  const plus = async (id: "image" | "point") => {
    clickElement($("messages-plus"));
    const entry = () => document.querySelector<HTMLElement>(`#messages-plus-menu [data-action="${id}"]`);
    await until("plus menu", () => entry() !== null, 3000);
    return entry()!;
  };
  /** Leaves "Nachrichten" and comes back: the conversation is read again. */
  const reread = async () => {
    await openView("plan");
    await openView("messages");
    await sleep(500);
  };
  /** Opens what a message carries in its place, with the button "Öffnen". */
  const reveal = async (kind: "tour" | "route") => {
    await until(`${kind} taken`, () => action(kind, "theirs", "reveal") !== null);
    clickElement(action(kind, "theirs", "reveal")!);
  };
  const photosInStrip = () => all("#filmstrip button[data-id] img").length;
  let tour = "";

  await run("picture_both_ways", async () => {
    await openView("messages");
    await setup.openBen();
    await until("field ready", () => !field().disabled);
    const before = await atBen();
    typeInto(field(), "Mein Bild");
    messagesView.autoPicture = setup.picture;
    try {
      clickElement(await plus("image"));
      await until("own picture", () => attachment("image", "mine") !== null, 30_000);
    } finally {
      messagesView.autoPicture = null;
    }
    const own = messageId(attachment("image", "mine")!);
    await until("picture sent", () => document.querySelector(`[data-message="${own}"][data-state="sent"]`) !== null, 30_000);
    const got = await arrives("picture at ben", (one) => one.attachment?.kind === "image" && one.attachment.file === "here");
    const { width, height } = got.attachment as Of<"image">;

    await peer({ op: "send_picture", to: annaId, text: "Von Ben" });
    await until("picture of ben", () => pictureShown("theirs"), 30_000);
    const open = action("image", "theirs", "open-image")!;
    clickElement(open);
    await until("large picture", () => viewer().open && $<HTMLImageElement>("messages-viewer-image").naturalWidth > 0);
    pressKey("Escape");
    return holds({
      none_before: before.every((one) => one.attachment === null),
      text: got.text === "Mein Bild",
      size_of_the_heic: width === 144 && height === 100,
      field_empty: field().value === "",
      closed_with_escape: !viewer().open,
      focus_back: document.activeElement === open,
    });
  });

  await run("picture_gone_then_loaded", async () => {
    await invoke("selftest_lose_message_file", { id: messageId(attachment("image", "theirs")!) });
    await reread();
    await until("not on this computer", () => attachment("image", "theirs")?.dataset.file === "not_fetched");
    const load = action("image", "theirs", "fetch")!;
    const offered = load.textContent === t("messages.fetch");
    clickElement(load);
    await until("picture again", () => attachment("image", "theirs")?.dataset.file === "here" && pictureShown("theirs"), 30_000);
    return holds({ offered });
  });

  await run("point_both_ways", async () => {
    await openView("plan");
    view.map.jumpTo({ center: [HERE.lon, HERE.lat], zoom: 14 });
    await openView("messages");
    clickElement(await plus("point"));
    await until("map to pick", () => !$("point-pick-bar").hidden && !$("map-wrap").hidden);
    await sleep(300);
    clickMap(view, HERE);
    await until("form of the point", () => document.getElementById("point-form") !== null);
    typeInto($<HTMLInputElement>("point-name"), "Treffpunkt");
    clickElement($("point-send"));
    const sent = (await arrives("point at ben", (one) => one.attachment?.kind === "point")).attachment as Of<"point">;

    const theirs = { lat: 47.574, lon: 11.552 };
    await peer({ op: "send_point", to: annaId, point: { ...theirs, name: "<b>x</b>", address: null }, text: "<b>y</b>" });
    await until("point of ben", () => action("point", "theirs", "show-point") !== null, 30_000);
    const bubble = attachment("point", "theirs")!.closest<HTMLElement>("[data-message]")!;
    const plain = asText(bubble, "<b>x</b>") && asText(bubble, "<b>y</b>");
    clickElement(action("point", "theirs", "show-point")!);
    await until("point on the map", () => previewBar() && !$("map-wrap").hidden);
    const pin = document.querySelector("#map .maplibregl-marker:last-of-type")!.getBoundingClientRect();
    const box = view.map.getCanvas().getBoundingClientRect();
    const at = view.map.project([theirs.lon, theirs.lat]);
    const atPin =
      Math.abs(pin.left + pin.width / 2 - (box.left + at.x)) < 3 && Math.abs(pin.bottom - (box.top + at.y)) < 10;
    const places = view.previewShown()?.places;
    const plainBar = asText($("message-preview-bar"), "<b>x</b>");
    clickElement($("message-preview-back"));
    const back = !previewBar() && $("map-wrap").hidden === true;

    clickElement(action("point", "theirs", "route-here")!);
    await until("planning", () => !$("view-plan").hidden && !$("route-here").hidden);
    // Without a position "Planen" asks for the start.
    await sleep(300);
    clickMap(view, HERE);
    await until("route to the point", () => view.waypointPositions().length === 2);
    return holds({
      name: sent.name === "Treffpunkt",
      place: near(sent, HERE),
      plain,
      plain_bar: plainBar,
      pin: places === 1 && atPin,
      back,
      destination: near(view.waypointPositions()[1]!, theirs),
    });
  });

  await run("route_looked_at_then_taken", async () => {
    const planned = () => JSON.stringify(view.waypointPositions());
    const before = planned();
    const waypoints = [{ lat: 47.572, lon: 11.542 }, { lat: 47.576, lon: 11.55 }, { lat: 47.578, lon: 11.558 }];
    const { id } = await peer<{ id: string }>({ op: "save_route", route: null, name: "Über den Damm", waypoints });
    await peer({ op: "send_route", to: annaId, route: id, text: "" });
    await openView("messages");
    await until("route of ben", () => action("route", "theirs", "look") !== null, 30_000);
    clickElement(action("route", "theirs", "look")!);
    await until("route on the map", previewBar);
    const shown = (view.previewShown()?.linePoints ?? 0) >= waypoints.length;
    const hidden = !view.isRouteVisible();
    clickElement($("message-preview-back"));
    const back = !previewBar() && $("map-wrap").hidden === true;
    clickElement(action("route", "theirs", "take-over")!);
    await until("route taken", () => action("route", "theirs", "reveal") !== null);
    await openView("plan");
    const row = () => all("#route-list > li[data-id]").find((one) => one.textContent!.includes("Über den Damm"));
    await until("route in the list", () => row() !== undefined);
    await selectRow("route-list", row()!.dataset.id!);
    const note = document.querySelector("#action-bar .zg-action-bar-note")?.textContent ?? "";
    return holds({
      shown,
      planned_route_hidden_meanwhile: hidden,
      back,
      copy: row()!.dataset.id !== id,
      origin: note === t("origin.from", { name: benName }),
      planned_route_unchanged: before !== "[]" && planned() === before && view.isRouteVisible(),
    });
  });

  await run("tour_taken_then_counted", async () => {
    const { id } = await peer<{ id: string }>({ op: "record_tour", name: "Risserkogel" });
    await peer({ op: "send_tour", to: annaId, tour: id, text: "Am Samstag?" });
    await openView("messages");
    await until("tour of ben", () => action("tour", "theirs", "take-over") !== null, 30_000);
    const sent = messageId(attachment("tour", "theirs")!);
    await untilCore("photo here", async () => (await messages.tour(sent)).media.every((one) => one.file === "here"), 30_000);
    await reread();
    clickElement(action("tour", "theirs", "take-over")!);
    await reveal("tour");
    await until("tour open", () => !$("view-tours").hidden && !$("track-detail").hidden && !$("tour-origin").hidden);
    tour = (await api.toursOverview()).tracks.find((one) => one.taken_from !== null)!.id;
    const origin = text("tour-origin-text") === t("origin.from", { name: benName });
    await until("photo of the tour", () => photosInStrip() === 1);

    const total = async () => {
      await openView("stats");
      await sleep(1000);
      const tiles = $("stats-body").hidden ? "" : ($("stats-tiles").textContent ?? "");
      await openView("tours");
      return tiles;
    };
    const box = $<HTMLInputElement>("tour-counts");
    const off = !box.checked;
    const before = await total();
    const change = async () => {
      clickElement(box);
      const locked = box.disabled;
      await until("change stored", () => !box.disabled, 5000);
      return locked;
    };
    const locked = await change();
    const counted = await total();
    const on = box.checked;
    await change();
    const after = await total();
    return holds({ copy: tour !== id, origin, off, locked, on, not_counted: before !== counted, off_again: !box.checked && after === before });
  });

  await run("missing_photo_added_later", async () => {
    const { id } = await peer<{ id: string }>({ op: "record_tour", name: "Blankenstein" });
    await peer({ op: "send_tour", to: annaId, tour: id, text: "" });
    await openView("messages");
    const titled = () => attachment("tour", "theirs")?.textContent?.includes("Blankenstein") === true;
    await until("second tour", () => titled() && action("tour", "theirs", "take-over") !== null, 30_000);
    const sent = messageId(attachment("tour", "theirs")!);
    const photo = async () => (await messages.tour(sent)).media[0];
    await untilCore("photo here", async () => (await photo())?.file === "here", 30_000);
    // As if the photo had not come yet.
    await invoke("selftest_lose_message_file", { id: (await photo())!.id });
    await reread();
    clickElement(action("tour", "theirs", "take-over")!);
    await until("taken in part", () => attachment("tour", "theirs")!.textContent!.includes(t("messages.taken.missing.one")));
    const nothingYet = action("tour", "theirs", "take-over") === null;
    // It comes: the file is asked for at the core, as no button offers it here.
    await messages.fetch(sent);
    await until("more offered", () => action("tour", "theirs", "take-over") !== null, 30_000);
    const more = action("tour", "theirs", "take-over")!;
    const offered = more.textContent === t("messages.takeMore");
    clickElement(more);
    await until("complete", () => attachment("tour", "theirs")!.querySelector(".messages-attach-state.done") !== null);
    const done = action("tour", "theirs", "take-over") === null;
    await reveal("tour");
    await until("second tour open", () => !$("view-tours").hidden && $("tour-origin").hidden === false);
    await until("its photo", () => photosInStrip() === 1);
    const taken = (await api.toursOverview()).tracks.filter((one) => one.taken_from !== null).length;
    return holds({ nothing_yet: nothingYet, offered, done, taken_once: taken === 2 });
  });

  await run("send_tour_without_photos", async () => {
    await openView("tours");
    await openTour(tour);
    clickElement($("track-send"));
    await until("send dialog", () => dialog().open);
    const withMedia = !$("send-to-media-field").hidden && $<HTMLInputElement>("send-to-media").checked;
    const locked = $<HTMLButtonElement>("send-to-go").disabled;
    clickElement(person(benName));
    // It fails, and another area comes into sight while it is being sent.
    typeInto($<HTMLTextAreaElement>("send-to-text"), TOO_LONG);
    clickElement($("send-to-go"));
    clickElement($("rail-plan"));
    await until("failure told", () => dialog().open && !$("send-to-error").hidden);
    const kept =
      !$("view-plan").hidden &&
      $<HTMLTextAreaElement>("send-to-text").value === TOO_LONG &&
      person(benName).hasAttribute("data-selected");
    typeInto($<HTMLTextAreaElement>("send-to-text"), "Ohne Fotos");
    clickElement($("send-to-media"));
    clickElement($("send-to-go"));
    clickElement($("rail-tours"));
    await until("dialog closed", () => !dialog().open);
    const told = text("message") === t("sendTo.done", { name: benName });
    const got = await arrives("tour at ben", (one) => one.text === "Ohne Fotos");
    const sent = got.attachment as Of<"tour">;
    return holds({ with_media: withMedia, locked, kept, told, tour: sent.kind === "tour" && sent.name === "Risserkogel", no_photos: sent.parts === 0 });
  });

  await run("right_button_on_the_map", async () => {
    await openView("tours");
    view.map.jumpTo({ center: [HERE.lon, HERE.lat], zoom: 14, bearing: 0, pitch: 0 });
    await sleep(300);
    rightButton(view, HERE, 60);
    await sleep(200);
    const afterDrag = contextMenu() === null;
    const turned = view.map.getBearing() !== 0;
    view.map.jumpTo({ bearing: 0, pitch: 0 });
    rightButton(view, HERE);
    const opened = contextMenu() !== null;
    pressKey("Escape");
    const closed = contextMenu() === null;
    rightButton(view, HERE);
    const entry = contextMenu()!.querySelector<HTMLElement>('[data-action="send"]')!;
    const label = (entry.textContent ?? "").includes(t("map.menu.send"));
    clickElement(entry);
    await until("send dialog", () => dialog().open);
    clickElement(person(benName));
    typeInto($<HTMLTextAreaElement>("send-to-text"), "Hier");
    clickElement($("send-to-go"));
    await until("dialog closed", () => !dialog().open);
    const sent = (await arrives("place at ben", (one) => one.text === "Hier")).attachment as Of<"point">;
    return holds({ no_menu_after_drag: afterDrag, drag_turns: turned, opened, closed, label, place: sent.kind === "point" && near(sent, HERE) });
  });

  await run("typed_while_sending", async () => {
    await openView("messages");
    await until("field ready", () => !field().disabled);
    typeInto(field(), "Erster");
    pressEnter(field());
    document.execCommand("insertText", false, "Zweiter");
    await arrives("first at ben", (one) => one.text === "Erster");
    await sleep(500);
    const second = field().value;
    typeInto(field(), "");
    messagesView.autoPicture = setup.picture;
    const pictures = () => all('#messages-thread .mine [data-attachment="image"]').length;
    const before = pictures();
    try {
      clickElement(await plus("image"));
      // `Enter` while the picture is on its way.
      typeInto(field(), "Dritter");
      pressEnter(field());
      await until("second picture", () => pictures() === before + 1, 30_000);
    } finally {
      messagesView.autoPicture = null;
    }
    await sleep(500);
    const third = field().value;
    pressEnter(field());
    await arrives("third at ben", (one) => one.text === "Dritter");
    const times = (await atBen()).filter((one) => one.text === "Dritter").length;
    return holds({ second_kept: second === "Zweiter", third_kept: third === "Dritter", once: times === 1, empty: field().value === "" });
  });

  await run("full_size_switch", async () => {
    await openView("settings");
    await sleep(300);
    const box = $<HTMLInputElement>("messages-full-images");
    const off = !box.checked;
    clickElement(box);
    const locked = box.disabled;
    await until("switch stored", () => !box.disabled, 5000);
    const on = box.checked && (await messages.fullPictures());
    clickElement(box);
    await until("switch stored", () => !box.disabled, 5000);
    return holds({ off, locked, on, off_again: !box.checked && !(await messages.fullPictures()) });
  });

  await run("account_change_ends_preview", async () => {
    await openView("messages");
    await until("own tour", () => action("tour", "mine", "look") !== null);
    clickElement(action("tour", "mine", "look")!);
    await until("preview", previewBar);
    const marked = listItem("track-list", tour) !== null;
    // Not over "Konto": going there would end the preview already.
    await api.accountLock();
    await until("sign in page", setup.signedOut, 20_000);
    const nothing = () => !previewBar() && view.previewShown() === null && all("#messages-thread [data-message]").length === 0;
    const gone = nothing();
    await setup.signInAsBen();
    await openView("messages");
    await sleep(500);
    const closed = nothing() && $("messages-open").hidden === true;
    const tours = await api.toursOverview();
    return holds({ marked, gone, closed, no_tour_of_anna: tours.tracks.every((one) => one.id !== tour) && listItem("track-list", tour) === null });
  });
}
