/** The map view: base map, own position, live track and the tours shown. */
import { convertFileSrc } from "@tauri-apps/api/core";
import {
  addProtocol,
  LngLat,
  LngLatBounds,
  Map as MapLibreMap,
  Marker,
  NavigationControl,
  Popup,
  ScaleControl,
  setWorkerUrl,
  type CameraOptions,
  type ExpressionSpecification,
  type GeoJSONSource,
  type MapMouseEvent,
  type PointLike,
  type StyleSpecification,
} from "maplibre-gl";
import mlcontour from "maplibre-contour";
import "maplibre-gl/dist/maplibre-gl.css";
import { labelsAbove } from "./live-logic";
import { AIRSPACE_ATTRIBUTION, AIRSPACE_LAYER_IDS, AIRSPACE_SOURCE, airspaceLayers } from "./airspace";
import { NOTE_PATHS, PHOTO_PATHS, type NoteIcon } from "./icons";
import type { AirspaceCollection, Bbox, Fix, LatLon, Line, MediaKind, RegionsOverview } from "./api";
import { SELECTED_TOUR_COLOR } from "./tour-colors";

// The worker files are copied next to the bundle by vite.config.ts.
setWorkerUrl(new URL("maplibre/maplibre-gl-worker.mjs", document.baseURI).href);

export type BaseStyle = "topo" | "winter" | "flying" | "online";

const OFFLINE_STYLES = { topo: "topo-summer.json", winter: "topo-winter.json", flying: "flying.json" } as const;
const SLOPE = "slope";

const ONLINE_STYLE = "https://tiles.openfreemap.org/styles/liberty";
/** Base URL of the tile protocol served by the core, e.g. `tiles://localhost/`. */
const TILES = convertFileSrc("", "tiles");
const EMPTY_STYLE: StyleSpecification = { version: 8, sources: {}, layers: [] };
/** Following the position moves the map at once unless it has to move further than this. */
const FOLLOW_GLIDE_PX = 60;
const LIVE = "live-track";
/** The tours shown in "Touren", one line per tour in its colour. */
const TOURS = "tours";
const TOUR_CASING = "tours-casing";
/** A section of a tour picked in the list. */
const HIGHLIGHT = "tour-highlight";
/** The photos of the selected tour; pins close together on screen are drawn as one. */
const PHOTO_PINS = "photo-pins";
/** The notes of the tours on the map. */
const NOTE_PINS = "note-pins";
/** What joins a note pin to its place. */
const NOTE_STEMS = "note-stems";
/** Radius of a note pin and how far its middle is above its place, in pixels: clear of a photo pin there. */
const NOTE_PIN_RADIUS = 11;
const NOTE_PIN_RISE = 27;
/** Note pins are drawn with this many pixels per pixel of the page, to be sharp on every screen. */
const NOTE_PIN_SCALE = 3;
/** How far from a pin, in pixels, the pointer still counts as on it. */
const PIN_TOLERANCE_PX = 3;
const ROUTE = "planned-route";
/** The area chosen for a new region. */
const AREA = "build-area";
/** Which edges of the area a handle moves: west or east, south or north. */
const AREA_HANDLES: ["w" | "e" | null, "s" | "n" | null][] = [
  ["w", "n"], [null, "n"], ["e", "n"], ["e", null], ["e", "s"], [null, "s"], ["w", "s"], ["w", null],
];

/** Corners in order: west < east, south < north. */
function normalize([a, b, c, d]: Bbox): Bbox {
  return [Math.min(a, c), Math.min(b, d), Math.max(a, c), Math.max(b, d)];
}

function areaData(area: Bbox | null) {
  if (!area) return { type: "FeatureCollection" as const, features: [] };
  const [w, s, e, n] = area;
  const ring = [[w, s], [e, s], [e, n], [w, n], [w, s]];
  return {
    type: "FeatureCollection" as const,
    features: [
      { type: "Feature" as const, properties: {}, geometry: { type: "Polygon" as const, coordinates: [ring] } },
    ],
  };
}

const SEARCH_HITS = "search-hits";
/** How far from a search hit, in pixels, a click still counts as on it. */
const SEARCH_HIT_TOLERANCE_PX = 4;
/** Moved by this much with a button down, the pointer drags; as MapLibre has it. */
const CLICK_TOLERANCE_PX = 3;

/** What a message carries, looked at on the map (see `showPreview`). */
const PREVIEW = "preview";
const PREVIEW_LAYERS = [`${PREVIEW}-casing`, PREVIEW, `${PREVIEW}-ends`, `${PREVIEW}-media`];
const PREVIEW_PIN_COLOR = "#1f7a52";

/** A place of a preview: a pin, or with `media` a small round marker with the sign of a photo or note. */
export interface PreviewPoint extends LatLon {
  media?: MediaKind;
}

interface Preview {
  lines: Line;
  points: PreviewPoint[];
  color: string;
}

const previewImage = (media: MediaKind) => `${PREVIEW}-${media}`;

function previewData(preview: Preview | null) {
  const lines = preview?.lines.filter((segment) => segment.length > 1) ?? [];
  const first = lines[0]?.[0];
  const last = lines[lines.length - 1]?.slice(-1)[0];
  const point = (coordinates: [number, number], properties: object) => ({
    type: "Feature" as const,
    properties,
    geometry: { type: "Point" as const, coordinates },
  });
  return {
    type: "FeatureCollection" as const,
    features: [
      { ...multiLine(lines), properties: { color: preview?.color ?? "" } },
      ...(first && last ? [first, last].map((at) => point(at, { end: true, color: preview?.color ?? "" })) : []),
      ...(preview?.points ?? []).flatMap((at) =>
        at.media === undefined ? [] : [point([at.lon, at.lat], { image: previewImage(at.media) })],
      ),
    ],
  };
}

/** The marker of a photo or note in a preview: a white circle with its sign, in the colour of a tour. */
function previewMarkerImage(media: MediaKind): ImageData {
  const size = 28;
  const box = 14;
  const context = pinCanvas(size, size);
  context.beginPath();
  context.arc(size / 2, size / 2, 13, 0, 2 * Math.PI);
  context.fillStyle = "#ffffff";
  context.fill();
  context.strokeStyle = SELECTED_TOUR_COLOR;
  context.lineWidth = 2;
  context.stroke();
  context.translate((size - box) / 2, (size - box) / 2);
  context.scale(box / 24, box / 24);
  for (const path of media === "photo" ? PHOTO_PATHS : NOTE_PATHS[media]) context.stroke(new Path2D(path));
  return context.getImageData(0, 0, size * NOTE_PIN_SCALE, size * NOTE_PIN_SCALE);
}

/** Somebody who sends the live position, as drawn on the map; the texts come from the caller. */
export interface LivePerson extends LatLon {
  id: string;
  name: string;
  /** The letter in the dot. */
  initial: string;
  /** How old the position is, after the name. */
  age: string;
  /** An old position: the dot is paler. */
  stale: boolean;
}

/** The dot of a person: a button on the map, with the label as a part of it. */
interface LiveDot {
  marker: Marker;
  dot: HTMLButtonElement;
  letter: HTMLElement;
  label: HTMLElement;
  name: HTMLElement;
  age: HTMLElement;
  /** As wide as the label is drawn; 0 until it is measured. */
  width: number;
}

/** Where the map looks. */
export interface MapCamera {
  center: [number, number];
  zoom: number;
}

function searchHitData(points: LatLon[]) {
  return {
    type: "FeatureCollection" as const,
    features: points.map((point, index) => ({
      type: "Feature" as const,
      properties: { index },
      geometry: { type: "Point" as const, coordinates: [point.lon, point.lat] },
    })),
  };
}

/** Widths in pixels of the tours' lines and of the white casing below them. */
export const TOUR_WIDTHS = { selected: { line: 5, casing: 9 }, other: { line: 4, casing: 7 } };

/**
 * The tours' lines while a flight is replayed in 3D: the same colours on the same casing, but thin
 * and half transparent, so that the line on the ground stays below the track in the air.
 */
const QUIET_TOURS = { factor: 0.6, opacity: 0.6 };

/** One tour as drawn on the map. */
export interface TourLine {
  id: string;
  color: string;
  selected: boolean;
  line: Line;
}

/** The selected tour comes last, so that it is drawn above the others. */
function tourData(tours: TourLine[]) {
  return {
    type: "FeatureCollection" as const,
    features: [...tours.filter((tour) => !tour.selected), ...tours.filter((tour) => tour.selected)].map((tour) => ({
      ...multiLine(tour.line),
      properties: { id: tour.id, color: tour.color, selected: tour.selected },
    })),
  };
}

/** The highlighted section as a line and its start point, which stays visible for a rest. */
function highlightData(line: [number, number][] | null) {
  const features = [];
  if (line && line.length > 0) {
    features.push({
      type: "Feature" as const,
      properties: {},
      geometry: { type: "Point" as const, coordinates: line[0]! },
    });
    if (line.length > 1) {
      features.push({ type: "Feature" as const, properties: {}, geometry: { type: "LineString" as const, coordinates: line } });
    }
  }
  return { type: "FeatureCollection" as const, features };
}

/** Photos at one place on the map: all photos of a rest, or a single photo. */
export type PhotoPin = { ids: string[]; lat: number; lon: number };

/** What the photos panel wants to know about the photo pins. */
export interface PhotoPinHandlers {
  /** A pin with one photo was clicked. */
  open(id: string): void;
  /** The pointer is on a pin, or clicked one with several photos; `at` is its screen point in the map. */
  hover(ids: string[], at: { x: number; y: number }): void;
  /** The pointer left the pin. */
  leave(): void;
}

function photoPinData(pins: PhotoPin[]) {
  return {
    type: "FeatureCollection" as const,
    features: pins.map((pin) => ({
      type: "Feature" as const,
      properties: { count: pin.ids.length, ids: pin.ids.join(",") },
      geometry: { type: "Point" as const, coordinates: [pin.lon, pin.lat] },
    })),
  };
}

/** A note with a place; `both`: a voice note with its recording and a text. */
export interface NotePin {
  id: string;
  icon: NoteIcon | "both";
  lat: number;
  lon: number;
}

function notePinData(pins: NotePin[]) {
  return {
    type: "FeatureCollection" as const,
    features: pins.map((pin) => ({
      type: "Feature" as const,
      properties: { id: pin.id, icon: pin.icon },
      geometry: { type: "Point" as const, coordinates: [pin.lon, pin.lat] },
    })),
  };
}

/** A canvas of `width` × `height` page pixels for a picture on the map. */
function pinCanvas(width: number, height: number): CanvasRenderingContext2D {
  const canvas = document.createElement("canvas");
  canvas.width = width * NOTE_PIN_SCALE;
  canvas.height = height * NOTE_PIN_SCALE;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("no 2d canvas");
  context.scale(NOTE_PIN_SCALE, NOTE_PIN_SCALE);
  context.lineCap = "round";
  context.lineJoin = "round";
  return context;
}

/** The upper part of a note pin with its icons: round, and wider for more than one. */
function notePinImage(icons: NoteIcon[]): ImageData {
  /** From the middle of one icon to the next. */
  const step = 17;
  const height = 2 * (NOTE_PIN_RADIUS + 1);
  const middle = height / 2;
  const last = middle + (icons.length - 1) * step;
  const width = last + middle;
  const context = pinCanvas(width, height);
  context.beginPath();
  context.arc(middle, middle, NOTE_PIN_RADIUS, Math.PI / 2, (3 * Math.PI) / 2);
  context.arc(last, middle, NOTE_PIN_RADIUS, -Math.PI / 2, Math.PI / 2);
  context.closePath();
  context.fillStyle = "#ffffff";
  context.fill();
  context.strokeStyle = "#1c2420";
  context.lineWidth = 1.5;
  context.stroke();
  // The icons are drawn in a box of 24 × 24.
  const box = 14;
  context.lineWidth = 2.5;
  icons.forEach((icon, i) => {
    context.save();
    context.translate(middle + i * step - box / 2, middle - box / 2);
    context.scale(box / 24, box / 24);
    for (const path of NOTE_PATHS[icon]) context.stroke(new Path2D(path));
    context.restore();
  });
  return context.getImageData(0, 0, width * NOTE_PIN_SCALE, height * NOTE_PIN_SCALE);
}

/** The line from a note pin down to its place, which is the middle of the picture. */
function noteStemImage(): ImageData {
  const width = 10;
  const height = 2 * NOTE_PIN_RISE;
  const context = pinCanvas(width, height);
  const [x, y] = [width / 2, height / 2];
  for (const [color, line, dot] of [["#ffffff", 5, 4.5], ["#1c2420", 2, 3]] as const) {
    context.strokeStyle = color;
    context.fillStyle = color;
    context.lineWidth = line;
    context.beginPath();
    context.moveTo(x, NOTE_PIN_RADIUS);
    context.lineTo(x, y);
    context.stroke();
    context.beginPath();
    context.arc(x, y, dot, 0, 2 * Math.PI);
    context.fill();
  }
  return context.getImageData(0, 0, width * NOTE_PIN_SCALE, height * NOTE_PIN_SCALE);
}

/** Layers of the tours, all shown or hidden with the "Touren" section. */
const TOUR_LAYERS = [
  TOUR_CASING,
  TOURS,
  `${HIGHLIGHT}-line`,
  `${HIGHLIGHT}-point`,
  NOTE_STEMS,
  PHOTO_PINS,
  `${PHOTO_PINS}-count`,
  NOTE_PINS,
];

const ROUTE_LAYERS = [`${ROUTE}-casing`, ROUTE, `${ROUTE}-failed`];

/** Lines drawn above the tours, in this order. */
const OVERLAYS = [
  [ROUTE, "#0b63ce"],
  [LIVE, "#d93025"],
] as const;

/** One leg of the planned route as drawn on the map. */
export interface RouteLeg {
  line: LatLon[];
  color: string;
  /** Drawn dashed: the leg could not be computed, `line` is the straight way. */
  failed: boolean;
}

function routeData(legs: RouteLeg[]) {
  return {
    type: "FeatureCollection" as const,
    features: legs
      .filter((leg) => leg.line.length >= 2)
      .map((leg) => ({
        type: "Feature" as const,
        properties: { color: leg.color, failed: leg.failed },
        geometry: { type: "LineString" as const, coordinates: leg.line.map((p) => [p.lon, p.lat]) },
      })),
  };
}

/** What the route panel wants to know about its waypoint markers. */
export interface WaypointHandlers {
  moved(index: number, to: LatLon): void;
  removed(index: number): void;
  stageToggled(index: number): void;
}

/** Texts of the waypoint menu, given by the caller (the map knows no language). */
export interface WaypointMenuTexts {
  stageEnd: string;
  remove: string;
}

// Contour lines are computed from the elevation tiles of the installed regions.
// `contour-dem` answers a missing tile with a tile of "no value", see tiles.rs.
const CONTOUR_DEM = {
  url: `${TILES}contour-dem/{z}/{x}/{y}`,
  encoding: "terrarium",
  maxzoom: 13,
  cacheSize: 100,
  timeoutMs: 10_000,
} as const;
const contours = new mlcontour.DemSource({ ...CONTOUR_DEM, worker: true });
addProtocol(contours.sharedDemProtocolId, contours.sharedDemProtocolV4);
addProtocol(contours.contourProtocolId, contours.contourProtocolV4);
const CONTOUR_TILES = contours.contourProtocolUrl({
  // Minor and major interval in metres from each zoom level on.
  thresholds: { 11: [100, 500], 12: [50, 250], 13: [20, 100], 15: [10, 50] },
  elevationKey: "ele",
  levelKey: "level",
  contourLayer: "contours",
  overzoom: 1,
});

/** The part of the contour source's worker connection that is not in its types. */
interface ContourWorker {
  managerId: number;
  actor: {
    send(name: "init", transfer: [], abort: AbortController, timer: undefined, message: object): Promise<unknown>;
  };
}

/**
 * Drops every cached elevation and contour tile, among them the "no value"
 * answers for places that may have elevation data now. Initialising the same
 * manager again replaces it inside the one shared worker, so neither a worker
 * nor a protocol is added. maplibre-contour is pinned, as this uses its internals.
 */
function forgetContourTiles(): Promise<unknown> {
  const { managerId, actor } = contours.manager as unknown as ContourWorker;
  const { url: demUrlPattern, encoding, maxzoom, cacheSize, timeoutMs } = CONTOUR_DEM;
  return actor.send("init", [], new AbortController(), undefined, {
    managerId,
    demUrlPattern,
    encoding,
    maxzoom,
    cacheSize,
    timeoutMs,
  });
}

/** The elevation data the contour cache was filled from. */
let contourData: string | null = null;
let contoursFresh: Promise<unknown> = Promise.resolve();

/** Empties the contour cache, which all maps share, if the regions have other elevation data than before. */
export function freshContours(overview: RegionsOverview): Promise<unknown> {
  // One after the other: nobody goes on while another still empties it.
  contoursFresh = contoursFresh
    .catch(() => undefined)
    .then(async () => {
      const data = JSON.stringify(overview.dem_regions);
      if (contourData !== null && data !== contourData) await forgetContourTiles();
      contourData = data;
    });
  return contoursFresh;
}

const multiLine = (line: Line) => ({
  type: "Feature" as const,
  properties: {},
  geometry: { type: "MultiLineString" as const, coordinates: line.filter((segment) => segment.length > 1) },
});

/** Takes hillshading and contour lines out of a style, for regions without elevation data. */
function removeElevation(style: StyleSpecification): void {
  const elevation = ["dem", "contours"];
  style.layers = style.layers.filter((layer) => !("source" in layer && elevation.includes(layer.source)));
  for (const id of elevation) delete style.sources[id];
}

/** Fills in the placeholders of a bundled style (see scripts/make-style.py). */
export async function offlineStyle(file: string, overview: RegionsOverview | null): Promise<StyleSpecification> {
  const response = await fetch(new URL(`map/styles/${file}`, document.baseURI));
  const style = (await response.json()) as StyleSpecification;
  const bounds = overview?.installed_bounds ?? null;
  // The fonts come with the app; the photo pins need them even without a region.
  style.glyphs = style.glyphs?.replace("__FONTS__", `${TILES}fonts/`);
  if (!bounds) {
    // Nothing installed: nothing to request, show the bare background.
    return { ...style, sources: {}, layers: style.layers.filter((layer) => layer.type === "background") };
  }
  if (!overview?.dem_regions.length) removeElevation(style);
  const fill = (url: string) => url.replace("__TILES__", TILES).replace("__CONTOURS__", CONTOUR_TILES);
  for (const [id, source] of Object.entries(style.sources)) {
    if (source.type !== "vector" && source.type !== "raster-dem" && source.type !== "raster") continue;
    source.tiles = source.tiles?.map(fill);
    // There are no tiles outside the installed regions; do not ask for them.
    source.bounds = bounds;
    if (id === "basemap") source.attribution = overview?.attribution.join(" · ");
  }
  return style;
}

/** Small pictograms for the points of interest, drawn once per style. */
export function drawIcon(name: string): ImageData | null {
  const size = 32;
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = size;
  const c = canvas.getContext("2d");
  if (!c) return null;
  c.lineJoin = "round";
  c.lineWidth = 3;
  c.strokeStyle = "#ffffff";
  const shape = (fill: string, points: [number, number][]) => {
    c.beginPath();
    points.forEach(([x, y], i) => (i === 0 ? c.moveTo(x, y) : c.lineTo(x, y)));
    c.closePath();
    c.stroke();
    c.fillStyle = fill;
    c.fill();
  };
  const circle = (fill: string, radius: number) => {
    c.beginPath();
    c.arc(16, 16, radius, 0, 2 * Math.PI);
    c.stroke();
    c.fillStyle = fill;
    c.fill();
  };
  const house: [number, number][] = [[16, 5], [28, 15], [25, 15], [25, 26], [7, 26], [7, 15], [4, 15]];
  switch (name) {
    case "peak":
      shape("#4a3b28", [[16, 6], [27, 25], [5, 25]]);
      break;
    case "saddle":
      shape("#6d5a43", [[5, 9], [16, 16], [27, 9], [27, 14], [16, 22], [5, 14]]);
      break;
    case "hut":
      shape("#a3261f", house);
      break;
    case "shelter":
      shape("#6d5a43", house);
      break;
    case "viewpoint":
      shape("#6d5a43", [[16, 24], [4, 10], [28, 10]]);
      break;
    case "spring":
      circle("#2f7fc4", 7);
      break;
    // The flight map, as in Sky.
    case "aerodrome":
      // Blue circle with a runway bar.
      circle("#1a3f8f", 11);
      c.fillStyle = "#ffffff";
      c.fillRect(7, 14, 18, 4);
      break;
    case "fly-takeoff":
      shape("#1f8a24", [[16, 3], [29, 27], [3, 27]]);
      break;
    case "fly-training":
      shape("#6cbf4f", [[16, 3], [29, 27], [3, 27]]);
      break;
    case "fly-landing":
    case "fly-toplanding":
      // Yellow circle with "L" (top landing: "T").
      c.beginPath();
      c.arc(16, 16, 12, 0, 2 * Math.PI);
      c.fillStyle = "#f2c200";
      c.fill();
      c.strokeStyle = "#6b4e00";
      c.lineWidth = 2;
      c.stroke();
      c.fillStyle = "#3d2c00";
      c.font = "bold 17px sans-serif";
      c.textAlign = "center";
      c.textBaseline = "middle";
      c.fillText(name === "fly-landing" ? "L" : "T", 16, 17);
      break;
    case "fly-site":
      circle("#6e6e6e", 10);
      break;
    case "fly-obstacle":
      // Aviation obstacle symbol: an inverted V with a dot at its foot, dark on a white edge.
      for (const ink of ["#ffffff", "#1a1a1a"]) {
        c.strokeStyle = ink;
        c.fillStyle = ink;
        c.lineWidth = ink === "#ffffff" ? 6 : 3;
        c.beginPath();
        c.moveTo(6, 28);
        c.lineTo(16, 4);
        c.lineTo(26, 28);
        c.stroke();
        c.beginPath();
        c.arc(16, 24, ink === "#ffffff" ? 4.5 : 3, 0, 2 * Math.PI);
        c.fill();
      }
      break;
    default:
      return null;
  }
  return c.getImageData(0, 0, size, size);
}

export class MapView {
  readonly map: MapLibreMap;
  private readonly marker: Marker;
  private markerShown = false;
  private readonly lines: Record<string, Line> = { [LIVE]: [] };
  private tours: TourLine[] = [];
  private highlight: [number, number][] | null = null;
  private photoPins: PhotoPin[] = [];
  private notePins: NotePin[] = [];
  private waypointMarkers: Marker[] = [];
  private waypointMenu: Popup | null = null;
  private routeLegs: RouteLeg[] = [];
  private readonly cursor: Marker;
  private readonly searchPin = new Marker({ color: "#b3261e" });
  private searchHits: LatLon[] = [];
  /** The dots of people by their ids, from north to south. */
  private liveDots = new Map<string, LiveDot>();
  private liveListener: ((id: string) => void) | null = null;
  /** Where the search pin stands while the search's layers are hidden. */
  private searchPinAt: LatLon | null = null;
  /** Which section-owned layers are shown; kept across style changes. */
  private readonly visible = { search: true, track: true };
  /** What a message carries, while it is looked at; what belongs to the areas is hidden meanwhile. */
  private preview: Preview | null = null;
  private previewPins: Marker[] = [];
  /** Where the map looked before the preview. */
  private beforePreview: CameraOptions | null = null;
  /** Clicks set waypoints. */
  private picking = false;
  /** Waypoints can be dragged and have a menu only in the "plan" section. */
  private waypointsEditable = true;
  private quietTours = false;
  /** Counts style changes so that a slow style load cannot overwrite a newer choice. */
  private styleRequest = 0;
  private slopeOpacity = 0.6;
  private airspaceData: AirspaceCollection = { type: "FeatureCollection", features: [] };
  private airspaceVisible = false;
  private styleListener: (() => void) | null = null;
  private area: Bbox | null = null;
  private areaHandles: Marker[] = [];
  private areaListener: ((area: Bbox | null) => void) | null = null;
  private drawStart: [number, number] | null = null;
  /** Where the rectangle was grabbed for moving, and where it was then. */
  private grab: { at: [number, number]; area: Bbox } | null = null;
  followPosition = true;
  /** The size of the page's map the map has taken over, see `takeSize`. */
  private size: string;

  constructor(container: string) {
    this.map = new MapLibreMap({
      container,
      style: EMPTY_STYLE,
      center: [11.57, 47.68],
      zoom: 11,
      maxZoom: 19,
      // Done below: MapLibre would take over the size once more after `resize`, as another move.
      trackResize: false,
    });
    this.size = this.pageSize();
    new ResizeObserver(() => this.takeSize()).observe(this.map.getContainer());
    this.map.addControl(new NavigationControl(), "top-right");
    this.map.addControl(new ScaleControl({ unit: "metric" }), "bottom-right");

    const dot = document.createElement("div");
    dot.className = "position-marker";
    this.marker = new Marker({ element: dot });
    const cursor = document.createElement("div");
    cursor.className = "profile-cursor";
    this.cursor = new Marker({ element: cursor });

    this.map.on("styleimagemissing", (e) => {
      const image = drawIcon(e.id);
      if (image && !this.map.hasImage(e.id)) this.map.addImage(e.id, image, { pixelRatio: 2 });
    });
    this.map.on("move", () => this.placeLiveLabels());
    this.map.on("resize", () => this.placeLiveLabels());
    // Every base style replaces all layers; put the tracks back on top.
    this.map.on("style.load", () => {
      this.addOverlays();
      this.applyVisibility();
      this.applyAirspaceVisibility();
      this.setSlopeOpacity(this.slopeOpacity);
      this.styleListener?.();
    });
  }

  /** Switches the base map. The offline style only covers the installed regions. */
  async setBaseStyle(base: BaseStyle, overview: RegionsOverview | null): Promise<void> {
    const request = ++this.styleRequest;
    if (overview) await freshContours(overview);
    const style = base === "online" ? ONLINE_STYLE : await offlineStyle(OFFLINE_STYLES[base], overview);
    if (request === this.styleRequest) this.map.setStyle(style, { diff: false });
  }

  /** Opacity (0 to 1) of the slope angle colours of the winter style. */
  setSlopeOpacity(opacity: number): void {
    this.slopeOpacity = opacity;
    if (this.map.getLayer(SLOPE)) this.map.setPaintProperty(SLOPE, "raster-opacity", opacity);
  }

  /** The airspaces and whether they are shown; both stay across style changes. */
  setAirspace(data: AirspaceCollection, visible: boolean): void {
    this.airspaceData = data;
    this.airspaceVisible = visible;
    (this.map.getSource(AIRSPACE_SOURCE) as GeoJSONSource | undefined)?.setData(data);
    this.applyAirspaceVisibility();
  }

  private applyAirspaceVisibility(): void {
    for (const id of AIRSPACE_LAYER_IDS) {
      if (this.map.getLayer(id)) this.map.setLayoutProperty(id, "visibility", this.airspaceVisible ? "visible" : "none");
    }
  }

  /** The airspaces lie above the base style and below everything of the app's own. */
  private addAirspaceLayers(): void {
    if (this.map.getSource(AIRSPACE_SOURCE)) return;
    this.map.addSource(AIRSPACE_SOURCE, { type: "geojson", data: this.airspaceData, attribution: AIRSPACE_ATTRIBUTION });
    // Labels need glyphs, which not every style has.
    const hasGlyphs = Boolean(this.map.getStyle().glyphs);
    for (const layer of airspaceLayers(AIRSPACE_SOURCE)) {
      if (layer.type === "symbol" && !hasGlyphs) continue;
      this.map.addLayer(layer);
    }
  }

  private addOverlays(): void {
    this.addAirspaceLayers();
    if (!this.map.getSource(AREA)) {
      this.map.addSource(AREA, { type: "geojson", data: areaData(this.area) });
      this.map.addLayer({ id: `${AREA}-fill`, type: "fill", source: AREA, paint: { "fill-color": "#0b63ce", "fill-opacity": 0.12 } });
      this.map.addLayer({
        id: `${AREA}-line`,
        type: "line",
        source: AREA,
        paint: { "line-color": "#0b63ce", "line-width": 2, "line-dasharray": [3, 2] },
      });
    }
    if (!this.map.getSource(TOURS)) this.addTourLayers();
    for (const [id, color] of OVERLAYS) {
      if (this.map.getSource(id)) continue;
      if (id === ROUTE) {
        this.addRouteLayers();
        continue;
      }

      this.map.addSource(id, { type: "geojson", data: multiLine(this.lines[id] ?? []) });
      this.map.addLayer({
        id,
        type: "line",
        source: id,
        layout: { "line-join": "round", "line-cap": "round" },
        paint: { "line-color": color, "line-width": 4, "line-opacity": 0.9 },
      });
    }
    if (!this.map.getSource(SEARCH_HITS)) {
      this.map.addSource(SEARCH_HITS, { type: "geojson", data: searchHitData(this.searchHits) });
      this.map.addLayer({
        id: SEARCH_HITS,
        type: "circle",
        source: SEARCH_HITS,
        paint: {
          "circle-radius": 6,
          "circle-color": "#b3261e",
          "circle-stroke-color": "#ffffff",
          "circle-stroke-width": 2,
        },
      });
    }
    if (!this.map.getSource(PREVIEW)) this.addPreviewLayers();
  }

  /** The preview above everything else. */
  private addPreviewLayers(): void {
    for (const media of ["photo", "voice", "text"] as const) {
      const id = previewImage(media);
      if (!this.map.hasImage(id)) this.map.addImage(id, previewMarkerImage(media), { pixelRatio: NOTE_PIN_SCALE });
    }
    this.map.addSource(PREVIEW, { type: "geojson", data: previewData(this.preview) });
    const layout = { "line-join": "round", "line-cap": "round" } as const;
    this.map.addLayer({
      id: `${PREVIEW}-casing`,
      type: "line",
      source: PREVIEW,
      filter: ["==", ["geometry-type"], "LineString"],
      layout,
      paint: { "line-color": "#ffffff", "line-width": 8 },
    });
    this.map.addLayer({
      id: PREVIEW,
      type: "line",
      source: PREVIEW,
      filter: ["==", ["geometry-type"], "LineString"],
      layout,
      paint: { "line-color": ["get", "color"], "line-width": 4.5 },
    });
    this.map.addLayer({
      id: `${PREVIEW}-ends`,
      type: "circle",
      source: PREVIEW,
      filter: ["has", "end"],
      paint: {
        "circle-radius": 5,
        "circle-color": "#ffffff",
        "circle-stroke-color": ["get", "color"],
        "circle-stroke-width": 4,
      },
    });
    this.map.addLayer({
      id: `${PREVIEW}-media`,
      type: "symbol",
      source: PREVIEW,
      filter: ["has", "image"],
      layout: { "icon-image": ["get", "image"], "icon-allow-overlap": true, "icon-ignore-placement": true },
    });
  }

  private tourWidth(part: "line" | "casing"): ExpressionSpecification {
    const factor = this.quietTours ? QUIET_TOURS.factor : 1;
    return ["case", ["get", "selected"], TOUR_WIDTHS.selected[part] * factor, TOUR_WIDTHS.other[part] * factor];
  }

  private tourOpacity(): number {
    return this.quietTours ? QUIET_TOURS.opacity : 1;
  }

  /** Draws the tours' lines thin and half transparent (3D replay) or as usual. Holds over a style change. */
  setQuietTours(quiet: boolean): void {
    this.quietTours = quiet;
    for (const [id, part] of [[TOUR_CASING, "casing"], [TOURS, "line"]] as const) {
      if (!this.map.getLayer(id)) continue;
      this.map.setPaintProperty(id, "line-width", this.tourWidth(part));
      this.map.setPaintProperty(id, "line-opacity", this.tourOpacity());
    }
  }

  /** The tours in their colours and, above them, the highlighted section. */
  private addTourLayers(): void {
    this.map.addSource(TOURS, { type: "geojson", data: tourData(this.tours) });
    // A white casing sets the tours apart from trails drawn in similar colours.
    // It is below the lines of all tours and covers none of them.
    this.map.addLayer({
      id: TOUR_CASING,
      type: "line",
      source: TOURS,
      layout: { "line-join": "round", "line-cap": "round" },
      paint: {
        "line-color": "#ffffff",
        "line-width": this.tourWidth("casing"),
        "line-opacity": this.tourOpacity(),
      },
    });
    this.map.addLayer({
      id: TOURS,
      type: "line",
      source: TOURS,
      layout: { "line-join": "round", "line-cap": "round" },
      paint: {
        "line-color": ["get", "color"],
        "line-width": this.tourWidth("line"),
        "line-opacity": this.tourOpacity(),
      },
    });
    this.map.addSource(HIGHLIGHT, { type: "geojson", data: highlightData(this.highlight) });
    this.map.addLayer({
      id: `${HIGHLIGHT}-line`,
      type: "line",
      source: HIGHLIGHT,
      filter: ["==", ["geometry-type"], "LineString"],
      layout: { "line-join": "round", "line-cap": "round" },
      paint: { "line-color": "#ffd43b", "line-width": 9, "line-opacity": 0.75 },
    });
    this.map.addLayer({
      id: `${HIGHLIGHT}-point`,
      type: "circle",
      source: HIGHLIGHT,
      filter: ["==", ["geometry-type"], "Point"],
      paint: { "circle-radius": 7, "circle-color": "#ffd43b", "circle-stroke-color": "#1c2420", "circle-stroke-width": 2 },
    });
    // A note pin stands above its place, its stem below the photo pins: a photo
    // at the same place stays visible and can be clicked.
    const images = {
      [NOTE_STEMS]: noteStemImage,
      [`${NOTE_PINS}-voice`]: () => notePinImage(["voice"]),
      [`${NOTE_PINS}-text`]: () => notePinImage(["text"]),
      [`${NOTE_PINS}-both`]: () => notePinImage(["voice", "text"]),
    };
    for (const [id, draw] of Object.entries(images)) {
      if (!this.map.hasImage(id)) this.map.addImage(id, draw(), { pixelRatio: NOTE_PIN_SCALE });
    }
    this.map.addSource(NOTE_PINS, { type: "geojson", data: notePinData(this.notePins) });
    this.map.addLayer({
      id: NOTE_STEMS,
      type: "symbol",
      source: NOTE_PINS,
      layout: { "icon-image": NOTE_STEMS, "icon-allow-overlap": true, "icon-ignore-placement": true },
    });
    this.map.addSource(PHOTO_PINS, {
      type: "geojson",
      data: photoPinData(this.photoPins),
      cluster: true,
      clusterRadius: 36,
      clusterMaxZoom: 18,
      clusterProperties: { count: ["+", ["get", "count"]] },
    });
    this.map.addLayer({
      id: PHOTO_PINS,
      type: "circle",
      source: PHOTO_PINS,
      paint: {
        "circle-radius": ["case", [">", ["get", "count"], 1], 12, 8],
        "circle-color": "#1c2420",
        "circle-stroke-color": "#ffffff",
        "circle-stroke-width": 2,
      },
    });
    // A style without fonts (the empty one at start) cannot draw text.
    if (this.map.getStyle()?.glyphs) {
      this.map.addLayer({
        id: `${PHOTO_PINS}-count`,
        type: "symbol",
        source: PHOTO_PINS,
        filter: [">", ["get", "count"], 1],
        layout: {
          "text-field": ["to-string", ["get", "count"]],
          "text-font": ["Noto Sans Bold"],
          "text-size": 12,
          "text-allow-overlap": true,
          "text-ignore-placement": true,
        },
        paint: { "text-color": "#ffffff" },
      });
    }
    this.map.addLayer({
      id: NOTE_PINS,
      type: "symbol",
      source: NOTE_PINS,
      layout: {
        "icon-image": ["concat", `${NOTE_PINS}-`, ["get", "icon"]],
        "icon-offset": [0, -NOTE_PIN_RISE],
        "icon-allow-overlap": true,
        "icon-ignore-placement": true,
      },
    });
  }

  /** The planned route: one line per leg in its colour, failed legs dashed. */
  private addRouteLayers(): void {
    this.map.addSource(ROUTE, { type: "geojson", data: routeData(this.routeLegs) });
    // A white casing sets the route apart from trails drawn in similar colours.
    this.map.addLayer({
      id: `${ROUTE}-casing`,
      type: "line",
      source: ROUTE,
      filter: ["!", ["get", "failed"]],
      layout: { "line-join": "round", "line-cap": "round" },
      paint: { "line-color": "#ffffff", "line-width": 8, "line-opacity": 0.95 },
    });
    this.map.addLayer({
      id: ROUTE,
      type: "line",
      source: ROUTE,
      filter: ["!", ["get", "failed"]],
      layout: { "line-join": "round", "line-cap": "round" },
      paint: { "line-color": ["get", "color"], "line-width": 4.5 },
    });
    this.map.addLayer({
      id: `${ROUTE}-failed`,
      type: "line",
      source: ROUTE,
      filter: ["get", "failed"],
      paint: { "line-color": ["get", "color"], "line-width": 3, "line-dasharray": [2, 2] },
    });
  }

  private setLine(id: string, line: Line): void {
    this.lines[id] = line;
    this.map.getSource<GeoJSONSource>(id)?.setData(multiLine(line));
  }

  showPosition(fix: Fix): void {
    this.marker.setLngLat([fix.lon, fix.lat]);
    // A preview is not taken out of sight.
    const follow = this.followPosition && this.preview === null;
    if (!this.markerShown) {
      this.marker.addTo(this.map);
      this.markerShown = true;
      if (follow) this.map.jumpTo({ center: [fix.lon, fix.lat], zoom: Math.max(this.map.getZoom(), 14) });
    } else if (follow) {
      // An animation redraws the map for its whole duration, every second while
      // recording. Small steps are not visible as jumps; only glide over large ones.
      const centre = this.map.project(this.map.getCenter());
      const target = this.map.project([fix.lon, fix.lat]);
      const pixels = Math.hypot(target.x - centre.x, target.y - centre.y);
      if (pixels < FOLLOW_GLIDE_PX) this.map.jumpTo({ center: [fix.lon, fix.lat] });
      else this.map.easeTo({ center: [fix.lon, fix.lat], duration: 500 });
    }
  }

  /** Replaces the live track, e.g. after a reload or when a recording ends. */
  setLiveLine(line: Line): void {
    this.setLine(
      LIVE,
      line.map((segment) => [...segment]),
    );
  }

  /** Adds newly recorded points to the live track. */
  appendLive(points: { segment: number; lon: number; lat: number }[]): void {
    if (points.length === 0) return;
    const line = this.lines[LIVE] ?? [];
    for (const p of points) {
      while (line.length <= p.segment) line.push([]);
      line[p.segment]!.push([p.lon, p.lat]);
    }
    this.setLine(LIVE, line);
  }

  liveLinePointCount(): number {
    return (this.lines[LIVE] ?? []).reduce((n, segment) => n + segment.length, 0);
  }

  /** Draws these tours, each in its colour; an empty list clears them. */
  setTours(tours: TourLine[]): void {
    this.tours = tours;
    this.map.getSource<GeoJSONSource>(TOURS)?.setData(tourData(tours));
  }

  /** Number of tours drawn; for the self-tests. */
  tourCount(): number {
    return this.tours.filter((tour) => tour.line.some((segment) => segment.length > 1)).length;
  }

  /** Marks a section of a tour on the map; `null` clears the mark. */
  highlightSection(line: [number, number][] | null): void {
    this.highlight = line;
    this.map.getSource<GeoJSONSource>(HIGHLIGHT)?.setData(highlightData(line));
  }

  /** Whether a section is marked; for the self-tests. */
  isSectionHighlighted(): boolean {
    return this.highlight !== null && this.highlight.length > 0;
  }

  /** Shows the photos of the selected tour as pins; an empty list clears them. */
  setPhotoPins(pins: PhotoPin[]): void {
    this.photoPins = pins;
    this.map.getSource<GeoJSONSource>(PHOTO_PINS)?.setData(photoPinData(pins));
  }

  /** Number of photo pins drawn, a group of pins counting once; for the self-tests. */
  photoPinCount(): number {
    if (!this.map.getLayer(PHOTO_PINS)) return 0;
    const keys = this.map
      .queryRenderedFeatures({ layers: [PHOTO_PINS] })
      .map((feature) => String(feature.properties.cluster_id ?? feature.properties.ids));
    return new Set(keys).size;
  }

  /**
   * Calls the handlers for clicks on photo pins and for the pointer on one.
   * Clicks count only while the pins are shown.
   */
  onPhotoPins(handlers: PhotoPinHandlers): void {
    let over: string | null = null;
    // Answers that arrive after the pointer moved on are dropped.
    let request = 0;
    this.map.on("click", (e) => {
      if (!this.trackShown() || this.areaListener !== null || this.notePinAt(e.point) !== null) return;
      const feature = this.photoPinAt(e.point);
      if (!feature) return;
      const at = this.map.project(feature.at);
      void this.photoIds(feature.properties).then((ids) => {
        if (ids.length === 1) handlers.open(ids[0]!);
        else if (ids.length > 1) handlers.hover(ids, { x: at.x, y: at.y });
      });
    });
    this.map.on("mousemove", (e) => {
      const feature = this.trackShown() ? this.photoPinAt(e.point) : null;
      const key = feature ? String(feature.properties.cluster_id ?? feature.properties.ids) : null;
      if (key !== null) this.map.getCanvas().style.cursor = "pointer";
      else if (over !== null && !this.picking) this.map.getCanvas().style.cursor = "";
      if (key === over) return;
      over = key;
      const current = ++request;
      if (!feature) {
        handlers.leave();
        return;
      }
      const at = this.map.project(feature.at);
      void this.photoIds(feature.properties).then((ids) => {
        if (current !== request) return;
        if (ids.length > 0) handlers.hover(ids, { x: at.x, y: at.y });
        else handlers.leave();
      });
    });
  }

  /** Shows the notes as pins with an icon; an empty list clears them. */
  setNotePins(points: NotePin[]): void {
    this.notePins = points;
    this.map.getSource<GeoJSONSource>(NOTE_PINS)?.setData(notePinData(points));
  }

  /** Number of note pins drawn; for the self-tests. */
  notePinCount(): number {
    if (!this.map.getLayer(NOTE_PINS)) return 0;
    return new Set(this.map.queryRenderedFeatures({ layers: [NOTE_PINS] }).map((f) => f.properties.id)).size;
  }

  /** Calls `open` for clicks on note pins, which count only while the pins are shown. */
  onNotePin(open: (id: string) => void): void {
    let over = false;
    this.map.on("click", (e) => {
      if (!this.trackShown() || this.areaListener !== null) return;
      const id = this.notePinAt(e.point);
      if (id !== null) open(id);
    });
    this.map.on("mousemove", (e) => {
      const now = this.trackShown() && this.notePinAt(e.point) !== null;
      if (now) this.map.getCanvas().style.cursor = "pointer";
      else if (over && !this.picking && !this.photoPinAt(e.point)) this.map.getCanvas().style.cursor = "";
      over = now;
    });
  }

  /** The note under the pointer. Next to a photo pin only a direct hit counts, so that both can be clicked. */
  private notePinAt(point: { x: number; y: number }): string | null {
    if (!this.map.getLayer(NOTE_PINS)) return null;
    const near = this.photoPinAt(point) ? 0 : PIN_TOLERANCE_PX;
    const box: [PointLike, PointLike] = [
      [point.x - near, point.y - near],
      [point.x + near, point.y + near],
    ];
    const id: unknown = this.map.queryRenderedFeatures(box, { layers: [NOTE_PINS] })[0]?.properties.id;
    return typeof id === "string" ? id : null;
  }

  private photoPinAt(point: { x: number; y: number }): { properties: Record<string, unknown>; at: [number, number] } | null {
    if (!this.map.getLayer(PHOTO_PINS)) return null;
    const box: [PointLike, PointLike] = [
      [point.x - PIN_TOLERANCE_PX, point.y - PIN_TOLERANCE_PX],
      [point.x + PIN_TOLERANCE_PX, point.y + PIN_TOLERANCE_PX],
    ];
    const feature = this.map.queryRenderedFeatures(box, { layers: [PHOTO_PINS] })[0];
    if (!feature || feature.geometry.type !== "Point") return null;
    const [lon, lat] = feature.geometry.coordinates as [number, number];
    return { properties: feature.properties, at: [lon, lat] };
  }

  /** The photo ids of a pin, or of all pins in a group. */
  private async photoIds(properties: Record<string, unknown>): Promise<string[]> {
    const split = (ids: unknown) => (typeof ids === "string" && ids !== "" ? ids.split(",") : []);
    const cluster = properties.cluster_id;
    if (typeof cluster !== "number") return split(properties.ids);
    const source = this.map.getSource<GeoJSONSource>(PHOTO_PINS);
    if (!source) return [];
    const leaves = await source.getClusterLeaves(cluster, Infinity, 0);
    return leaves.flatMap((leaf) => split(leaf.properties?.ids));
  }

  /** Moves the map to a place without changing the zoom, `offset` pixels from the middle. */
  showPlace(at: LatLon, offset: [number, number] = [0, 0]): void {
    this.map.easeTo({ center: [at.lon, at.lat], offset, duration: 400 });
  }

  /** Zooms to a track. */
  fitLine(line: Line): void {
    const points = line.flat();
    if (points.length === 0) return;
    const bounds = points.reduce((b, p) => b.extend(p), new LngLatBounds(points[0], points[0]));
    this.map.fitBounds(bounds, { padding: 60, maxZoom: 16, duration: 600 });
  }

  /** The colours of the route legs drawn on the map, failed ones included; for tests. */
  routeColors(): string[] {
    return this.routeLegs.filter((leg) => leg.line.length >= 2).map((leg) => leg.color);
  }

  /** Shows the planned route leg by leg; no legs clear it. */
  showRoute(legs: RouteLeg[], fit = false): void {
    this.routeLegs = legs;
    this.map.getSource<GeoJSONSource>(ROUTE)?.setData(routeData(legs));
    const points = legs.flatMap((leg) => leg.line.map((p): [number, number] => [p.lon, p.lat]));
    if (!fit || points.length === 0) return;
    const bounds = points.reduce((b, p) => b.extend(p), new LngLatBounds(points[0], points[0]));
    this.map.fitBounds(bounds, { padding: 60, maxZoom: 16, duration: 600 });
  }

  /** Replaces the numbered waypoint markers. They can be dragged; a click removes one. */
  /**
   * Shows the numbered waypoints; inner points in `stageEnds` end a stage.
   * Points can be dragged; a click opens a menu to end a stage there or to
   * remove the point.
   */
  setWaypoints(points: LatLon[], stageEnds: number[], handlers: WaypointHandlers, texts: WaypointMenuTexts): void {
    this.closeWaypointMenu();
    for (const marker of this.waypointMarkers) marker.remove();
    this.waypointMarkers = points.map((point, index) => {
      const element = document.createElement("div");
      element.className = stageEnds.includes(index) ? "waypoint-marker stage-end" : "waypoint-marker";
      element.textContent = String(index + 1);
      const marker = new Marker({ element, draggable: this.waypointsEditable })
        .setLngLat([point.lon, point.lat])
        .addTo(this.map);
      marker.on("dragend", () => {
        const { lng, lat } = marker.getLngLat();
        handlers.moved(index, { lat, lon: lng });
      });
      element.addEventListener("click", (e) => {
        // Not a click on the map: do not add a waypoint here.
        e.stopPropagation();
        if (!this.waypointsEditable) return;
        const inner = index > 0 && index < points.length - 1;
        this.openWaypointMenu(marker, inner, stageEnds.includes(index), {
          stage: () => handlers.stageToggled(index),
          remove: () => handlers.removed(index),
        }, texts);
      });
      return marker;
    });
  }

  /**
   * Shows these people as named dots (`data-live`) above the tours and the
   * route, also while a message is looked at; an empty list clears them. Who
   * stays keeps the dot, with its focus and its menu.
   */
  setLive(people: LivePerson[]): void {
    const before = this.liveDots;
    // The southern one of two lies on top, as its label is below it.
    const sorted = [...people].sort((a, b) => b.lat - a.lat);
    this.liveDots = new Map(sorted.map((person) => [person.id, before.get(person.id) ?? this.liveDot(person.id)]));
    for (const [id, { marker }] of before) if (!this.liveDots.has(id)) marker.remove();
    sorted.forEach((person, i) => {
      const at = this.liveDots.get(person.id)!;
      const label = `${person.name} · ${person.age}`;
      if (at.dot.getAttribute("aria-label") !== label) {
        at.letter.textContent = person.initial;
        at.name.textContent = person.name;
        at.age.textContent = ` · ${person.age}`;
        at.dot.setAttribute("aria-label", label);
        at.width = 0;
      }
      at.dot.classList.toggle("old", person.stale);
      at.dot.style.zIndex = String(i + 1);
      at.marker.setLngLat([person.lon, person.lat]);
      if (!before.has(person.id)) at.marker.addTo(this.map);
    });
    this.placeLiveLabels();
  }

  /** Calls `handler` for a click on the dot of a person. */
  onLive(handler: (id: string) => void): void {
    this.liveListener = handler;
  }

  /** The dot of a person and its label. */
  liveSign(id: string): { dot: HTMLElement; label: HTMLElement } | null {
    return this.liveDots.get(id) ?? null;
  }

  private liveDot(id: string): LiveDot {
    const dot = document.createElement("button");
    dot.type = "button";
    dot.className = "live-dot";
    dot.dataset.live = id;
    dot.setAttribute("aria-haspopup", "menu");
    dot.setAttribute("aria-expanded", "false");
    const letter = document.createElement("span");
    const label = document.createElement("span");
    label.className = "live-label";
    const name = document.createElement("b");
    const age = document.createElement("span");
    label.append(name, age);
    dot.append(letter, label);
    dot.addEventListener("click", (e) => {
      // Where a click chooses an area or a point to send, it does so here too.
      if (this.areaListener !== null || (this.picking && this.preview !== null)) return;
      // Not a click on the map: do not add a waypoint here.
      e.stopPropagation();
      this.liveListener?.(id);
    });
    return { marker: new Marker({ element: dot }), dot, letter, label, name, age, width: 0 };
  }

  /** Of two dots close together the northern one has its label above. */
  private placeLiveLabels(): void {
    const dots = [...this.liveDots.values()];
    if (dots.length === 0) return;
    const marks = dots.map((at) => {
      if (at.width === 0) at.width = at.label.offsetWidth;
      const { x, y } = this.map.project(at.marker.getLngLat());
      return { x, y, width: at.width };
    });
    labelsAbove(marks).forEach((above, i) => dots[i]!.dot.classList.toggle("above", above));
  }

  private openWaypointMenu(
    marker: Marker,
    inner: boolean,
    stageEnd: boolean,
    actions: { stage(): void; remove(): void },
    texts: WaypointMenuTexts,
  ): void {
    this.closeWaypointMenu();
    const menu = document.createElement("div");
    menu.className = "waypoint-menu";
    const button = (text: string, action: () => void, className = "") => {
      const b = document.createElement("button");
      b.textContent = text;
      b.className = className;
      b.addEventListener("click", (e) => {
        e.stopPropagation();
        this.closeWaypointMenu();
        action();
      });
      return b;
    };
    if (inner) {
      const stage = button(texts.stageEnd, actions.stage, "stage-toggle");
      stage.setAttribute("aria-pressed", String(stageEnd));
      menu.append(stage);
    }
    menu.append(button(texts.remove, actions.remove, "remove"));
    this.waypointMenu = new Popup({ closeButton: false, offset: 16, className: "waypoint-popup" })
      .setLngLat(marker.getLngLat())
      .setDOMContent(menu)
      .addTo(this.map);
  }

  private closeWaypointMenu(): void {
    this.waypointMenu?.remove();
    this.waypointMenu = null;
  }

  /** Calls `handler` with the position of every click on the map. */
  onClick(handler: (at: LatLon) => void): void {
    // While an area is being chosen, clicks belong to the area selection.
    this.map.on("click", (e) => {
      if (this.areaListener === null) handler({ lat: e.lngLat.lat, lon: e.lngLat.lng });
    });
  }

  /**
   * Calls `handler` for a click on empty map: not on a photo or note pin, a search hit or a
   * marker, not while waypoints are picked or an area is chosen. `point` is in pixels of the map.
   */
  onEmptyClick(handler: (at: LatLon, point: { x: number; y: number }) => void): void {
    this.map.on("click", (e) => {
      if (this.picking || this.areaListener !== null) return;
      if ((e.originalEvent.target as Element | null)?.closest(".maplibregl-marker")) return;
      if (this.trackShown() && (this.photoPinAt(e.point) || this.notePinAt(e.point) !== null)) return;
      if (this.searchShown() && this.searchHitAt(e.point) !== null) return;
      handler({ lat: e.lngLat.lat, lon: e.lngLat.lng }, { x: e.point.x, y: e.point.y });
    });
  }

  /**
   * Calls `handler` for a click with the right button, anywhere on the map:
   * not after a drag, which turns the map, and not while clicks or the map
   * mean something else (waypoints or a point are picked, an area is chosen,
   * a message is looked at). `point` is in pixels of the window.
   */
  onContextMenu(handler: (at: LatLon, point: { x: number; y: number }) => void): void {
    let from: { x: number; y: number } | null = null;
    let dragged = false;
    this.map.getContainer().addEventListener(
      "mousedown",
      (e) => {
        from = e.button === 2 ? { x: e.clientX, y: e.clientY } : null;
        dragged = false;
      },
      true,
    );
    window.addEventListener(
      "mousemove",
      (e) => {
        if (from && Math.hypot(e.clientX - from.x, e.clientY - from.y) >= CLICK_TOLERANCE_PX) dragged = true;
      },
      true,
    );
    // MapLibre tells it when the button is released, whenever the system does.
    this.map.on("contextmenu", (e) => {
      from = null;
      if (dragged || this.picking || this.areaListener !== null || this.preview !== null) return;
      handler({ lat: e.lngLat.lat, lon: e.lngLat.lng }, { x: e.originalEvent.clientX, y: e.originalEvent.clientY });
    });
  }

  /** Calls `handler` each time a new base style has been loaded. */
  onStyleChange(handler: () => void): void {
    this.styleListener = handler;
  }

  /** Cross-hair cursor while clicks set waypoints. */
  setPicking(picking: boolean): void {
    this.picking = picking;
    this.map.getCanvas().style.cursor = picking ? "crosshair" : "";
  }

  /** Shows these search hits as dots on the map. */
  showSearchHits(points: LatLon[]): void {
    this.searchHits = points;
    this.map.getSource<GeoJSONSource>(SEARCH_HITS)?.setData(searchHitData(points));
  }

  /** The dots on the map; for the self-tests. */
  searchHitPositions(): LatLon[] {
    return this.searchHits;
  }

  /** Calls `handler` with the index of a clicked dot, unless clicks mean something else. */
  onSearchHitClick(handler: (index: number) => void): void {
    const clicksAreFree = () => !this.picking && this.areaListener === null;
    this.map.on("click", (e) => {
      if (!clicksAreFree()) return;
      const index = this.searchHitAt(e.point);
      if (index !== null) handler(index);
    });
    this.map.on("mousemove", (e) => {
      // The hits are shown only in "plan"; elsewhere the cursor belongs to that section.
      if (clicksAreFree() && this.searchShown()) {
        this.map.getCanvas().style.cursor = this.searchHitAt(e.point) === null ? "" : "pointer";
      }
    });
  }

  private searchHitAt(point: { x: number; y: number }): number | null {
    if (this.searchHits.length === 0 || !this.map.getLayer(SEARCH_HITS)) return null;
    const box: [PointLike, PointLike] = [
      [point.x - SEARCH_HIT_TOLERANCE_PX, point.y - SEARCH_HIT_TOLERANCE_PX],
      [point.x + SEARCH_HIT_TOLERANCE_PX, point.y + SEARCH_HIT_TOLERANCE_PX],
    ];
    const index: unknown = this.map.queryRenderedFeatures(box, { layers: [SEARCH_HITS] })[0]?.properties.index;
    return typeof index === "number" ? index : null;
  }

  /** Calls `handler` when the map starts moving for any reason but the search itself. */
  onOtherMove(handler: () => void): void {
    this.map.on("movestart", (e) => {
      if (!(e as { searchMove?: boolean }).searchMove) handler();
    });
  }

  /** Moves the map so that all points are in view and returns where it is heading. */
  fitSearchHits(points: LatLon[]): MapCamera | null {
    const [first] = points;
    if (!first) return null;
    let target: MapCamera;
    if (points.length === 1) {
      target = { center: [first.lon, first.lat], zoom: Math.max(this.map.getZoom(), 15) };
    } else {
      const start: [number, number] = [first.lon, first.lat];
      const bounds = points.reduce((b, p) => b.extend([p.lon, p.lat]), new LngLatBounds(start, start));
      const camera = this.map.cameraForBounds(bounds, { padding: 60, maxZoom: 15 });
      if (!camera?.center || camera.zoom === undefined) return null;
      const { lng, lat } = LngLat.convert(camera.center);
      target = { center: [lng, lat], zoom: camera.zoom };
    }
    this.moveTo(target);
    return target;
  }

  /** Where the map looks now. */
  camera(): MapCamera {
    const { lng, lat } = this.map.getCenter();
    return { center: [lng, lat], zoom: this.map.getZoom() };
  }

  moveTo(camera: MapCamera): void {
    this.map.easeTo({ ...camera, duration: 600 }, { searchMove: true });
  }

  /** Marks the chosen search result; `null` takes the mark away. */
  showSearchPin(at: LatLon | null): void {
    this.searchPinAt = at;
    if (at) this.searchPin.setLngLat([at.lon, at.lat]);
    if (at && this.searchShown()) this.searchPin.addTo(this.map);
    else this.searchPin.remove();
  }

  /** Shows or hides the search hits and pin, which belong to the "plan" section. */
  setSearchVisible(visible: boolean): void {
    this.visible.search = visible;
    this.applyVisibility();
    this.showSearchPin(this.searchPinAt);
  }

  /** Shows or hides the tours and what belongs to them, which live in the "tours" section. */
  setTrackVisible(visible: boolean): void {
    this.visible.track = visible;
    this.applyVisibility();
  }

  /** Whether the planned route may be seen, as it is except during a preview; for the self-tests. */
  isRouteVisible(): boolean {
    return this.map.getLayoutProperty(ROUTE, "visibility") !== "none";
  }

  /** Whether a section-owned layer is shown; for the self-tests. */
  isLayerVisible(id: "search" | "track"): boolean {
    const layer = id === "search" ? SEARCH_HITS : TOURS;
    return this.visible[id] && this.map.getLayoutProperty(layer, "visibility") !== "none";
  }

  private trackShown(): boolean {
    return this.visible.track && this.preview === null;
  }

  private searchShown(): boolean {
    return this.visible.search && this.preview === null;
  }

  private applyVisibility(): void {
    const previewing = this.preview !== null;
    for (const [layer, on] of [
      [SEARCH_HITS, this.searchShown()],
      ...TOUR_LAYERS.map((id) => [id, this.trackShown()] as const),
      ...ROUTE_LAYERS.map((id) => [id, !previewing] as const),
      ...PREVIEW_LAYERS.map((id) => [id, previewing] as const),
    ] as const) {
      if (this.map.getLayer(layer)) this.map.setLayoutProperty(layer, "visibility", on ? "visible" : "none");
    }
  }

  /**
   * Shows what a message carries: its lines in `color` and its places, with
   * `fit` in full. The tours, the planned route and the search hits stay
   * loaded but are hidden until `clearPreview`; following the position waits.
   * Stays across style changes; another call replaces what is shown.
   */
  showPreview(lines: Line, points: PreviewPoint[], fit = true, color = SELECTED_TOUR_COLOR): void {
    if (this.preview === null) {
      this.beforePreview = {
        center: this.map.getCenter(),
        zoom: this.map.getZoom(),
        bearing: this.map.getBearing(),
        pitch: this.map.getPitch(),
      };
    }
    this.drawPreview({ lines, points, color });
    const all = [...lines.flat(), ...points.map((p): [number, number] => [p.lon, p.lat])];
    const [first] = all;
    if (!fit || first === undefined) return;
    if (all.length === 1) {
      this.jumpToPlace({ lon: first[0], lat: first[1] });
      return;
    }
    const bounds = all.reduce((b, p) => b.extend(p), new LngLatBounds(first, first));
    // No glide: the map was not in sight before.
    this.map.fitBounds(bounds, { padding: 60, maxZoom: 16, animate: false }, { searchMove: true });
  }

  /** Shows a place in the middle, close enough to see the ways around it. No glide: the map was not in sight before. */
  jumpToPlace(at: LatLon): void {
    this.map.jumpTo({ center: [at.lon, at.lat], zoom: Math.max(this.map.getZoom(), 15) }, { searchMove: true });
  }

  /** Ends the preview: everything is shown as before it, and the map looks where it looked. */
  clearPreview(): void {
    if (this.preview === null) return;
    this.drawPreview(null);
    if (this.beforePreview) this.map.jumpTo(this.beforePreview, { searchMove: true });
    this.beforePreview = null;
  }

  private drawPreview(preview: Preview | null): void {
    this.preview = preview;
    this.map.getSource<GeoJSONSource>(PREVIEW)?.setData(previewData(preview));
    for (const pin of this.previewPins) pin.remove();
    this.previewPins = (preview?.points ?? [])
      .filter((point) => point.media === undefined)
      .map((point) => new Marker({ color: PREVIEW_PIN_COLOR }).setLngLat([point.lon, point.lat]).addTo(this.map));
    // The waypoints and the mark of the elevation profile, see style.css.
    this.map.getContainer().classList.toggle("previewing", preview !== null);
    if (preview !== null) this.closeWaypointMenu();
    this.applyVisibility();
    this.showSearchPin(this.searchPinAt);
  }

  /** What the preview shows; `null` without one. For the self-tests. */
  previewShown(): { linePoints: number; places: number } | null {
    if (this.preview === null) return null;
    return { linePoints: this.preview.lines.flat().length, places: this.preview.points.length };
  }

  /** Lets the waypoints be dragged and opened, or locks them where they are. */
  setWaypointsEditable(editable: boolean): void {
    this.waypointsEditable = editable;
    for (const marker of this.waypointMarkers) marker.setDraggable(editable);
    if (!editable) this.closeWaypointMenu();
  }

  /** Whether each waypoint marker can be dragged; for the self-tests. */
  waypointsDraggable(): boolean[] {
    return this.waypointMarkers.map((marker) => marker.isDraggable());
  }

  /** Where the waypoint markers are, in order; for the self-tests. */
  waypointPositions(): LatLon[] {
    return this.waypointMarkers.map((marker) => {
      const { lat, lng } = marker.getLngLat();
      return { lat, lon: lng };
    });
  }

  /** Where the search pin is, if it is shown; for the self-tests. */
  searchPinPosition(): LatLon | null {
    if (!this.searchPin.getElement().isConnected) return null;
    const { lat, lng } = this.searchPin.getLngLat();
    return { lat, lon: lng };
  }

  /** The middle of what the map shows. */
  centre(): LatLon {
    const { lat, lng } = this.map.getCenter();
    return { lat, lon: lng };
  }

  /** Half the diagonal of what the map shows, in metres. */
  searchRadiusM(): number {
    return this.map.getCenter().distanceTo(this.map.getBounds().getNorthEast());
  }

  /** Moves the map to a search result, close enough to see the streets around it. */
  flyToResult(at: LatLon): void {
    this.moveTo({ center: [at.lon, at.lat], zoom: Math.max(this.map.getZoom(), 15) });
  }

  /**
   * Takes over a new size of the map in the page at once, so that what follows
   * (e.g. `fitLine`) counts on it. Middle and zoom stay, and it is no move for
   * `onOtherMove`.
   */
  resize(): void {
    this.takeSize({ searchMove: true });
  }

  private takeSize(eventData?: { searchMove: boolean }): void {
    const size = this.pageSize();
    if (size === this.size) return;
    this.size = size;
    this.map.resize(eventData);
    // The canvas is empty until it is drawn again.
    this.map.redraw();
    // WebKitGTK may not show that first picture: without another one the map stays blank.
    requestAnimationFrame(() => this.map.triggerRepaint());
  }

  private pageSize(): string {
    const { clientWidth, clientHeight } = this.map.getContainer();
    return `${clientWidth}x${clientHeight}`;
  }

  /** Marks the place the pointer is at in the elevation profile; `null` hides the mark. */
  showProfileCursor(at: LatLon | null): void {
    if (at) this.cursor.setLngLat([at.lon, at.lat]).addTo(this.map);
    else this.cursor.remove();
  }

  /**
   * Lets the user choose a rectangle on the map: a click sets one corner, the
   * rectangle follows the pointer, a second click sets the opposite corner.
   * Dragging keeps moving the map. A finished rectangle is moved by dragging
   * inside it and resized at its corner and edge handles. `onChange` hears of
   * every finished change, always with west < east and south < north.
   */
  startAreaSelection(onChange: (area: Bbox | null) => void): void {
    this.stopAreaSelection();
    this.areaListener = onChange;
    this.map.getCanvas().style.cursor = "crosshair";
    this.map.on("click", this.onAreaClick);
    this.map.on("mousemove", this.onAreaMove);
    this.map.on("mousedown", `${AREA}-fill`, this.onAreaGrab);
    this.map.on("mouseenter", `${AREA}-fill`, this.onAreaEnter);
    this.map.on("mouseleave", `${AREA}-fill`, this.onAreaLeave);
  }

  /** Ends the area selection and removes the rectangle. */
  stopAreaSelection(): void {
    this.map.off("click", this.onAreaClick);
    this.map.off("mousemove", this.onAreaMove);
    this.map.off("mousedown", `${AREA}-fill`, this.onAreaGrab);
    this.map.off("mouseenter", `${AREA}-fill`, this.onAreaEnter);
    this.map.off("mouseleave", `${AREA}-fill`, this.onAreaLeave);
    this.drawStart = null;
    this.grab = null;
    this.areaListener = null;
    this.setAreaShape(null);
    this.map.dragPan.enable();
    this.map.getCanvas().style.cursor = "";
  }

  /** Sets the chosen area as if the user had drawn it. */
  setArea(area: Bbox): void {
    this.drawStart = null;
    this.finishArea(normalize(area));
  }

  /** The rectangle as it is drawn now, finished or not. */
  currentArea(): Bbox | null {
    return this.area;
  }

  /** Whether the first corner of a new rectangle is set and the second is awaited. */
  isDrawingArea(): boolean {
    return this.drawStart !== null;
  }

  private readonly onAreaClick = (e: MapMouseEvent): void => {
    const at: [number, number] = [e.lngLat.lng, e.lngLat.lat];
    if (this.drawStart) {
      const area = normalize([...this.drawStart, ...at]);
      this.drawStart = null;
      // Two clicks on the same spot give no area; start over.
      if (area[0] === area[2] || area[1] === area[3]) {
        this.setAreaShape(null);
        this.areaListener?.(null);
      } else this.finishArea(area);
    } else if (!this.area) {
      this.drawStart = at;
      this.setAreaShape(normalize([...at, ...at]));
      this.areaListener?.(null);
    }
  };

  private readonly onAreaMove = (e: MapMouseEvent): void => {
    if (this.drawStart) {
      this.setAreaShape(normalize([...this.drawStart, e.lngLat.lng, e.lngLat.lat]));
    } else if (this.grab && this.area) {
      const dx = e.lngLat.lng - this.grab.at[0];
      const dy = e.lngLat.lat - this.grab.at[1];
      const [w, s, east, n] = this.grab.area;
      this.setAreaShape([w + dx, s + dy, east + dx, n + dy]);
      this.placeAreaHandles();
    }
  };

  /** Pressing inside a finished rectangle drags the rectangle instead of the map. */
  private readonly onAreaGrab = (e: MapMouseEvent): void => {
    if (this.drawStart || !this.area) return;
    e.preventDefault();
    this.grab = { at: [e.lngLat.lng, e.lngLat.lat], area: this.area };
    this.map.getCanvas().style.cursor = "grabbing";
    window.addEventListener(
      "mouseup",
      () => {
        this.grab = null;
        this.map.getCanvas().style.cursor = "move";
        if (this.area) this.areaListener?.(this.area);
      },
      { once: true },
    );
  };

  private readonly onAreaEnter = (): void => {
    if (!this.drawStart && this.area && !this.grab) this.map.getCanvas().style.cursor = "move";
  };

  private readonly onAreaLeave = (): void => {
    if (!this.grab) this.map.getCanvas().style.cursor = this.area ? "" : "crosshair";
  };

  private finishArea(area: Bbox): void {
    this.setAreaShape(area);
    this.map.getCanvas().style.cursor = "";
    this.placeAreaHandles();
    this.areaListener?.(area);
  }

  private setAreaShape(area: Bbox | null): void {
    this.area = area;
    this.map.getSource<GeoJSONSource>(AREA)?.setData(areaData(area));
    if (!area) {
      for (const handle of this.areaHandles) handle.remove();
      this.areaHandles = [];
    }
  }

  /** Puts a handle on every corner and edge of the area; dragging one moves its edges. */
  private placeAreaHandles(dragged: Marker | null = null): void {
    const area = this.area;
    if (!area) return;
    const [w, s, e, n] = area;
    const position = ([x, y]: (typeof AREA_HANDLES)[number]): [number, number] => [
      x === "w" ? w : x === "e" ? e : (w + e) / 2,
      y === "s" ? s : y === "n" ? n : (s + n) / 2,
    ];
    if (this.areaHandles.length === 0) {
      this.areaHandles = AREA_HANDLES.map((edges) => {
        const element = document.createElement("div");
        element.className = "area-handle";
        const marker = new Marker({ element, draggable: true }).setLngLat(position(edges)).addTo(this.map);
        const moved = () => {
          const current = this.area;
          if (!current) return;
          const { lng, lat } = marker.getLngLat();
          const next: Bbox = [...current];
          if (edges[0] === "w") next[0] = lng;
          if (edges[0] === "e") next[2] = lng;
          if (edges[1] === "s") next[1] = lat;
          if (edges[1] === "n") next[3] = lat;
          this.setAreaShape(normalize(next));
        };
        marker.on("drag", () => {
          moved();
          this.placeAreaHandles(marker);
        });
        marker.on("dragend", () => {
          moved();
          this.placeAreaHandles();
          if (this.area) this.areaListener?.(this.area);
        });
        return marker;
      });
    } else {
      this.areaHandles.forEach((marker, i) => {
        const edges = AREA_HANDLES[i];
        if (marker !== dragged && edges) marker.setLngLat(position(edges));
      });
    }
  }

  /** Zooms to a box given as west, south, east, north. */
  showBounds([west, south, east, north]: [number, number, number, number]): void {
    this.map.fitBounds([west, south, east, north], { padding: 40, duration: 600 });
  }
}
