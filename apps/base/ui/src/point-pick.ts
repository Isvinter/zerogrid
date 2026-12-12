/**
 * "Punkt von der Karte": the map in place of the conversation, a click sets
 * the pin, a small form at it asks for the name. Another click moves the pin.
 */
import type { LatLon, PlacePoint } from "./api";
import { t } from "./i18n";
import type { MapView } from "./map";
import { el } from "./message-attachment";
import { leaveOnEscape } from "./message-preview";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** From the place of the pin down to the form, and up to it above the pin, in pixels. */
const BELOW_PX = 10;
const ABOVE_PX = 48;
const EDGE_PX = 8;

/** The small form "Name des Punkts" with "Senden"; `send` gets the name, "Kartenpunkt" for none. */
export function pointForm(send: (name: string) => void): { element: HTMLFormElement; name: HTMLInputElement } {
  const element = el("form", "floating point-form");
  element.id = "point-form";
  const label = el("label", "stacked");
  const name = el("input");
  name.id = "point-name";
  name.type = "text";
  name.autocomplete = "off";
  name.value = t("messages.point.unnamed");
  label.append(el("span", "", t("messages.point.name")), name);
  const row = el("div", "row dialog-buttons");
  const go = el("button", "primary", t("messages.send"));
  go.id = "point-send";
  row.append(go);
  element.append(label, row);
  element.addEventListener("submit", (e) => {
    e.preventDefault();
    send(name.value.trim() || t("messages.point.unnamed"));
  });
  return { element, name };
}

export interface PointPickHost {
  /** The map comes to the place of the conversation, or goes again: see `shown`. */
  arrange(): void;
}

export class PointPick {
  private open_: { send(point: PlacePoint): void; cancelled(): void } | null = null;
  private at: LatLon | null = null;
  private form: ReturnType<typeof pointForm> | null = null;

  constructor(
    private readonly view: MapView,
    private readonly host: PointPickHost,
  ) {
    $("point-pick-cancel").addEventListener("click", () => this.cancel());
    view.onClick((at) => this.clicked(at));
    view.map.on("move", () => this.place());
    view.map.on("resize", () => this.place());
    leaveOnEscape(() => this.shown(), () => this.cancel());
  }

  shown(): boolean {
    return this.open_ !== null;
  }

  /** Lets the user choose a place; one of the two is called, unless `close` comes first. */
  open(send: (point: PlacePoint) => void, cancelled: () => void): void {
    this.open_ = { send, cancelled };
    this.render();
    this.view.resize();
    this.view.showPreview([], [], false);
    this.view.setPicking(true);
    $("point-pick-cancel").focus({ preventScroll: true });
  }

  close(): void {
    if (this.open_ === null) return;
    this.open_ = null;
    this.at = null;
    this.form?.element.remove();
    this.form = null;
    this.view.setPicking(false);
    this.view.clearPreview();
    this.render();
  }

  private render(): void {
    $("point-pick-bar").hidden = this.open_ === null;
    this.host.arrange();
  }

  private cancel(): void {
    const open = this.open_;
    this.close();
    open?.cancelled();
  }

  private clicked(at: LatLon): void {
    if (this.open_ === null) return;
    this.at = at;
    this.view.showPreview([], [at], false);
    if (this.form === null) {
      this.form = pointForm((name) => this.send(name));
      $("map-wrap").append(this.form.element);
      this.form.name.select();
    }
    this.place();
    this.form.name.focus({ preventScroll: true });
  }

  private send(name: string): void {
    const { open_: open, at } = this;
    if (open === null || at === null) return;
    this.close();
    open.send({ ...at, name, address: null });
  }

  /** The form stays at its pin, below it or, at the foot of the map, above, and always on the map. */
  private place(): void {
    if (this.form === null || this.at === null) return;
    const { x, y } = this.view.map.project([this.at.lon, this.at.lat]);
    const { element } = this.form;
    const { clientWidth, clientHeight } = $("map-wrap");
    const below = y + BELOW_PX;
    const fits = below + element.offsetHeight + EDGE_PX <= clientHeight;
    const within = (at: number, size: number, room: number) => Math.max(EDGE_PX, Math.min(at, room - size - EDGE_PX));
    element.style.left = `${within(x - element.offsetWidth / 2, element.offsetWidth, clientWidth)}px`;
    element.style.top = `${within(fits ? below : y - ABOVE_PX - element.offsetHeight, element.offsetHeight, clientHeight)}px`;
  }
}
