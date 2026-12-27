/**
 * The maps in a photo book: a map of its own beside the page draws the way in
 * print resolution, then it goes. It uses the installed regions only.
 */
import { LngLatBounds, Map as MapLibreMap, type StyleSpecification } from "maplibre-gl";
import type { Bbox, Line, RegionsOverview } from "./api";
import type { BookMap } from "./book-work";
import { belowNames, bestRegion, holds, shiftInto } from "./books-logic";
import { drawIcon, freshContours, offlineStyle } from "./map";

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

/** The style with the way below its names, which stay readable, and the ends on top: the goal is a ring, and the start a dot that fits into it. */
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
      ...belowNames(style.layers, [
        { id: "book-way-casing", type: "line", source, layout, paint: { "line-color": WHITE, "line-width": 7.5 } },
        { id: "book-way", type: "line", source, layout, paint: { "line-color": WAY, "line-width": 4 } },
      ]),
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
async function drawn(map: MapLibreMap, signal: AbortSignal): Promise<void> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let abort = () => {};
  try {
    await new Promise<void>((resolve, reject) => {
      timer = setTimeout(() => reject(new Error("the map took too long")), TIMEOUT_MS);
      abort = () => reject(new Error("no longer wanted"));
      signal.addEventListener("abort", abort);
      // Without a word about which tile: that would name the place.
      map.on("error", () => reject(new Error("a part of the map is missing")));
      map.once("idle", () => resolve());
    });
  } finally {
    clearTimeout(timer);
    // The signal outlives the map and would keep it in memory.
    signal.removeEventListener("abort", abort);
  }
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
  const regions = overview.regions.filter((region) => region.installed_version !== null && region.enabled).map(({ bbox }) => bbox);
  if (!holds(regions, line)) return null;
  await freshContours(overview);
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
      moveInto(map, points, line, regions);
      return { jpeg: await pictureOf(map, signal), credit: overview.attribution.join(" · ") };
    } finally {
      // Gives back its WebGL context too.
      map.remove();
    }
  } finally {
    container.remove();
  }
}

/** Moves the map off the edge of its region, as far as the way allows. */
function moveInto(map: MapLibreMap, way: LngLatBounds, line: Line, regions: Bbox[]): void {
  const [bounds, { lng, lat }] = [map.getBounds(), map.getCenter()];
  const frame: Bbox = [bounds.getWest(), bounds.getSouth(), bounds.getEast(), bounds.getNorth()];
  const region = bestRegion(regions, line, frame);
  if (region === null) return;
  map.setCenter([
    lng + shiftInto([way.getWest(), way.getEast()], [frame[0], frame[2]], [region[0], region[2]], MARGIN),
    lat + shiftInto([way.getSouth(), way.getNorth()], [frame[1], frame[3]], [region[1], region[3]], MARGIN),
  ]);
}

async function pictureOf(map: MapLibreMap, signal: AbortSignal): Promise<Uint8Array> {
  // Not the event "styleimagemissing": it comes after the tile went on without the sign, and the
  // picture may be taken before the tile is made again.
  map.setMissingStyleImageResolver(async (id) => {
    const image = drawIcon(id);
    if (image && !map.hasImage(id)) map.addImage(id, image, { pixelRatio: 2 });
  });
  await drawn(map, signal);
  const jpeg = await new Promise<Blob | null>((resolve) => map.getCanvas().toBlob(resolve, "image/jpeg", QUALITY));
  if (jpeg === null) throw new Error("the map gave no picture");
  return new Uint8Array(await jpeg.arrayBuffer());
}
