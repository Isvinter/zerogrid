/**
 * The area below the map for a flight with a track: its altitude profile and
 * data, and its photos. It can be collapsed to its header line. A flight whose
 * recording is still being fetched by the synchronisation has the area too,
 * with a line saying so instead of its data.
 */
import type { FlightData, FlightProfilePoint, LatLon, TrackDetail } from "./api";
import { climb, distance, elevation, hours, kilometres, renderRows, speed } from "./format";
import { t, type MessageKey } from "./i18n";
import { PHOTO_ICONS } from "./icons";
import type { MapView } from "./map";
import type { PhotoStrip } from "./photos";
import { renderProfileChart, type ProfileChart } from "./profile-chart";
import type { ReplayBar } from "./replay-bar";
import { blocked, nearestIndex, type ReplayRegions } from "./replay-logic";
import type { ReplayState } from "../../../../ui-shared/replay/replay-view.js";
import { SELECTED_TOUR_COLOR } from "./tour-colors";
import { isFlight } from "./tour-filter";
import { clock, type ToursPanel } from "./tours";

export const PANE_KEY = "outdoor.flight-pane";
/**
 * How long the area stays, empty, while the next flight is loaded, as the map
 * would otherwise change its size twice.
 */
const STAY_MS = 400;

type PaneTab = "data" | "photos";
const TABS: PaneTab[] = ["data", "photos"];

/** What the area needs besides the map and the lists. */
export interface FlightPaneHost {
  replay: ReplayBar;
  /** What is installed, for the check of the replay button. */
  regions(): ReplayRegions;
  showMessage(text: string, kind?: "info" | "error"): void;
  showError(error: unknown): void;
}

interface Content {
  /** `null` while the recording is still being fetched. */
  data: FlightData | null;
  profile: FlightProfilePoint[];
  hasPhotos: boolean;
}

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** Whether the user collapsed the area. */
export function isCollapsed(): boolean {
  try {
    return localStorage.getItem(PANE_KEY) === "collapsed";
  } catch {
    return false;
  }
}

function storeCollapsed(collapsed: boolean): void {
  try {
    localStorage.setItem(PANE_KEY, collapsed ? "collapsed" : "open");
  } catch {
    // Not remembered then.
  }
}

/** `text` with the real minus sign, but none before a rounded 0, and as an approximate value if `about`. */
function shown(text: string, about: boolean): string {
  const signed = text.replace(/-(?=0 m)/g, "").replaceAll("-", "−");
  return about ? t("pane.about", { value: signed }) : signed;
}

function known(value: number | null, format: (value: number) => string): string {
  return value !== null && Number.isFinite(value) ? format(value) : "–";
}

function climbs(value: number | null, none: MessageKey | false, about: boolean): string {
  return known(value, (mps) => (none ? t(none) : shown(climb(mps), about)));
}

function dataRows(data: FlightData): [MessageKey, string][] {
  const { start_altitude_m: start, end_altitude_m: end, max_climb_mps: max, min_climb_mps: min } = data;
  const heights = (text: string) => shown(text, data.altitude_source === "pressure");
  const about = data.climb_source === "gps";
  return [
    ["pane.duration", known(data.duration_s, hours)],
    ["pane.times", `${clock(data.start_ms)} / ${clock(data.end_ms)}`],
    ["pane.heights", heights(`${elevation(start)} / ${elevation(end)}`)],
    ["pane.highest", heights(elevation(data.max_altitude_m))],
    ["pane.difference", heights(elevation(start === null || end === null ? null : start - end))],
    ["pane.distance", known(data.distance_m, distance)],
    ["pane.straight", known(data.straight_distance_m, distance)],
    ["pane.speed", known(data.avg_speed_mps, speed)],
    ["pane.climb", climbs(max, max !== null && max <= 0 && "pane.no_climb", about)],
    ["pane.sink", climbs(min, min !== null && min >= 0 && "pane.no_sink", about)],
  ];
}

/**
 * The four tiles of a flight in its view: flight time, highest point, height
 * difference and distance, as `dataRows` writes them. A flight by hand has
 * only its time; "–" stands for what is not known.
 */
export function flightTiles(detail: TrackDetail): [MessageKey, string][] {
  const flight = detail.flight;
  const rows = flight?.data ? dataRows(flight.data) : [];
  const value = (key: MessageKey) => rows.find(([row]) => row === key)?.[1] ?? "–";
  return [
    ["pane.duration", known(flight?.data?.duration_s ?? flight?.entry.duration_s ?? null, hours)],
    ["pane.highest", value("pane.highest")],
    ["pane.difference", value("pane.difference")],
    // Short and in kilometres, as on the tiles of a tour.
    ["tours.tile.distance", known(flight?.data?.distance_m ?? null, kilometres)],
  ];
}

/** Whether the same flight now has other times or another number of points than before. */
function changed(before: TrackDetail | null, after: TrackDetail | null): boolean {
  const [a, b] = [before?.flight, after?.flight];
  if (!a || !b || before?.record.id !== after?.record.id) return false;
  return a.data?.start_ms !== b.data?.start_ms || a.data?.end_ms !== b.data?.end_ms || a.profile.length !== b.profile.length;
}

export class FlightPane {
  /** What is shown of the open flight; `null` if it is none with a track or one being fetched. */
  private content: Content | null = null;
  private id: string | null = null;
  private active = false;
  private collapsed = isCollapsed();
  private tab: PaneTab = "data";
  /** Set while the area only keeps its place, see `STAY_MS`. */
  private staying: number | undefined;
  /** Whether the point on the map belongs to this profile. */
  private pointing = false;
  /** The drawn profile of the open flight, for the mark of the replay. */
  private chart: ProfileChart<FlightProfilePoint> | null = null;
  /** The selected tour or flight, for opening its replay. */
  private detail: TrackDetail | null = null;
  /** Whether the button shows the replay as open. */
  private replayShown = false;

  constructor(
    private readonly view: MapView,
    private readonly tours: ToursPanel,
    private readonly photos: PhotoStrip,
    private readonly host: FlightPaneHost,
  ) {
    $("flight-pane").setAttribute("aria-label", t("pane.label"));
    $("flight-tabs").setAttribute("aria-label", t("pane.label"));
    const toggle = $("flight-pane-toggle");
    toggle.innerHTML = PHOTO_ICONS.prev;
    // Whether it is open is in `aria-expanded`.
    toggle.setAttribute("aria-label", t("pane.label"));
    toggle.addEventListener("click", () => this.collapse(!this.collapsed));
    $("flight-photos-add").addEventListener("click", () => photos.add());
    $("flight-replay").addEventListener("click", () => this.toggleReplay());
    host.replay.onState((state) => {
      this.markReplay(state);
      // Only an opening, a closing or a refusal changes the button, not every frame.
      if (state === null || !this.replayShown) this.renderReplayButton();
    });
    for (const tab of TABS) {
      $(`flight-tab-${tab}`).addEventListener("click", () => {
        this.tab = tab;
        this.collapse(false);
        if (tab === "photos") photos.showSelected();
      });
    }
    tours.onSelect((detail) => this.update(detail));
    photos.onFolderPhotos(() => this.photosChanged());
    this.render();
  }

  /** Shows the area only in the "Touren" section. */
  setActive(active: boolean): void {
    this.active = active;
    if (!active) this.host.replay.close();
    this.stopStaying();
    this.render();
  }

  /** The selected tour or its details changed. */
  private update(detail: TrackDetail | null): void {
    const stay = detail === null && (this.content !== null || this.staying !== undefined);
    this.stopStaying();
    const id = detail?.record.id ?? null;
    if (id !== this.id) this.tab = "data";
    const content = this.contentOf(detail);
    // Another flight, one without its profile now, or one with other times or points (e.g. after
    // "Zeiten ändern": other ground measurements) ends the replay.
    if (id !== this.id || !content || content.profile.length === 0 || changed(this.detail, detail)) {
      this.host.replay.close();
    }
    this.id = id;
    this.content = content;
    this.detail = detail;
    if (stay && this.active) {
      this.staying = window.setTimeout(() => {
        this.stopStaying();
        this.render();
      }, STAY_MS);
    }
    this.point(null);
    if (this.content) this.renderData(this.content);
    this.render();
  }

  private contentOf(detail: TrackDetail | null): Content | null {
    if (!detail?.flight) return null;
    if (!isFlight(this.tours.item(detail.record.id)?.record ?? detail.record)) return null;
    const { data, profile, pending } = detail.flight;
    // Also those of photo folders; the filmstrip heard of the flight before.
    const hasPhotos = this.photos.count() > 0;
    if (data && profile.length > 0) return { data, profile, hasPhotos };
    return pending ? { data: null, profile: [], hasPhotos } : null;
  }

  /** Photos of folders came to the open flight or went: its replay, its profile and the tab stay as they are. */
  private photosChanged(): void {
    const hasPhotos = this.photos.count() > 0;
    if (this.content === null || this.content.hasPhotos === hasPhotos) return;
    this.content.hasPhotos = hasPhotos;
    this.render();
  }

  /** What is installed changed: the replay button may be able to do more or less now. */
  regionsChanged(): void {
    // Ground may be there now for a flight that had none: it may try again.
    this.host.replay.forgetRefusal();
    this.renderReplayButton();
  }

  private toggleReplay(): void {
    const { replay } = this.host;
    if (replay.isOpen) {
      replay.close();
      return;
    }
    const detail = this.detail;
    if (detail === null) return;
    replay
      .open(detail)
      .then(() => {
        // The quick check let the click through, the one with the ground did not: say why.
        const reason = replay.refused(detail.record.id);
        if (reason !== null) this.host.showMessage(t(`replay.${reason}`), "error");
      })
      .catch((error: unknown) => this.host.showError(error));
  }

  /** The button is there for a flight with a profile, grey with the reason if it cannot have a replay. */
  private renderReplayButton(): void {
    const button = $<HTMLButtonElement>("flight-replay");
    const profile = this.content?.data ? this.content.profile : [];
    button.hidden = profile.length === 0;
    const { replay } = this.host;
    const reason = this.id === null ? null : (replay.refused(this.id) ?? blocked(profile, this.host.regions()));
    const open = replay.isOpen;
    button.disabled = !open && reason !== null && !button.hidden;
    const why = button.disabled && reason !== null ? t(`replay.${reason}`) : "";
    button.title = why;
    $("flight-replay-reason").textContent = why;
    button.setAttribute("aria-pressed", String(open));
    this.replayShown = open;
  }

  /** Marks the moment of the replay in the profile: its nearest point in time. */
  private markReplay(state: ReplayState | null): void {
    const profile = this.content?.profile ?? [];
    this.chart?.mark(state === null ? null : (profile[nearestIndex(profile, state.moment.t)] ?? null));
  }

  private stopStaying(): void {
    window.clearTimeout(this.staying);
    this.staying = undefined;
  }

  private collapse(collapsed: boolean): void {
    if (collapsed !== this.collapsed) storeCollapsed(collapsed);
    this.collapsed = collapsed;
    this.render();
  }

  /** Marks a place of the profile on the map. Only its own mark is taken away: routes use the same one. */
  private point(at: LatLon | null): void {
    if (at === null && !this.pointing) return;
    this.pointing = at !== null;
    this.view.showProfileCursor(at);
  }

  private renderData({ data, profile }: Content): void {
    renderRows($("flight-values"), data ? dataRows(data) : []);
    const chart = $("flight-chart");
    this.chart = null;
    if (data === null || profile.every(({ ele }) => ele === null)) {
      const none = document.createElement("p");
      none.className = "hint";
      none.textContent = t(data === null ? "pane.pending" : "pane.no_altitude");
      chart.replaceChildren(none);
      return;
    }
    const start = profile[0]!.time_ms;
    const { replay } = this.host;
    this.chart = renderProfileChart(
      chart,
      profile,
      (point) => this.point(point),
      {
        at: (point) => (point.time_ms - start) / 1000,
        label: hours,
        pointLabel: (point) => clock(point.time_ms),
        heights: (text) => shown(text, data.altitude_source === "pressure"),
        onPick: (point) => {
          if (replay.isOpen) replay.seekTo(point.time_ms);
        },
      },
      { colorOf: () => SELECTED_TOUR_COLOR, stageEnds: [] },
    );
    this.markReplay(replay.state);
  }

  /** Shows what there is to show now, and gives the map the rest. */
  private render(): void {
    const { content, collapsed } = this;
    const staying = content === null && this.staying !== undefined;
    const tabs = content?.hasPhotos === true;
    if (!tabs) this.tab = "data";
    const pane = $("flight-pane");
    pane.hidden = !this.active || (content === null && !staying);
    pane.classList.toggle("staying", staying);
    pane.classList.toggle("collapsed", collapsed);
    if (!staying) this.photos.dock(content ? $("flight-photos") : null);

    // The focus goes to what comes instead of the button that has it.
    const add = $("flight-photos-add");
    const list = $("flight-tabs");
    const [old, next] = tabs ? [add, $("flight-tab-data")] : [list, add];
    const focused = old.contains(document.activeElement);
    list.hidden = !tabs;
    add.hidden = tabs;
    $("flight-pane-title").hidden = tabs;
    if (focused) next.focus({ preventScroll: true });
    this.renderReplayButton();

    $("flight-pane-body").hidden = collapsed;
    for (const tab of TABS) {
      $(`flight-tab-${tab}`).setAttribute("aria-selected", String(tab === this.tab));
      $(`flight-${tab}`).hidden = tab !== this.tab;
    }
    const toggle = $("flight-pane-toggle");
    toggle.setAttribute("aria-expanded", String(!collapsed));
    toggle.title = t(collapsed ? "pane.expand" : "pane.collapse");
    if (pane.hidden || staying || collapsed || this.tab !== "data") this.point(null);
    this.view.resize();
  }
}
