/**
 * The part of the messages self-test about the live position: Ben, on the
 * second device, sends it; Base is signed in as Anna and shows it on the map,
 * at his name and in the conversation. Like the rest it is done with mouse and
 * keyboard events, here at what lies on top at a place of the window. Base
 * looks for positions as often as it always does, so some steps take a while.
 */
import { api, live, type LatLon } from "./api";
import { clickElement, openView, pressKey, sleep, text, until } from "./diagnostics";
import { t } from "./i18n";
import type { MapView } from "./map";
import { $, all, peer } from "./messages-selftest-tools";
import type { MessagesView } from "./messages-view";

export interface LiveStepsSetup {
  view: MapView;
  messagesView: MessagesView;
  /** Runs a step: `true`, or the names of what did not hold. */
  run(name: string, check: () => Promise<unknown>): Promise<void>;
  annaId: string;
  benId: string;
  benName: string;
  signedOut(): boolean;
  signInAsAnna(): Promise<void>;
  signInAsBen(): Promise<void>;
  /** For `OUTDOOR_SELFTEST_MESSAGES_SHOT`: takes the picture `name` if it is wanted. */
  shot(name: string): Promise<void>;
}

/** Where Ben is; far from any region, the map is empty there. */
const FIRST: LatLon = { lat: 47.575, lon: 11.55 };
const SECOND: LatLon = { lat: 47.5765, lon: 11.553 };
/** Until a position of 245 seconds is five minutes old, with time to spare. */
const OLD_MS = 75_000;
/** Base looks every 15 seconds while somebody sends. */
const LOOK_MS = 40_000;

function holds(conditions: Record<string, boolean>): true | string[] {
  const failed = Object.keys(conditions).filter((name) => !conditions[name]);
  return failed.length === 0 || failed;
}

const near = (a: LatLon | undefined, b: LatLon) =>
  a !== undefined && Math.abs(a.lat - b.lat) < 0.0005 && Math.abs(a.lon - b.lon) < 0.0005;
const middle = (node: HTMLElement) => {
  const { left, top, width, height } = node.getBoundingClientRect();
  return { x: left + width / 2, y: top + height / 2 };
};
/** What a click at the middle of `node` would hit. */
const onTop = (node: HTMLElement) => {
  const { x, y } = middle(node);
  return document.elementFromPoint(x, y);
};

/** A click of the left button at a place of the window, on whatever lies on top there. */
function clickAt(x: number, y: number): void {
  const target = document.elementFromPoint(x, y);
  if (target === null) throw new Error("nothing to click there");
  const init = { clientX: x, clientY: y, bubbles: true, cancelable: true, button: 0 };
  target.dispatchEvent(new MouseEvent("mousedown", { ...init, buttons: 1 }));
  target.dispatchEvent(new MouseEvent("mouseup", init));
  target.dispatchEvent(new MouseEvent("click", init));
}

const dots = () => all("#map [data-live]");
const menu = () => document.getElementById("live-menu");
const button = () => $<HTMLButtonElement>("messages-live");
const bar = () => !$("live-bar").hidden;
const thread = () => $("messages-thread");
const notes = () => all("#messages-thread .messages-note").map((note) => note.textContent ?? "");

/** Whether a long name is cut, and `whole` beside it is not; `name` gets its text back. */
function cutsName(name: HTMLElement, whole: HTMLElement): boolean {
  const before = name.textContent;
  name.textContent = "Maximiliane ".repeat(12);
  const cut = name.scrollWidth > name.clientWidth && getComputedStyle(name).textOverflow === "ellipsis";
  const room = whole.parentElement!.getBoundingClientRect();
  const { left, right, width } = whole.getBoundingClientRect();
  const all = width > 0 && left >= room.left - 1 && right <= room.right + 1 && whole.scrollWidth <= whole.clientWidth + 1;
  name.textContent = before;
  return cut && all;
}

/**
 * The last step, in two parts with a load of the page between them: Ben sends
 * already when the page starts. Here it stops looking, he begins, and it is
 * loaded anew; `liveAtStart` goes on there. Base is signed in as Anna.
 */
export async function beforeLiveAtStart(annaId: string, benId: string): Promise<void> {
  const preview = () =>
    document.querySelector(`#messages-chats [data-chat="${CSS.escape(benId)}"] .messages-chat-preview`)?.textContent;
  await openView("messages");
  await until("last end shown", () => preview() === t("messages.attachment.live_end"), 30_000);
  if (dots().length > 0) throw new Error("somebody is seen before the start");
  await live.watch(false);
  await peer({ op: "live_start", to: annaId, seconds: 3600 });
  await peer({ op: "live_fix", ...FIRST, accuracy_m: 12, age_s: 0 });
  // Its message is there before the start: nothing but the first look tells of the position.
  await until("begin shown", () => preview() === t("messages.attachment.live"), 30_000);
  await sleep(2000);
  if (dots().length > 0) throw new Error("seen without looking");
}

export async function liveAtStart(benId: string): Promise<true | string[]> {
  const seen = () => dots().some((dot) => dot.dataset.live === benId);
  // Less than until the second look, which has nothing new to tell.
  await until("ben seen from the start", seen, 8000);
  await openView("messages");
  await until("ben listed", () => document.querySelector(`#messages-chats [data-chat="${CSS.escape(benId)}"]`) !== null);
  clickElement(document.querySelector<HTMLElement>(`#messages-chats [data-chat="${CSS.escape(benId)}"]`)!);
  await until("ben open", () => !button().hidden);
  const free = !button().disabled;
  await peer({ op: "live_stop" });
  await until("gone", () => dots().length === 0, LOOK_MS);
  return holds({ free });
}

export async function liveSteps(setup: LiveStepsSetup): Promise<void> {
  const { view, messagesView, run, annaId, benId, benName } = setup;
  const dot = () => document.querySelector<HTMLElement>(`#map [data-live="${CSS.escape(benId)}"]`);
  const row = () => document.querySelector<HTMLElement>(`#messages-chats [data-chat="${CSS.escape(benId)}"]`);
  const marked = () => row()?.querySelector<HTMLElement>(".messages-live-mark")?.hidden === false;
  const preview = () => row()?.querySelector(".messages-chat-preview")?.textContent ?? "";
  const label = () => dot()?.querySelector(".live-label")?.textContent ?? "";
  const benIsAt = (at: LatLon, age_s = 0) => peer({ op: "live_fix", ...at, accuracy_m: 12, age_s });
  const openBen = async () => {
    await openView("messages");
    await until("ben listed", () => row() !== null, 20_000);
    clickElement(row()!);
    await until("ben open", () => !$("messages-open").hidden && text("messages-name") === benName);
  };
  const clickDot = () => {
    const { x, y } = middle(dot()!);
    clickAt(x, y);
  };
  const began = new RegExp(`^${benName}: Live-Standort gestartet · \\d\\d:\\d\\d, bis \\d\\d:\\d\\d$`);

  await run("live_begin_without_position", async () => {
    await setup.signInAsAnna();
    await openBen();
    const none = button().hidden === true && !marked() && dots().length === 0;
    await peer({ op: "live_start", to: annaId, seconds: 3600 });
    await until("begin shown", () => notes().some((note) => began.test(note)), 30_000);
    await until("preview", () => preview() === t("messages.attachment.live"));
    const note = all("#messages-thread .messages-note").at(-1)!;
    const box = thread().getBoundingClientRect();
    return holds({
      none_before: none,
      no_dot: dots().length === 0,
      locked: !button().hidden && button().disabled,
      says_so: button().textContent!.includes(t("live.noPosition")),
      in_the_middle: Math.abs(middle(note).x - (box.left + thread().clientWidth / 2)) < 12,
      only_deletes: all("#messages-thread .note button").every((one) => one.dataset.action === "delete"),
    });
  });

  await run("live_button_shows_him", async () => {
    await benIsAt(FIRST);
    await until("position of ben", () => dot() !== null, LOOK_MS);
    await until("button free", () => !button().disabled);
    const words = button().textContent!.replace(/\s+/g, " ").trim();
    const said = /^Live-Standort · (gerade eben|vor 1 min) · bis \d\d:\d\d$/.test(words);
    const sign = marked();
    await setup.shot("live-thread");
    // It does not scroll with the conversation.
    const at = button().getBoundingClientRect().top;
    const scrolls = thread().scrollHeight > thread().clientHeight + 200;
    thread().scrollTop = 0;
    await sleep(200);
    const cut = cutsName($("messages-name"), button()) && cutsName($("messages-name"), $("messages-live-until").parentElement!);
    const stays = button().getBoundingClientRect().top === at && button().contains(onTop(button()));
    const { x, y } = middle(button());
    clickAt(x, y);
    await until("map with ben", () => bar() && !$("map-wrap").hidden && $("messages-pane").hidden === true);
    await sleep(300);
    const centre = middle(view.map.getContainer());
    const place = middle(dot()!);
    const facts = /^± 12 m · bis \d\d:\d\d$/.test(text("live-facts"));
    const title = text("live-title").startsWith(`${benName} · `);
    clickElement($("live-back"));
    const back = !bar() && $("map-wrap").hidden === true && $("messages-pane").hidden === false;
    return holds({
      said,
      sign,
      scrolls,
      stays,
      long_name_cut: cut,
      in_the_middle: Math.hypot(centre.x - place.x, centre.y - place.y) < 3,
      facts,
      title,
      back,
      focus_back: document.activeElement === button(),
    });
  });

  await run("live_dot_route_here", async () => {
    await openView("plan");
    view.map.jumpTo({ center: [FIRST.lon, FIRST.lat], zoom: 15, bearing: 0, pitch: 0 });
    await sleep(300);
    const own = dot()!.contains(onTop(dot()!));
    const cut = cutsName(dot()!.querySelector<HTMLElement>(".live-label b")!, dot()!.querySelector<HTMLElement>(".live-label span")!);
    const below = onTop(dot()!.querySelector<HTMLElement>(".live-label")!) === view.map.getCanvas();
    clickElement($("route-edit"));
    const before = view.waypointPositions().length;
    clickDot();
    const opened = menu() !== null && dot()!.getAttribute("aria-expanded") === "true";
    const none = view.waypointPositions().length === before;
    const head = menu()?.querySelector(".live-menu-head")?.textContent ?? "";
    const entry = () => menu()?.querySelector<HTMLElement>('[data-action="route"]') ?? null;
    const offered = entry()?.textContent === t("messages.routeHere");
    await setup.shot("live-map");
    pressKey("Escape");
    const closed = menu() === null;
    // Right beside the dot the map takes the click.
    const { x, y } = middle(dot()!);
    clickAt(x - 30, y);
    await until("waypoint beside the dot", () => view.waypointPositions().length === before + 1, 5000);
    // He goes on while the menu is open.
    clickDot();
    await benIsAt(SECOND);
    const old = middle(dot()!).x;
    await until("dot moved", () => middle(dot()!).x > old + 20, LOOK_MS);
    const still = menu() !== null;
    clickElement(entry()!);
    const append = () => document.querySelector<HTMLElement>('#route-here-actions [data-action="append"]');
    await until("asked for the route", () => append() !== null);
    clickElement(append()!);
    await until("route to ben", () => view.waypointPositions().length === before + 2);
    return holds({
      on_top: own,
      long_name_cut: cut,
      label_lets_clicks_through: below,
      opened,
      no_waypoint: none,
      head: head.startsWith(`${benName} · `) && head.includes("± 12 m · bis "),
      offered,
      closed,
      still_open: still,
      where_he_is_now: near(view.waypointPositions().at(-1), SECOND),
    });
  });

  await run("live_grows_old_by_itself", async () => {
    // Four minutes old: no answer says anything new after it.
    await benIsAt(FIRST, 245);
    await until("older", () => label() === `${benName} · vor 4 min`, LOOK_MS);
    const fresh = !dot()!.classList.contains("old");
    await until("old", () => label() === `${benName} · vor 5 min`, OLD_MS);
    await openView("messages");
    return holds({ fresh, dot_pale: dot()!.classList.contains("old"), button_pale: button().classList.contains("old") });
  });

  await run("live_end", async () => {
    await peer({ op: "live_stop" });
    await until("gone", () => dots().length === 0 && button().hidden === true, LOOK_MS);
    const over = new RegExp(`^${benName}: Live-Standort beendet · \\d\\d:\\d\\d$`);
    await until("end shown", () => over.test(notes().at(-1) ?? ""), 30_000);
    const unmarked = !marked();
    const said = preview() === t("messages.attachment.live_end");
    const count = notes().length;
    messagesView.autoConfirm = () => true;
    try {
      clickElement(all('#messages-thread .note [data-action="delete"]').at(-1)!);
      await until("line deleted", () => notes().length === count - 1);
    } finally {
      messagesView.autoConfirm = null;
    }
    return holds({ unmarked, said });
  });

  await run("live_signing_out", async () => {
    await peer({ op: "live_start", to: annaId, seconds: null });
    await benIsAt(FIRST);
    await until("ben again", () => dot() !== null && !button().disabled, LOOK_MS);
    const endless = button().textContent!.includes(t("live.untilStopped"));
    await openView("plan");
    view.map.jumpTo({ center: [FIRST.lon, FIRST.lat], zoom: 15 });
    await sleep(300);
    clickDot();
    const opened = menu() !== null;
    const nothing = (): boolean => dots().length === 0 && menu() === null && !bar() && button().hidden === true && !marked();
    // Not over "Konto": going there would close the menu already.
    await api.accountLock();
    await until("sign in page", setup.signedOut, 20_000);
    const gone = nothing();
    await setup.signInAsBen();
    await openView("messages");
    await sleep(3000);
    const others = nothing();
    // For Anna he is there again.
    clickElement($("rail-account"));
    await until("section konto", () => !$("view-account").hidden);
    clickElement($("account-lock"));
    await until("sign in page", setup.signedOut, 20_000);
    await setup.signInAsAnna();
    await until("ben for anna", () => dot() !== null, LOOK_MS);
    await peer({ op: "live_stop" });
    await until("gone", () => dots().length === 0, LOOK_MS);
    return holds({ endless, opened, gone, nothing_for_ben: others });
  });
}
