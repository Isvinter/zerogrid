// The pure parts of the 3D replay bar: the ends of a flight for the core, the
// cheap check for the button, the line of values and the profile point of a time.
// No run-time imports, so `node --test` can load it. The words come in as
// `ReplayWords`, like the locale of the numbers.

import type { FlightDetail, FlightProfilePoint } from "./api";
import type { Ends } from "../../../../ui-shared/replay/replay-core.js";
import type { ReplayState } from "../../../../ui-shared/replay/replay-view.js";

/** Why a flight has no replay. */
export type ReplayBlock = "no_altitude" | "no_terrain";

/** What is installed: the bounds of the regions (west, south, east, north) and whether any has elevation data. */
export interface ReplayRegions {
  bounds: [number, number, number, number] | null;
  hasDem: boolean;
}

/** The texts `replay.agl`, `replay.agl_about` and `replay.agl_none`, and the shown language. */
export interface ReplayWords {
  locale: string;
  agl(value: string): string;
  aglAbout(value: string): string;
  aglNone: string;
}

/** A landing counts as on the ground only if the file goes on for longer than this after it. */
const LANDED_MS = 5000;

/**
 * Takeoff and landing of the flight and whether the pilot stood on the ground
 * then, from its active recording. Without one, neither end is on the ground.
 */
export function endsOf(flight: Pick<FlightDetail, "data" | "recordings">): Ends {
  const startMs = flight.data?.start_ms ?? 0;
  const endMs = flight.data?.end_ms ?? 0;
  const r = flight.data ? flight.recordings.find((one) => one.active) : undefined;
  if (!r) return { startMs, endMs, startGrounded: false, endGrounded: false };
  return {
    startMs,
    endMs,
    startGrounded: r.note === "detected" || r.corrected,
    endGrounded: r.corrected || r.end_ms < r.last_ms - LANDED_MS,
  };
}

/**
 * The cheap check for the button: `no_altitude` without any height,
 * `no_terrain` if no point lies where elevation data is installed. Whether
 * there really is ground below shows only once the replay opens.
 */
export function blocked(profile: FlightProfilePoint[], regions: ReplayRegions): ReplayBlock | null {
  if (profile.every(({ ele }) => ele === null)) return "no_altitude";
  const { bounds, hasDem } = regions;
  if (!hasDem || bounds === null) return "no_terrain";
  const [west, south, east, north] = bounds;
  const covered = profile.some(({ lon, lat }) => lon >= west && lon <= east && lat >= south && lat <= north);
  return covered ? null : "no_terrain";
}

const fixed = (value: number, digits: number, locale: string): string =>
  value.toLocaleString(locale, { minimumFractionDigits: digits, maximumFractionDigits: digits });

/** The local time of day with seconds, such as "11:01:59". */
function timeOfDay(ms: number): string {
  const date = new Date(ms);
  return [date.getHours(), date.getMinutes(), date.getSeconds()].map((part) => String(part).padStart(2, "0")).join(":");
}

/** Climb with a plus, sink with the real minus, none before a rounded 0, as `format.climb`. */
function climbText(mps: number, locale: string): string {
  const size = fixed(Math.abs(mps), 1, locale);
  const sign = size === fixed(0, 1, locale) ? "" : mps > 0 ? "+" : "−";
  return `${sign}${size} m/s`;
}

/**
 * The values of the moment in one line, such as
 * "11:01:59 · 1.085 m · ca. 312 m über Grund · −1,6 m/s · 28 km/h". The
 * height is the recorded one; the height above ground is approximate when
 * the flight was aligned to the terrain, and a dash without ground.
 */
export function valueLine(state: ReplayState, words: ReplayWords): string {
  const { moment, aligned } = state;
  const { locale } = words;
  const metres = (value: number) => `${fixed(value, 0, locale)} m`;
  const agl =
    moment.agl === null ? words.aglNone : aligned ? words.aglAbout(metres(moment.agl)) : words.agl(metres(moment.agl));
  return [
    timeOfDay(moment.t),
    metres(moment.ele),
    agl,
    climbText(moment.climb, locale),
    `${fixed(moment.speedMps * 3.6, 0, locale)} km/h`,
  ].join(" · ");
}

/** The index of the profile point nearest to `timeMs` (profile sorted by time); -1 without points. */
export function nearestIndex(profile: { time_ms: number }[], timeMs: number): number {
  if (profile.length === 0) return -1;
  let lo = 0;
  let hi = profile.length - 1;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (profile[mid]!.time_ms < timeMs) lo = mid + 1;
    else hi = mid;
  }
  // `lo` is the first point at or after the time; the one before may be nearer.
  if (lo > 0 && timeMs - profile[lo - 1]!.time_ms <= profile[lo]!.time_ms - timeMs) return lo - 1;
  return lo;
}
