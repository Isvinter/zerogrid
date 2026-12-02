/** How the airspaces are drawn on the map: colours and layers. Rendering only. */
import type { ExpressionSpecification, FilterSpecification, LayerSpecification } from "maplibre-gl";

export type AirspaceCategory =
  | "ctr"
  | "controlled"
  | "classE"
  | "restricted"
  | "danger"
  | "prohibited"
  | "tmz"
  | "rmz"
  | "gliderSector"
  | "reserved"
  | "other";

/** The categories Base shows; `other` never appears on the map, in the legend or in the popup. */
export const SHOWN_CATEGORIES: Exclude<AirspaceCategory, "other">[] = [
  "ctr",
  "controlled",
  "classE",
  "restricted",
  "danger",
  "prohibited",
  "tmz",
  "rmz",
  "gliderSector",
  "reserved",
];

/** The GeoJSON source of the airspaces. */
export const AIRSPACE_SOURCE = "airspace";
export const AIRSPACE_ATTRIBUTION = "Lufträume © openAIP (CC BY-NC 4.0)";

// Colours by category, as in Sky (light map), after the usual chart conventions: red for
// restricted and control zones, blue for controlled airspace, orange for danger areas,
// green for areas reserved for gliding and paragliding.
export const AIRSPACE_COLORS: Record<AirspaceCategory, string> = {
  ctr: "#d4145a",
  controlled: "#1f4fbf",
  classE: "#5a7fc0",
  restricted: "#c01818",
  danger: "#d46a00",
  prohibited: "#7a0000",
  tmz: "#6a3fa0",
  rmz: "#2e7f8b",
  gliderSector: "#a68400",
  reserved: "#1d8a3a",
  other: "#808080",
};

/** These are filled lightly; all others only get a band along the inside of the border. */
export const FILLED: AirspaceCategory[] = ["ctr", "restricted", "danger", "prohibited"];
/** Drawn with a dashed border: zones with rules (transponder, radio) and class E. */
export const DASHED: AirspaceCategory[] = ["tmz", "rmz", "classE"];
const SOLID: AirspaceCategory[] = [...FILLED, "controlled", "gliderSector", "reserved"];

const color: ExpressionSpecification = [
  "match",
  ["get", "category"],
  ...Object.entries(AIRSPACE_COLORS).flat(),
  AIRSPACE_COLORS.other,
] as unknown as ExpressionSpecification;

/** The airspaces a layer draws; `other` is never among them. */
function filter(categories: AirspaceCategory[] | null): FilterSpecification {
  const shown = categories ?? SHOWN_CATEGORIES;
  return ["in", ["get", "category"], ["literal", shown.filter((c) => c !== "other")]];
}

/** The ids of the airspace layers; they are shown or hidden together. */
export const AIRSPACE_LAYER_IDS = [
  "airspace-fill",
  "airspace-band",
  "airspace-line",
  "airspace-line-dashed",
  "airspace-label",
];

/** The airspace layers, in drawing order, reading from the GeoJSON source `source`. */
export function airspaceLayers(source: string): LayerSpecification[] {
  return [
    {
      id: "airspace-fill",
      type: "fill",
      source,
      filter: filter(FILLED),
      paint: { "fill-color": color, "fill-opacity": 0.1 },
    },
    // The rings come counterclockwise (the store makes sure of it); on the screen, with y
    // pointing down, that is clockwise, so a positive offset lies inside.
    {
      id: "airspace-band",
      type: "line",
      source,
      filter: filter(null),
      layout: { "line-join": "round" },
      paint: {
        "line-color": color,
        "line-opacity": 0.25,
        "line-width": ["interpolate", ["linear"], ["zoom"], 7, 3, 12, 8],
        "line-offset": ["interpolate", ["linear"], ["zoom"], 7, 1.5, 12, 4],
      },
    },
    {
      id: "airspace-line",
      type: "line",
      source,
      filter: filter(SOLID),
      layout: { "line-join": "round" },
      paint: { "line-color": color, "line-width": 1.4 },
    },
    {
      id: "airspace-line-dashed",
      type: "line",
      source,
      filter: filter(DASHED),
      paint: { "line-color": color, "line-width": 1.4, "line-dasharray": [4, 2] },
    },
    {
      id: "airspace-label",
      type: "symbol",
      source,
      minzoom: 9,
      filter: filter(null),
      layout: {
        "symbol-placement": "line",
        "symbol-spacing": 350,
        "text-field": ["get", "label"],
        "text-font": ["Noto Sans Regular"],
        "text-size": 11,
        "text-max-angle": 30,
        "text-keep-upright": true,
      },
      paint: { "text-color": color, "text-halo-color": "#ffffff", "text-halo-width": 1.5 },
    },
  ];
}
