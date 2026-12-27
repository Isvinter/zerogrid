/**
 * The maps in a photo book: a map of its own beside the page draws the way in
 * print resolution, then it goes. It uses the installed regions only.
 */
import { LngLatBounds, Map as MapLibreMap, type StyleSpecification } from "maplibre-gl";
import { api, books, isCommandError, type Bbox, type Line, type RegionsOverview } from "./api";
import { holds, shiftInto } from "./books-logic";
import { drawIcon, offlineStyle } from "./map";

/** The width of the map in pixels of the page; its height follows from the place in the book. */
const WIDTH = 1000;
/** Pixels of the picture for each: 300 dpi and more on a page. */
const SHARPNESS = 3;
/** The part of the width and height that stays free around the way. */
const MARGIN = 0.08;
/** A short way is not drawn larger than this: the regions hold no more detail. */
const MAX_ZOOM = 16;
const TIMEOUT_MS = 30_000;
const QUALITY = 0.9;
/** The way as the book draws it without a map (`tourenbuch.typ`), and white around it. */
const WAY = "#1f4aa8";
const WHITE = "#ffffff";

export interface BookMap {
  jpeg: Uint8Array;
  /** Whose data the map shows. */
  credit: string;
}

/** The style with the way on top: the goal is a ring, and the start a dot that fits into it. */
function withWay(style: StyleSpecification, line: Line): StyleSpecification {
  const points = line.flat();
  const end = (at: [number, number] | undefined, start: boolean) => ({
    type: "Feature" as const,
    properties: { start },
    geometry: { type: "Point" as const, coordinates: at ?? [] },
  });
  const source = "book-way";
  const layout = { "line-join": "round", "line-cap": "round" } as const;
  return {
    ...style,
    sources: {
      ...style.sources,
      [source]: {
        type: "geojson",
        // Every point of the way counts in print.
        tolerance: 0,
        data: {
          type: "FeatureCollection",
          features: [
            {
              type: "Feature",
              properties: {},
              geometry: { type: "MultiLineString", coordinates: line.filter((section) => section.length > 1) },
            },
            end(points.at(-1), false),
            end(points[0], true),
          ],
        },
      },
    },
    layers: [
      ...style.layers,
      { id: "book-way-casing", type: "line", source, layout, paint: { "line-color": WHITE, "line-width": 7.5 } },
      { id: "book-way", type: "line", source, layout, paint: { "line-color": WAY, "line-width": 4 } },
      {
        id: "book-way-goal",
        type: "circle",
        source,
        filter: ["==", ["get", "start"], false],
        paint: { "circle-radius": 9, "circle-color": WHITE, "circle-stroke-color": WAY, "circle-stroke-width": 3.5 },
      },
      {
        id: "book-way-start",
        type: "circle",
        source,
        filter: ["==", ["get", "start"], true],
        paint: { "circle-radius": 5.5, "circle-color": WAY, "circle-stroke-color": WHITE, "circle-stroke-width": 1.75 },
      },
    ],
  };
}

/** Resolves when all of the map is drawn; what fails on the way fails the picture. */
function drawn(map: MapLibreMap, signal: AbortSignal): Promise<void> {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error("the map took too long")), TIMEOUT_MS);
    const end = (then: () => void) => () => {
      clearTimeout(timer);
      then();
    };
    signal.addEventListener("abort", end(() => reject(new Error("no longer wanted"))), { once: true });
    // Without a word about which tile: that would name the place.
    map.on("error", end(() => reject(new Error("a part of the map is missing"))));
    map.once("idle", end(resolve));
  });
}

/**
 * Draws the way on the own map, in the shape of `place`; `null` if no
 * installed region holds all of it.
 */
export async function drawBookMap(
  line: Line,
  overview: RegionsOverview,
  place: { width: number; height: number },
  signal: AbortSignal,
): Promise<BookMap | null> {
  const installed = overview.regions.filter((region) => region.installed_version !== null && region.enabled);
  const region = installed.map(({ bbox }) => bbox).find((bbox) => holds([bbox], line));
  if (region === undefined) return null;
  const style = withWay(await offlineStyle("topo-summer.json", overview), line);
  signal.throwIfAborted();
  const height = Math.round((WIDTH * place.height) / place.width);
  const points = new LngLatBounds();
  for (const point of line.flat()) points.extend(point);
  const container = document.createElement("div");
  container.className = "book-map";
  container.setAttribute("aria-hidden", "true");
  container.style.width = `${WIDTH}px`;
  container.style.height = `${height}px`;
  document.body.append(container);
  try {
    const [x, y] = [WIDTH * MARGIN, height * MARGIN];
    const map = new MapLibreMap({
      container,
      style,
      bounds: points,
      fitBoundsOptions: { padding: { left: x, right: x, top: y, bottom: y }, maxZoom: MAX_ZOOM },
      pixelRatio: SHARPNESS,
      fadeDuration: 0,
      interactive: false,
      // The book itself names the source on the map.
      attributionControl: false,
      trackResize: false,
      // Else the picture is gone before it can be read.
      canvasContextAttributes: { preserveDrawingBuffer: true },
    });
    try {
      moveInto(map, points, region);
      return { jpeg: await pictureOf(map, signal), credit: overview.attribution.join(" · ") };
    } finally {
      // Gives back its WebGL context too.
      map.remove();
    }
  } finally {
    container.remove();
  }
}

/** Moves the map off the edge of the region, as far as the way allows. */
function moveInto(map: MapLibreMap, way: LngLatBounds, [west, south, east, north]: Bbox): void {
  const [frame, { lng, lat }] = [map.getBounds(), map.getCenter()];
  map.setCenter([
    lng + shiftInto([way.getWest(), way.getEast()], [frame.getWest(), frame.getEast()], [west, east], MARGIN),
    lat + shiftInto([way.getSouth(), way.getNorth()], [frame.getSouth(), frame.getNorth()], [south, north], MARGIN),
  ]);
}

async function pictureOf(map: MapLibreMap, signal: AbortSignal): Promise<Uint8Array> {
  map.on("styleimagemissing", (e) => {
    const image = drawIcon(e.id);
    if (image && !map.hasImage(e.id)) map.addImage(e.id, image, { pixelRatio: 2 });
  });
  await drawn(map, signal);
  const jpeg = await new Promise<Blob | null>((resolve) => map.getCanvas().toBlob(resolve, "image/jpeg", QUALITY));
  if (jpeg === null) throw new Error("the map gave no picture");
  return new Uint8Array(await jpeg.arrayBuffer());
}

export interface BookMapsHost {
  regions(): Promise<RegionsOverview>;
  /** A page of the book shows a map now. */
  drawn(book: string): void;
}

/** Draws the maps books still lack, one after the other. */
export class BookMaps {
  private readonly jobs = new Map<string, Promise<void>>();
  private last: Promise<void> = Promise.resolve();
  private stopper = new AbortController();

  constructor(private readonly host: BookMapsHost) {}

  /** One that fails keeps its line and is tried again the next time. */
  draw(book: string): void {
    if (this.jobs.has(book)) return;
    const { signal } = this.stopper;
    const job = this.last
      .then(() => this.drawAll(book, signal))
      // It cannot be read, or not any more.
      .catch(() => undefined)
      .finally(() => {
        if (this.jobs.get(book) === job) this.jobs.delete(book);
      });
    this.jobs.set(book, job);
    this.last = job;
  }

  /** Resolves when no map of the book is being drawn. */
  ready(book: string): Promise<void> {
    return this.jobs.get(book) ?? Promise.resolve();
  }

  /** The account changes: nothing more is drawn for the last one. */
  stop(): void {
    this.stopper.abort();
    this.stopper = new AbortController();
    this.jobs.clear();
  }

  private async drawAll(book: string, signal: AbortSignal): Promise<void> {
    if (signal.aborted) return;
    const { maps, map_place } = await books.open(book);
    for (const { route, line } of maps) {
      try {
        const map = await drawBookMap(line, await this.host.regions(), map_place, signal);
        if (signal.aborted) return;
        await books.setMap(book, route, map);
        if (map !== null) this.host.drawn(book);
      } catch (e) {
        const code = isCommandError(e) ? e.code : null;
        // Deleted meanwhile, or its account is closed.
        if (signal.aborted || code === "not_found" || code === "not_signed_in") return;
        api.log("info", `map of a book: ${code ?? (e instanceof Error ? e.message : "failed")}`);
      }
    }
  }
}
