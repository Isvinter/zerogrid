/**
 * The 3D replay of a flight in Base: the bar over the map with play/pause,
 * speed, time slider, camera, values and close, and its keys. The replay
 * itself (terrain, layer, camera) is the shared core in `ui-shared/replay`.
 */
import { MercatorCoordinate, type CameraOptions } from "maplibre-gl";
import { prepare, SPEEDS, type Flight } from "../../../../ui-shared/replay/replay-core.js";
import { Replay, type ReplayMap, type ReplayState } from "../../../../ui-shared/replay/replay-view.js";
import { api, type TrackDetail } from "./api";
import { currentLocale, t } from "./i18n";
import { PHOTO_ICONS } from "./icons";
import type { MapView } from "./map";
import { endsOf, valueLine, type ReplayBlock } from "./replay-logic";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** Keys of a step: the arrows jump 10 s, with Shift 60 s. */
const STEP_S = 10;
const BIG_STEP_S = 60;
/** Room between the bar and the line of sources below it. */
const ABOVE_SOURCES_PX = 8;

/** Whether a key there belongs to the element: text is typed, a list chosen, a dialog used. */
function keyTaken(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target.closest("dialog, [role=dialog], select, textarea, [contenteditable]")) return true;
  return target instanceof HTMLInputElement && target.type !== "range";
}

/** Whether the space bar presses the element itself. */
function pressable(target: EventTarget | null): boolean {
  return target instanceof HTMLElement && target.closest("button, a[href], summary, [role=button], [role=tab]") !== null;
}

export class ReplayBar {
  private replay: Replay | null = null;
  /** The flight being played, for times on its clock. */
  private flight: Flight | null = null;
  private readonly listeners: ((state: ReplayState | null) => void)[] = [];
  /** Counts the openings: a later one, or closing meanwhile, makes an earlier one void. */
  private request = 0;
  /** The flight whose replay could not be opened, and why. */
  private refusal: { id: string; reason: ReplayBlock } | null = null;
  /** Set while the user drags the time slider: its value is theirs then. */
  private dragging = false;
  /** Whether the map's own keys were on before the replay took the arrows. */
  private mapKeys = false;
  /** Where the map looked before the replay; its pitch is the core's to give back. */
  private camera: CameraOptions | null = null;
  /** Keeps the bar above the line of sources, which takes two lines with long ones. */
  private readonly sources = new ResizeObserver((entries) => {
    const line = entries.at(-1)?.target;
    if (!line) return;
    const above = $("map-wrap").getBoundingClientRect().bottom - line.getBoundingClientRect().top;
    $("replay-bar").style.bottom = `${Math.round(above) + ABOVE_SOURCES_PX}px`;
  });

  constructor(private readonly view: MapView) {
    const bar = $("replay-bar");
    bar.setAttribute("aria-label", t("replay.label"));
    const speed = $<HTMLSelectElement>("replay-speed");
    speed.replaceChildren(
      ...SPEEDS.map((value) => {
        const option = document.createElement("option");
        option.value = String(value);
        option.textContent = `${value}×`;
        return option;
      }),
    );
    speed.addEventListener("change", () => this.replay?.setSpeed(Number(speed.value)));
    $("replay-play").addEventListener("click", () => this.replay?.toggle());
    $("replay-follow").addEventListener("click", () => this.replay?.setCamera("follow"));
    $("replay-free").addEventListener("click", () => this.replay?.setCamera("free"));
    const close = $("replay-close");
    close.innerHTML = PHOTO_ICONS.close;
    close.title = t("replay.close");
    close.setAttribute("aria-label", t("replay.close"));
    close.addEventListener("click", () => this.close());

    const time = $<HTMLInputElement>("replay-time");
    time.setAttribute("aria-label", t("replay.time"));
    time.addEventListener("pointerdown", () => (this.dragging = true));
    time.addEventListener("input", () => this.replay?.seek(Number(time.value)));
    const letGo = () => {
      if (!this.dragging) return;
      this.dragging = false;
      if (this.replay) this.render(this.replay.state);
    };
    time.addEventListener("change", letGo);
    // Also where the pointer is let go beside the slider.
    window.addEventListener("pointerup", letGo);
    window.addEventListener("pointercancel", letGo);

    // After menus and the photo view had their keys: they are registered earlier or take them first.
    document.addEventListener("keydown", (e) => this.key(e));
  }

  get isOpen(): boolean {
    return this.replay !== null;
  }

  /** The state of the open replay; `null` if none is open. */
  get state(): ReplayState | null {
    return this.replay?.state ?? null;
  }

  /** Hears every change of the replay, and `null` when it closes or could not open. */
  onState(listener: (state: ReplayState | null) => void): void {
    this.listeners.push(listener);
  }

  /** Why the replay of this flight could not be opened, if it was tried. */
  refused(id: string): ReplayBlock | null {
    return this.refusal?.id === id ? this.refusal.reason : null;
  }

  /** Forgets why a replay could not be opened, e.g. once other maps are installed. */
  forgetRefusal(): void {
    this.refusal = null;
  }

  /**
   * Opens the replay of the flight: loads the ground below it and puts it on
   * the map. `false` if it has no height or no ground below any point (see
   * `refused`), or if something else was opened or closed meanwhile.
   */
  async open(detail: TrackDetail): Promise<boolean> {
    this.close();
    const request = ++this.request;
    const id = detail.record.id;
    const flightDetail = detail.flight;
    if (flightDetail === null) return false;
    const ground = await api.flightGround(id);
    if (request !== this.request) return false;
    const points = flightDetail.profile.map((p, i) => ({
      t: p.time_ms,
      lon: p.lon,
      lat: p.lat,
      ele: p.ele,
      ground: ground[i] ?? null,
    }));
    const flight = prepare(points, endsOf(flightDetail));
    if (flight === null || points.every(({ ground }) => ground === null)) {
      this.refusal = { id, reason: flight === null ? "no_altitude" : "no_terrain" };
      this.emit(null);
      return false;
    }
    this.refusal = null;

    const { map } = this.view;
    this.camera = { center: map.getCenter(), zoom: map.getZoom(), bearing: map.getBearing() };
    this.mapKeys = map.keyboard.isEnabled();
    map.keyboard.disable();
    $("map-wrap").classList.add("replaying");
    this.view.setQuietTours(true);
    $("replay-bar").hidden = false;
    const sources = map.getContainer().querySelector(".maplibregl-ctrl-attrib");
    if (sources) this.sources.observe(sources);
    this.flight = flight;
    const time = $<HTMLInputElement>("replay-time");
    time.max = String(flight.durationMs);
    // The replay reports once while it is being built; that report is given below. The core's
    // types are looser than MapLibre's in two places only: `addSource` takes any object there,
    // and its camera hook hands back a LngLat built from the map's own class.
    let replay: Replay | null = null;
    try {
      replay = new Replay(map as unknown as ReplayMap, MercatorCoordinate, flight, (state) => {
        if (replay !== null && replay === this.replay) this.emit(state);
      });
    } catch (error) {
      this.teardown();
      throw error;
    }
    this.replay = replay;
    this.emit(replay.state);
    $("replay-play").focus({ preventScroll: true });
    return true;
  }

  /** Closes the replay; the map is as before. Also stops one being opened. */
  close(): void {
    this.request++;
    const replay = this.replay;
    if (replay === null) return;
    const focused = $("replay-bar").contains(document.activeElement);
    this.replay = null;
    try {
      replay.close();
    } finally {
      this.teardown();
    }
    // The focus goes back to the button that opened it, if that is still there.
    const button = $("flight-replay");
    if (focused && !button.hidden) button.focus({ preventScroll: true });
  }

  /** Takes the bar away and gives the map its keys and its view back. */
  private teardown(): void {
    const { map } = this.view;
    const camera = this.camera;
    this.camera = null;
    this.flight = null;
    this.dragging = false;
    if (this.mapKeys) map.keyboard.enable();
    $("map-wrap").classList.remove("replaying");
    this.view.setQuietTours(false);
    this.sources.disconnect();
    $("replay-bar").hidden = true;
    if (camera) map.jumpTo(camera);
    this.emit(null);
  }

  /** Seeks to a time of the flight's clock (ms since 1970), e.g. a point of the profile. */
  seekTo(timeMs: number): void {
    const first = this.flight?.fixes[0];
    if (first) this.replay?.seek(timeMs - first.t);
  }

  private emit(state: ReplayState | null): void {
    if (state) this.render(state);
    for (const listener of this.listeners) listener(state);
  }

  private render(state: ReplayState): void {
    const play = $("replay-play");
    const label = t(state.playing ? "replay.pause" : "replay.play");
    if (play.textContent !== label) play.textContent = label;
    const speed = $<HTMLSelectElement>("replay-speed");
    if (speed.value !== String(state.speed)) speed.value = String(state.speed);
    const time = $<HTMLInputElement>("replay-time");
    if (!this.dragging) time.value = String(Math.round(state.ms));
    $("replay-follow").setAttribute("aria-pressed", String(state.camera === "follow"));
    $("replay-free").setAttribute("aria-pressed", String(state.camera === "free"));
    const values = valueLine(state, {
      locale: currentLocale(),
      agl: (value) => t("replay.agl", { value }),
      aglAbout: (value) => t("replay.agl_about", { value }),
      aglNone: t("replay.agl_none"),
    });
    const line = $("replay-values");
    if (line.textContent !== values) line.textContent = values;
  }

  private key(e: KeyboardEvent): void {
    const replay = this.replay;
    if (replay === null || e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || keyTaken(e.target)) return;
    if (e.key === " ") {
      // A button pressed by the space bar does its own thing, e.g. play/pause.
      if (pressable(e.target)) return;
      // A held key repeats; it toggles once.
      if (!e.repeat) replay.toggle();
    } else if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
      const seconds = e.shiftKey ? BIG_STEP_S : STEP_S;
      replay.step(e.key === "ArrowLeft" ? -seconds : seconds);
    } else if (e.key === "Escape") {
      this.close();
    } else {
      return;
    }
    e.preventDefault();
  }
}
