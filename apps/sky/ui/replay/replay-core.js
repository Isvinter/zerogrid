// @ts-check
// Calculation core of the 3D flight replay: cleans a recorded track, aligns its
// altitude to the terrain, and answers "where is the pilot at time t". Plain
// ES module without imports or DOM so Base and Sky can load the same file.

/** Playback speeds offered in the UI. */
export const SPEEDS = [1, 5, 10, 30, 60, 120];
export const DEFAULT_SPEED = 10;

/** Numbers per ribbon vertex: position 3, other end 3, side 1, time 1, colour 3, gap 1. */
export const STRIDE = 12;

const GAP_MS = 30_000;
const LOOKBACK_MS = 4000;
const MAX_ALIGN_M = 150;
const LIFT_M = 2;
const CLIMB_LIMIT = 3;
const M_PER_DEG = 111_320;

/**
 * @typedef {{ t: number, lon: number, lat: number, ele: number | null, ground: number | null }} RawPoint
 *   `t` in ms since 1970.
 * @typedef {{ startMs: number, endMs: number, startGrounded: boolean, endGrounded: boolean }} Ends
 *   Times of the two ground measurements (ms since 1970) and whether the pilot stood on the ground then.
 * @typedef {{ t: number, lon: number, lat: number, ele: number, shown: number,
 *   ground: number | null, agl: number | null, climb: number, gap: boolean }} Fix
 *   `agl` is the height above ground before any lift (0 for a lifted point).
 *   `ele` is the recorded altitude (holes filled), `shown` the altitude to draw, `climb` in m/s,
 *   `gap` says the step from the previous fix is a gap.
 * @typedef {{ fixes: Fix[], durationMs: number, aligned: boolean }} Flight
 * @typedef {{ t: number, lon: number, lat: number, ele: number, shown: number,
 *   agl: number | null, climb: number, speedMps: number }} Moment
 */

/** @param {number} a @param {number} b @param {number} f */
const mix = (a, b, f) => a * (1 - f) + b * f;

/**
 * Cleans the points and computes the altitude to show and the climb rate.
 * @param {RawPoint[]} points
 * @param {Ends} ends
 * @returns {Flight | null}
 */
export function prepare(points, ends) {
  /** @type {RawPoint[]} */
  const kept = [];
  for (const p of points) {
    if (!Number.isFinite(p.t) || !Number.isFinite(p.lon) || !Number.isFinite(p.lat)) continue;
    if (kept.length > 0 && p.t <= kept[kept.length - 1].t) continue;
    kept.push(p);
  }
  const firstEle = kept.find((p) => p.ele != null && Number.isFinite(p.ele))?.ele;
  if (kept.length < 2 || firstEle == null) return null;

  let last = firstEle;
  /** @type {Fix[]} */
  const fixes = kept.map((p, i) => {
    if (p.ele != null && Number.isFinite(p.ele)) last = p.ele;
    const gap = i > 0 && p.t - kept[i - 1].t > GAP_MS;
    return { t: p.t, lon: p.lon, lat: p.lat, ele: last, shown: last, ground: p.ground, agl: null, climb: 0, gap };
  });

  const t0 = fixes[0].t;
  const tN = fixes[fixes.length - 1].t;
  const start = measure(fixes, ends.startMs, ends.startGrounded);
  const end = measure(fixes, ends.endMs, ends.endGrounded);
  const aligned = start != null || end != null;

  for (const fix of fixes) {
    if (start && end && end.t > start.t) {
      const f = Math.min(1, Math.max(0, (fix.t - start.t) / (end.t - start.t)));
      fix.shown = fix.ele - mix(start.offset, end.offset, f);
    } else if (start || end) {
      fix.shown = fix.ele - /** @type {{ offset: number }} */ (start ?? end).offset;
    }
    if (fix.ground != null) {
      fix.agl = Math.max(0, fix.shown - fix.ground);
      // A point that would still lie below the ground is lifted to just above it.
      if (fix.shown < fix.ground) fix.shown = fix.ground + LIFT_M;
    }
  }

  for (let i = 1; i < fixes.length; i++) {
    const b = lookBack(fixes, i, fixes[i].t);
    const dt = (fixes[i].t - b.t) / 1000;
    fixes[i].climb = dt > 0 ? (fixes[i].ele - b.ele) / dt : 0;
  }

  return { fixes, durationMs: tN - t0, aligned };
}

/**
 * Offset between recorded altitude and terrain at a ground measurement, or null if unusable.
 * @param {Fix[]} fixes @param {number} ms @param {boolean} grounded
 * @returns {{ t: number, offset: number } | null}
 */
function measure(fixes, ms, grounded) {
  if (!grounded || !Number.isFinite(ms)) return null;
  const t = Math.min(fixes[fixes.length - 1].t, Math.max(fixes[0].t, ms));
  let near = fixes[0];
  for (const f of fixes) if (Math.abs(f.t - t) < Math.abs(near.t - t)) near = f;
  if (near.ground == null) return null;
  const offset = near.ele - near.ground;
  return Math.abs(offset) <= MAX_ALIGN_M ? { t, offset } : null;
}

/**
 * The place 4 s before fix `i` (but never before the end of a gap), as a mix of two fixes.
 * @param {Fix[]} fixes @param {number} i @param {number} t time of the point to look back from
 */
function lookBack(fixes, i, t) {
  let bound = t - LOOKBACK_MS;
  let j = i;
  while (j > 0 && fixes[j].t > bound) {
    if (fixes[j].gap) {
      bound = fixes[j].t;
      break;
    }
    j--;
  }
  const a = fixes[j];
  const b = fixes[j + 1];
  if (a.t >= bound || !b) return { t: a.t, lon: a.lon, lat: a.lat, ele: a.ele };
  const f = (bound - a.t) / (b.t - a.t);
  return { t: bound, lon: mix(a.lon, b.lon, f), lat: mix(a.lat, b.lat, f), ele: mix(a.ele, b.ele, f) };
}

/** Horizontal distance in metres between two close places.
 * @param {number} lon1 @param {number} lat1 @param {number} lon2 @param {number} lat2 */
function metres(lon1, lat1, lon2, lat2) {
  const dy = (lat2 - lat1) * M_PER_DEG;
  const dx = (lon2 - lon1) * M_PER_DEG * Math.cos(((lat1 + lat2) / 2) * (Math.PI / 180));
  return Math.hypot(dx, dy);
}

/**
 * Where the pilot is `ms` after the first fix (clamped into the recording).
 * @param {Flight} flight @param {number} ms
 * @returns {Moment}
 */
export function momentAt(flight, ms) {
  const { fixes } = flight;
  const t = fixes[0].t + Math.min(flight.durationMs, Math.max(0, Number.isFinite(ms) ? ms : 0));
  let lo = 0;
  let hi = fixes.length - 1;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (fixes[mid].t <= t) lo = mid;
    else hi = mid - 1;
  }
  const a = fixes[lo];
  const b = fixes[lo + 1];
  const f = b && b.t > a.t ? (t - a.t) / (b.t - a.t) : 0;
  const lon = b ? mix(a.lon, b.lon, f) : a.lon;
  const lat = b ? mix(a.lat, b.lat, f) : a.lat;
  const ele = b ? mix(a.ele, b.ele, f) : a.ele;
  const shown = b ? mix(a.shown, b.shown, f) : a.shown;
  const agl = !b || f === 0 ? a.agl : a.agl != null && b.agl != null ? mix(a.agl, b.agl, f) : null;

  let climb = 0;
  let speedMps = 0;
  const inGap = f > 0 && b?.gap;
  if (!inGap) {
    const back = lookBack(fixes, lo, t);
    const dt = (t - back.t) / 1000;
    if (dt > 0) {
      climb = (ele - back.ele) / dt;
      speedMps = metres(back.lon, back.lat, lon, lat) / dt;
    }
  }
  return { t, lon, lat, ele, shown, agl, climb, speedMps };
}

const BLUE = [0.13, 0.4, 0.85];
const NEUTRAL = [0.95, 0.95, 0.92];
const RED = [0.86, 0.15, 0.12];

/**
 * Colour of the track by climb rate: blue (sink) over neutral to red (lift), clamped at ±3 m/s.
 * @param {number} climb
 * @returns {[number, number, number]}
 */
export function climbColor(climb) {
  const c = Math.min(CLIMB_LIMIT, Math.max(-CLIMB_LIMIT, climb));
  const f = Math.abs(c) / CLIMB_LIMIT;
  const to = c < 0 ? BLUE : RED;
  return [mix(NEUTRAL[0], to[0], f), mix(NEUTRAL[1], to[1], f), mix(NEUTRAL[2], to[2], f)];
}

/**
 * Triangle vertices of the track ribbon, two triangles per segment. Per vertex (STRIDE numbers):
 * position, other end of the segment, side (±1), seconds since the first fix, colour, gap (0/1).
 * @param {Fix[]} fixes
 * @param {(fix: Fix) => [number, number, number]} project
 * @returns {Float32Array}
 */
export function ribbon(fixes, project) {
  const out = new Float32Array(Math.max(0, fixes.length - 1) * 6 * STRIDE);
  const pos = fixes.map(project);
  const color = fixes.map((f) => climbColor(f.climb));
  let o = 0;
  /** @param {number} at @param {number} other @param {number} side @param {number} gap */
  const put = (at, other, side, gap) => {
    out.set(pos[at], o);
    out.set(pos[other], o + 3);
    out[o + 6] = side;
    out[o + 7] = (fixes[at].t - fixes[0].t) / 1000;
    out.set(color[at], o + 8);
    out[o + 11] = gap;
    o += STRIDE;
  };
  for (let i = 0; i + 1 < fixes.length; i++) {
    const gap = fixes[i + 1].gap ? 1 : 0;
    const a = i;
    const b = i + 1;
    // At `b` the direction to the other end is reversed, so the side is too.
    put(a, b, 1, gap); put(a, b, -1, gap); put(b, a, 1, gap);
    put(b, a, 1, gap); put(a, b, 1, gap); put(b, a, -1, gap);
  }
  return out;
}
