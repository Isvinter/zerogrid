/** Rules for showing the flight map automatically while a flight is on the map. */
import type { Line } from "./api";
import type { BaseStyle } from "./map";

export interface AutoState {
  /** The style before an automatic switch; `null` while nothing was switched. */
  saved: BaseStyle | null;
}

export interface AutoInput {
  /** The "show the flight map for flights" toggle. */
  enabled: boolean;
  /** The style on the map now. */
  current: BaseStyle;
  /** A flight is selected and the section "Touren" is open. */
  flightShown: boolean;
  /** The flight lies at least partly in the installed regions. */
  inRegions: boolean;
  /** The area selection runs and has the map. */
  areaSelection: boolean;
}

/** The style to show now and the new state; a `null` style means leave the map as it is. */
export function autoStyle(state: AutoState, input: AutoInput): { style: BaseStyle | null; state: AutoState } {
  if (input.areaSelection) return { style: null, state };
  const wanted = input.enabled && input.flightShown && input.inRegions;
  if (wanted) {
    if (input.current === "flying") return { style: null, state };
    return { style: "flying", state: { saved: input.current } };
  }
  if (state.saved === null) return { style: null, state };
  return { style: input.current === "flying" ? state.saved : null, state: { saved: null } };
}

/** True if any point (`[lon, lat]`) of the line lies inside `[west, south, east, north]`. */
export function lineInBounds(line: Line, bounds: [number, number, number, number] | null): boolean {
  if (bounds === null) return false;
  const [west, south, east, north] = bounds;
  return line.some((segment) =>
    segment.some(([lon, lat]) => lon >= west && lon <= east && lat >= south && lat <= north),
  );
}

export interface AutoCase {
  name: string;
  state: AutoState;
  input: AutoInput;
  style: BaseStyle | null;
  after: AutoState;
}

const base: AutoInput = { enabled: true, current: "topo", flightShown: true, inRegions: true, areaSelection: false };
const none: AutoState = { saved: null };

/** The rules as data, for the self-test: input and state, expected style and state. */
export const AUTO_CASES: AutoCase[] = [
  { name: "flight in regions switches to flying", state: none, input: base, style: "flying", after: { saved: "topo" } },
  { name: "flight outside regions changes nothing", state: none, input: { ...base, inRegions: false }, style: null, after: none },
  { name: "leaving the section restores", state: { saved: "winter" }, input: { ...base, current: "flying", flightShown: false }, style: "winter", after: none },
  { name: "flight to flight stays", state: { saved: "topo" }, input: { ...base, current: "flying" }, style: null, after: { saved: "topo" } },
  { name: "toggle off while switched restores", state: { saved: "online" }, input: { ...base, current: "flying", enabled: false }, style: "online", after: none },
  { name: "area selection running changes nothing", state: none, input: { ...base, areaSelection: true }, style: null, after: none },
  { name: "area selection keeps the saved style", state: { saved: "topo" }, input: { ...base, current: "online", flightShown: false, areaSelection: true }, style: null, after: { saved: "topo" } },
  { name: "already flying saves nothing", state: none, input: { ...base, current: "flying" }, style: null, after: none },
  { name: "toggle off without a switch changes nothing", state: none, input: { ...base, enabled: false }, style: null, after: none },
  { name: "flight left for a flying map is restored when it lies outside the regions", state: { saved: "topo" }, input: { ...base, current: "flying", inRegions: false }, style: "topo", after: none },
  { name: "another style set meanwhile is not overwritten", state: { saved: "topo" }, input: { ...base, current: "winter", flightShown: false }, style: null, after: none },
];
