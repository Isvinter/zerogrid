/**
 * What a message carries, as its bubble shows it: a picture in a box of fixed
 * size, or a card with what it is, what became of it and what one can do with
 * it. Names and addresses come from others: they are only ever set as text.
 */
import { messageMediaUrl, type AttachmentFile, type AttachmentView, type MessageView, type PlacePoint } from "./api";
import { currentLocale, t, type MessageKey } from "./i18n";
import { ATTACHMENT_ICONS } from "./icons";
import { coordinates, imageBox, offersLoading, routeFacts, tourFacts, type Words } from "./messages-logic";
import { profileNames } from "./route";

type Taken = { missing: number; more: boolean };

export interface AttachmentActions {
  openImage(message: MessageView): void;
  /** A point, route or tour on the map. */
  look(message: MessageView): void;
  routeHere(point: PlacePoint): void;
  /** Also again, to add what was missing. */
  takeOver(message: MessageView): void;
  /** The own tour or route `id` made from a message. */
  reveal(kind: "tour" | "route", id: string): void;
  /** The files are not on this computer: get them. */
  fetch(message: MessageView): void;
  /** What the own tour made from this message lacks. */
  taken(message: MessageView): Taken;
}

/** The words for counts, dates and kinds of attachments. */
export function words(): Words {
  return {
    today: t("messages.today"),
    yesterday: t("messages.yesterday"),
    you: t("messages.you"),
    locale: currentLocale(),
    attachments: {
      image: t("messages.attachment.image"),
      point: t("messages.attachment.point"),
      route: t("messages.attachment.route"),
      tour: t("messages.attachment.tour"),
      live: t("messages.attachment.live"),
      live_end: t("messages.attachment.live_end"),
      call: t("messages.attachment.call"),
      call_missed: t("messages.attachment.call_missed"),
      unknown: t("messages.attachment.unknown"),
    },
    photos: { one: t("messages.photo"), other: t("messages.photos") },
    notes: { one: t("messages.note"), other: t("messages.notes") },
    calls: {
      plain: t("call.plain"),
      // `callLine` puts the duration in.
      done: t("call.done", { duration: "{duration}" }),
      unanswered: t("call.unanswered"),
      missed: t("call.missed"),
      declinedOwn: t("call.declinedOwn"),
      declined: t("call.declined"),
      failed: t("call.failed"),
    },
  };
}

export function el<K extends keyof HTMLElementTagNameMap>(tag: K, className = "", text?: string): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

/** What has a name and facts to show on a card. */
type CardView = Exclude<AttachmentView, { kind: "image" | "live" | "call" | "unknown" }>;

/** The name of what is sent or was; what has none is called by what it is. */
export function attachmentTitle(view: CardView): string {
  const name = view.name?.trim() ?? "";
  if (name !== "") return name;
  return t(view.kind === "point" ? "messages.point.unnamed" : `messages.attachment.${view.kind}`);
}

/** The line below the name: the address of a point, else the sport and the numbers. */
export function attachmentFacts(view: CardView): string {
  if (view.kind === "point") return view.address?.trim() || coordinates(view.lat, view.lon, currentLocale());
  const facts =
    view.kind === "route"
      ? [profileNames(view.profile), ...routeFacts(view, words())]
      : [t(`activity.${view.activity}`), ...tourFacts(view, words())];
  return facts.filter((fact) => fact !== "").join(" · ");
}

/** The sign, the name and the facts of something sent or to be sent; also for the dialog "Senden an …". */
export function attachmentHead(kind: "image" | "point" | "route" | "tour" | "unknown", title: string, facts: string): HTMLElement {
  const head = el("div", "messages-attach-head");
  const sign = el("span", "messages-attach-icon");
  sign.innerHTML = ATTACHMENT_ICONS[kind];
  const text = el("span", "messages-attach-text");
  text.append(el("span", "messages-attach-title", title), el("span", "messages-attach-facts", facts));
  head.append(sign, text);
  return head;
}

/** What to say if photos and notes of a tour could not go along. */
export function leftOutText(count: number): string {
  return count === 1 ? t("messages.leftOut.one") : t("messages.leftOut.other", { count });
}

function button(action: string, label: MessageKey, run: () => void, disabled = false): HTMLButtonElement {
  const node = el("button", "", t(label));
  node.type = "button";
  node.dataset.action = action;
  node.disabled = disabled;
  node.addEventListener("click", run);
  return node;
}

/** Draws what `message` carries; `null` for text alone and for a live position or a call, which are lines of their own. `from` is the name of who sent it. */
export function renderAttachment(message: MessageView, from: string, actions: AttachmentActions): HTMLElement | null {
  const view = message.attachment;
  if (view === null || view.kind === "live" || view.kind === "call") return null;
  const node = view.kind === "image" ? picture(message, view, from, actions) : card(message, view, actions);
  node.dataset.attachment = view.kind;
  if ("file" in view) node.dataset.file = view.file;
  return node;
}

// --- a picture -----------------------------------------------------------------

/** Smaller boxes have no room for a sign above the words. */
const SIGN_MIN_PX = 96;

const IMAGE_TEXTS: Record<Exclude<AttachmentFile, "here">, MessageKey> = {
  waiting: "messages.file.waiting",
  loading: "messages.image.loading",
  not_fetched: "messages.file.not_fetched",
  failed: "messages.image.failed",
};

type ImageView = Extract<AttachmentView, { kind: "image" }>;

/** What a picture is called: "Bild von Anna", "Dein Bild". */
export function imageLabel(message: MessageView, from: string): string {
  return message.from_me ? t("messages.image.own") : t("messages.image.from", { name: from });
}

/** The box has its size before the picture is there, and keeps it whatever it shows. */
function picture(message: MessageView, view: ImageView, from: string, actions: AttachmentActions): HTMLElement {
  const { width, height } = imageBox(view.width, view.height);
  const size = (node: HTMLElement) => {
    node.style.width = `${width}px`;
    node.style.aspectRatio = `${width} / ${height}`;
    return node;
  };
  // The frame stays when a picture that cannot be shown gives way to the words.
  const frame = el("div");
  if (view.file !== "here") {
    frame.append(size(waitingBox(message, view.file, height, actions)));
    return frame;
  }
  /** Puts `node` into the frame; the focus stays in it, on `target`. */
  const show = (file: AttachmentFile, node: HTMLElement, target: HTMLElement | null) => {
    const focused = frame.contains(document.activeElement);
    frame.dataset.file = file;
    frame.replaceChildren(size(node));
    if (focused) target?.focus({ preventScroll: true });
  };
  const load = () => {
    const open = el("button", "messages-image");
    open.type = "button";
    open.dataset.action = "open-image";
    open.setAttribute("aria-label", imageLabel(message, from));
    open.addEventListener("click", () => actions.openImage(message));
    const image = el("img");
    image.alt = "";
    // Before `src`: else a long conversation asks for all its pictures at once.
    image.loading = "lazy";
    image.addEventListener("error", () => {
      const box = waitingBox(message, "failed", height, actions, load);
      show("failed", box, box.querySelector("button"));
    });
    image.src = messageMediaUrl(message.id, true);
    open.append(image);
    show("here", open, open);
  };
  load();
  return frame;
}

/** `retry`: the file is here but could not be shown; only the user tries it again. */
function waitingBox(
  message: MessageView,
  file: Exclude<AttachmentFile, "here">,
  height: number,
  actions: AttachmentActions,
  retry?: () => void,
): HTMLElement {
  const box = el("div", "messages-image wait");
  if (height >= SIGN_MIN_PX) {
    const sign = el("span");
    sign.innerHTML = ATTACHMENT_ICONS[file === "waiting" ? "boxWaiting" : file === "failed" ? "boxFailed" : "boxImage"];
    box.append(sign);
  }
  const text = t(IMAGE_TEXTS[file]);
  box.title = text;
  // A low box has room for the words or the button; the words are its title too.
  const fetches = retry === undefined && offersLoading(file, message.from_me);
  const offers = fetches || retry !== undefined;
  if (!offers || height >= SIGN_MIN_PX) box.append(el("span", "", text));
  if (fetches) box.append(button("fetch", "messages.fetch", () => actions.fetch(message)));
  else if (retry) box.append(button("reload-image", "messages.retry", retry));
  return box;
}

// --- a point, a route, a tour, something newer -----------------------------------

const FILE_TEXTS: Record<Exclude<AttachmentFile, "here">, MessageKey> = {
  waiting: "messages.file.waiting",
  loading: "messages.file.loading",
  not_fetched: "messages.file.not_fetched",
  failed: "messages.file.failed",
};

function card(message: MessageView, view: CardView | { kind: "unknown" }, actions: AttachmentActions): HTMLElement {
  const node = el("div", "messages-attach");
  if (view.kind === "unknown") {
    node.append(attachmentHead("unknown", t("messages.attachment.unknown"), t("messages.attachment.newer")));
    return node;
  }
  node.append(attachmentHead(view.kind, attachmentTitle(view), attachmentFacts(view)));
  const row = el("div", "messages-attach-actions");
  if (view.kind === "point") {
    row.append(
      button("show-point", "messages.showPoint", () => actions.look(message)),
      button("route-here", "messages.routeHere", () => actions.routeHere(view)),
    );
  } else if (view.taken !== null) {
    const { kind, taken } = view;
    const { missing, more } = kind === "tour" ? actions.taken(message) : { missing: 0, more: false };
    node.append(takenState(missing));
    if (more) row.append(button("take-over", "messages.takeMore", () => actions.takeOver(message)));
    row.append(button("reveal", "messages.reveal", () => actions.reveal(kind, taken)));
  } else {
    const here = view.file === "here";
    if (view.file !== "here") node.append(el("p", "messages-attach-state", t(FILE_TEXTS[view.file])));
    if (offersLoading(view.file, message.from_me)) row.append(button("fetch", "messages.fetch", () => actions.fetch(message)));
    row.append(button("look", "messages.look", () => actions.look(message), !here));
    if (!message.from_me) row.append(button("take-over", "messages.take", () => actions.takeOver(message), !here));
  }
  node.append(row);
  return node;
}

function takenState(missing: number): HTMLElement {
  if (missing > 0) {
    const text = missing === 1 ? t("messages.taken.missing.one") : t("messages.taken.missing.other", { count: missing });
    return el("p", "messages-attach-state", text);
  }
  const state = el("p", "messages-attach-state done");
  state.innerHTML = ATTACHMENT_ICONS.taken;
  state.append(t("messages.taken"));
  return state;
}
