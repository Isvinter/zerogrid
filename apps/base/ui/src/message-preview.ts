/**
 * A point, route or tour of a message on the map. The map takes the place of
 * the conversation, with a bar above it; tours, the planned route and search
 * hits are hidden meanwhile. "‹ Anna" or Esc goes back to the conversation.
 */
import { messages, type LatLon, type Line, type MessageView } from "./api";
import { t } from "./i18n";
import { ATTACHMENT_ICONS } from "./icons";
import type { MapView, PreviewPoint } from "./map";
import { attachmentFacts, attachmentTitle } from "./message-attachment";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** The route, as the planned one elsewhere on the map. */
const ROUTE_COLOR = "#0b63ce";

export interface MessagePreviewHost {
  /** The map comes to the place of the conversation, or goes again: see `shown`. */
  arrange(): void;
  takeOver(message: MessageView): Promise<void>;
  routeHere(point: LatLon): void;
  /** The user went back to the conversation from this message. */
  closed(message: string): void;
  showError(error: unknown): void;
}

/** `Escape` runs `leave` while `shown`, unless something on top took it (a menu, a dialog, an open choice). Held down, it leaves only one thing. */
export function leaveOnEscape(shown: () => boolean, leave: () => void): void {
  document.addEventListener("keydown", (e) => {
    if (e.key !== "Escape" || e.defaultPrevented || !shown() || document.querySelector("dialog[open]")) return;
    if (e.target instanceof HTMLSelectElement) return;
    e.preventDefault();
    if (!e.repeat) leave();
  });
}

interface Drawing {
  lines: Line;
  points: PreviewPoint[];
  color?: string;
}

/** Whether a message has something to look at on the map. */
const onMap = (message: MessageView) => ["point", "route", "tour"].includes(message.attachment?.kind ?? "");

async function read(message: MessageView): Promise<Drawing> {
  const view = message.attachment;
  if (view?.kind === "point") return { lines: [], points: [{ lat: view.lat, lon: view.lon }] };
  if (view?.kind === "route") {
    const plan = await messages.route(message.id);
    const lines = plan.legs.map((leg) => leg.line.map((p): [number, number] => [p.lon, p.lat]));
    return { lines, points: [], color: ROUTE_COLOR };
  }
  const tour = await messages.tour(message.id);
  const points = tour.media.flatMap(({ kind, lat, lon }) => (lat === null || lon === null ? [] : [{ lat, lon, media: kind }]));
  return { lines: tour.line, points };
}

export class MessagePreview {
  private open_: { message: MessageView; name: string } | null = null;
  /** The message being read for the preview, and a count: late answers are dropped. */
  private reading: string | null = null;
  private request = 0;
  private taking = false;

  constructor(
    private readonly view: MapView,
    private readonly host: MessagePreviewHost,
  ) {
    $("message-preview-back").addEventListener("click", () => this.back());
    $("message-preview-take").addEventListener("click", () => void this.take());
    $("message-preview-route").addEventListener("click", () => {
      const point = this.open_?.message.attachment;
      if (point?.kind === "point") this.host.routeHere({ lat: point.lat, lon: point.lon });
    });
    $("message-preview-taken").innerHTML = ATTACHMENT_ICONS.taken;
    $("message-preview-taken").append(t("messages.taken"));
    leaveOnEscape(() => this.shown(), () => this.back());
  }

  shown(): boolean {
    return this.open_ !== null;
  }

  /** Shows what `message` carries; `name` is the person of the conversation. */
  async open(message: MessageView, name: string): Promise<void> {
    if (!onMap(message)) return;
    const request = ++this.request;
    this.reading = message.id;
    let drawing: Drawing;
    try {
      drawing = await read(message);
    } catch (e) {
      if (request !== this.request) return;
      this.reading = null;
      this.host.showError(e);
      return;
    }
    if (request !== this.request) return;
    this.reading = null;
    this.open_ = { message, name };
    this.renderBar();
    this.host.arrange();
    // The map has its size from here on.
    this.view.resize();
    this.view.showPreview(drawing.lines, drawing.points, true, drawing.color);
    $("message-preview-back").focus({ preventScroll: true });
  }

  /** The conversation was read again: the bar follows, and the preview of a message that is gone closes. */
  follow(thread: MessageView[]): void {
    const id = this.open_?.message.id ?? this.reading;
    if (id === null) return;
    const message = thread.find((one) => one.id === id);
    if (message === undefined) this.close();
    else if (this.open_) {
      this.open_.message = message;
      this.renderBar();
    }
  }

  /** Ends the preview, also one still being read. */
  close(): void {
    this.request++;
    this.reading = null;
    if (this.open_ === null) return;
    this.open_ = null;
    this.view.clearPreview();
    this.renderBar();
    this.host.arrange();
  }

  private back(): void {
    const id = this.open_?.message.id;
    this.close();
    if (id !== undefined) this.host.closed(id);
  }

  private renderBar(): void {
    const bar = $("message-preview-bar");
    const view = this.open_?.message.attachment;
    bar.hidden = this.open_ === null;
    if (this.open_ === null || !view || view.kind === "image" || view.kind === "live" || view.kind === "call" || view.kind === "unknown") return;
    const { message, name } = this.open_;
    const title = attachmentTitle(view);
    const taken = view.kind !== "point" && view.taken !== null;
    $("message-preview-back").textContent = t("messages.preview.back", { name });
    $("message-preview-title").textContent = message.from_me
      ? t(`messages.preview.own.${view.kind}`, { title })
      : t(`messages.preview.title.${view.kind}`, { name, title });
    $("message-preview-facts").textContent = attachmentFacts(view);
    const take = $("message-preview-take");
    const focused = document.activeElement === take;
    take.hidden = view.kind === "point" || message.from_me || taken;
    $("message-preview-taken").hidden = !taken;
    $("message-preview-route").hidden = view.kind !== "point";
    if (focused && take.hidden) $("message-preview-back").focus({ preventScroll: true });
  }

  private async take(): Promise<void> {
    if (this.open_ === null || this.taking) return;
    this.taking = true;
    try {
      await this.host.takeOver(this.open_.message);
    } finally {
      this.taking = false;
    }
  }
}
