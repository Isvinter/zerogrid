/** How the airspaces are drawn on the map: colours and layers. Rendering only. */
import { currentLocale, t, type MessageKey } from "./i18n";
import { api, type AirspaceCountryResult, type AirspaceHit, type AirspaceOverview, type AirspaceUpdate } from "./api";
import { dateTime } from "./format";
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

/** The short term of an airspace, for the popup; controlled airspace names its class. */
function shortTerm(info: AirspaceHit): string {
  if (info.category === "controlled" && info.class === "") return t("legend.airspace.controlled");
  return t(`airspace.cat.${info.category}` as MessageKey, { class: info.class });
}

function line(className: string, text: string): HTMLElement {
  const el = document.createElement("div");
  el.className = className;
  el.textContent = text;
  return el;
}

/** A small window at a clicked point that explains the airspaces there. It lies over the map. */
export class AirspacePopup {
  private element: HTMLElement | null = null;
  private readonly onKey = (e: KeyboardEvent): void => {
    if (e.key === "Escape") this.hide();
  };

  /** `container` is the element the map fills; the window is placed inside it. */
  constructor(private readonly container: HTMLElement) {}

  /** Shows the airspaces (lowest first) at `point`, in pixels of the container. */
  show(point: { x: number; y: number }, infos: AirspaceHit[], flightSelected: boolean): void {
    this.hide();
    if (infos.length === 0) return;
    const box = document.createElement("div");
    box.className = "airspace-popup";
    for (const info of infos) {
      const item = document.createElement("div");
      item.className = "airspace-item";
      const head = line("airspace-name", info.name);
      const kind = line("airspace-kind", shortTerm(info));
      const dot = document.createElement("i");
      dot.style.background = AIRSPACE_COLORS[info.category as AirspaceCategory] ?? AIRSPACE_COLORS.other;
      kind.prepend(dot);
      item.append(head, kind, line("airspace-range", t("airspace.range", { lower: info.lower, upper: info.upper })));
      item.append(line("airspace-explain", t(`airspace.explain.${info.category}` as MessageKey)));
      if (info.frequency) {
        const radio = info.station
          ? t("airspace.radio_station", { frequency: info.frequency, station: info.station })
          : t("airspace.radio", { frequency: info.frequency });
        item.append(line("airspace-radio", radio));
      }
      box.append(item);
    }
    box.append(line("airspace-footer", t("airspace.footer")));
    if (flightSelected) box.append(line("airspace-footer", t("airspace.footer_flight")));
    this.container.append(box);
    // Next to the click, kept inside the map.
    const bounds = this.container.getBoundingClientRect();
    const x = Math.max(4, Math.min(point.x + 8, bounds.width - box.offsetWidth - 4));
    const y = Math.max(4, Math.min(point.y + 8, bounds.height - box.offsetHeight - 4));
    box.style.left = `${x}px`;
    box.style.top = `${y}px`;
    this.element = box;
    document.addEventListener("keydown", this.onKey);
  }

  hide(): void {
    this.element?.remove();
    this.element = null;
    document.removeEventListener("keydown", this.onKey);
  }
}

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

function resultText(r: AirspaceCountryResult): string {
  switch (r.outcome) {
    case "updated":
      return t("airspace.result.updated", { name: r.name, count: r.airspaces ?? 0 });
    case "unchanged":
      return t("airspace.result.unchanged", { name: r.name });
    case "failed":
      return t("airspace.result.failed", { name: r.name, error: r.error ?? "" });
  }
}

/** The "Lufträume" section of "Karten": which countries to load, loading, and the outcome. */
export class AirspacePanel {
  private loading = false;
  /** When the airspaces were loaded last; `null`: never, `undefined`: not read yet. */
  private loadedAtMs: number | null | undefined = undefined;

  /** `onChanged` is called with the overview after every read and every update. */
  constructor(
    private readonly onChanged: (overview: AirspaceOverview) => void,
    private readonly onError: (error: unknown) => void = () => {},
  ) {
    $("airspace-update").addEventListener("click", () => void this.update().catch(this.onError));
    $("airspace-countries").addEventListener("change", () => this.renderButton());
  }

  /** Reads the loaded airspaces from the core and renders them. */
  async refresh(): Promise<void> {
    this.render(await api.airspaceOverview());
  }

  private ticked(): string[] {
    return [...$("airspace-countries").querySelectorAll<HTMLInputElement>("input:checked")].map((i) => i.value);
  }

  private async update(): Promise<void> {
    if (this.loading) return;
    this.loading = true;
    this.renderButton();
    $("airspace-results").replaceChildren();
    let result: AirspaceUpdate;
    try {
      result = await api.airspaceUpdate(this.ticked());
    } finally {
      this.loading = false;
      this.renderButton();
    }
    this.render(result.overview);
    const list = $("airspace-results");
    for (const r of result.results) {
      const item = document.createElement("li");
      item.textContent = resultText(r);
      list.append(item);
    }
  }

  private render(overview: AirspaceOverview): void {
    const box = $("airspace-countries");
    box.replaceChildren();
    for (const country of overview.countries) {
      const label = document.createElement("label");
      label.className = "check";
      const input = document.createElement("input");
      input.type = "checkbox";
      input.value = country.code;
      input.checked = country.selected;
      const name = document.createElement("span");
      name.textContent = country.name;
      label.append(input, name);
      box.append(label);
    }
    this.loadedAtMs = overview.loadedAtMs;
    $("airspace-loaded").textContent =
      overview.loadedAtMs === null ? t("airspace.never") : t("airspace.loaded_at", { date: dateTime(overview.loadedAtMs) });
    this.renderButton();
    this.onChanged(overview);
  }

  /** "Stand 08.12.2026" (the day only) or "Noch nicht geladen", for the row of "Karten". */
  summary(): string {
    if (this.loadedAtMs === undefined) return "";
    if (this.loadedAtMs === null) return t("airspace.summary.none");
    const date = new Date(this.loadedAtMs).toLocaleDateString(currentLocale(), { dateStyle: "medium" });
    return t("airspace.summary", { date });
  }

  private renderButton(): void {
    const button = $<HTMLButtonElement>("airspace-update");
    button.disabled = this.loading || this.ticked().length === 0;
    button.textContent = this.loading ? t("airspace.loading") : t("airspace.load");
  }
}
