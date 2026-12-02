/** Map legend: what the line colours of the offline styles mean. Rendering only. */
import { t, type MessageKey } from "./i18n";
import { AIRSPACE_COLORS, DASHED, SHOWN_CATEGORIES } from "./airspace";
import type { BaseStyle } from "./map";
import { SELECTED_TOUR_COLOR } from "./tour-colors";

type Stroke = "solid" | "dashed" | "dotted" | "band";
type Entry = [key: MessageKey, color: string, stroke: Stroke];

// Colours as in scripts/make-style.py.
const TRAILS: Entry[] = [
  ["legend.path", "#5b4a36", "dashed"],
  ["legend.path_mountain", "#c4261d", "dashed"],
  ["legend.path_alpine", "#1f4fa3", "dotted"],
  ["legend.mtb_s0", "#2e9d4f", "band"],
  ["legend.mtb_s1", "#2b7bd6", "band"],
  ["legend.mtb_s2", "#d9662b", "band"],
  ["legend.mtb_s3", "#2a2a2a", "band"],
  ["legend.route_hiking", "#d32f2f", "band"],
  ["legend.route_bicycle", "#0a86b8", "band"],
  ["legend.route_mtb", "#e07b00", "band"],
];
const WINTER: Entry[] = [
  ["legend.piste_novice", "#3aa655", "solid"],
  ["legend.piste_easy", "#2b7bd6", "solid"],
  ["legend.piste_intermediate", "#d62b2b", "solid"],
  ["legend.piste_advanced", "#222222", "solid"],
  ["legend.nordic", "#0f8f8f", "dashed"],
  ["legend.skitour", "#c2187a", "dashed"],
  ["legend.sled", "#8a5fb0", "dotted"],
];
// Colours as in styles/flying.json.
const FLYING: Entry[] = [
  ["legend.power", "#2b2b2b", "solid"],
  ["legend.aerialway", "#d01c1c", "solid"],
  ["legend.takeoff", "#1f8a24", "solid"],
  ["legend.landing", "#f2c200", "solid"],
  ["legend.obstacle", "#1a1a1a", "solid"],
  ["legend.aerodrome", "#1a3f8f", "solid"],
];
/** One entry per shown airspace category, with the stroke the map draws it in. */
const AIRSPACES: Entry[] = SHOWN_CATEGORIES.map((category) => [
  // The same short terms as in the popup; the legend has no class to name.
  category === "controlled" ? "legend.airspace.controlled" : (`airspace.cat.${category}` as MessageKey),
  AIRSPACE_COLORS[category],
  DASHED.includes(category) ? "dashed" : "band",
]);
const OWN: Entry[] = [
  ["legend.live", "#d93025", "solid"],
  ["legend.track", SELECTED_TOUR_COLOR, "solid"],
  ["legend.planned", "#0b63ce", "solid"],
];

/** Fills `target` with the legend of a base style and, if shown, of the airspaces. */
export function renderLegend(target: HTMLElement, base: BaseStyle, airspace: boolean): void {
  const styleEntries = base === "topo" ? TRAILS : base === "winter" ? WINTER : base === "flying" ? FLYING : [];
  const entries = [...styleEntries, ...(airspace ? AIRSPACES : []), ...OWN];
  target.replaceChildren(
    ...entries.map(([key, color, stroke]) => {
      const item = document.createElement("li");
      const swatch = document.createElement("i");
      swatch.className = stroke;
      swatch.style.setProperty("--c", color);
      item.append(swatch, t(key));
      return item;
    }),
  );
}
