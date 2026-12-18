package de.zeibig.zerogrid.trail.location

import de.zeibig.zerogrid.core.FixInput

/**
 * A position as the GPS reports it. Our own type, not `android.location.Location`: that one is
 * a stub in the unit tests, so nothing built on it could be tested there. [altitude] is Android's
 * own, counted from the ellipsoid; [fixOf] never uses it.
 */
data class Location(
    val lat: Double,
    val lon: Double,
    val altitude: Double?,
    /** UTC, milliseconds since the Unix epoch. */
    val timeMs: Long,
    val accuracyM: Float?,
    val speedMps: Float?,
    val bearingDeg: Float?,
)

/**
 * What the core takes. Android's `altitude` counts from the ellipsoid and in the Alps lies some 45 to
 * 50 m above the sea level the iPhone and the maps give, so only [mslAltitude] becomes `ele`;
 * without it the point has no height.
 */
fun fixOf(location: Location, mslAltitude: Double?): FixInput = FixInput(
    lat = location.lat,
    lon = location.lon,
    ele = mslAltitude,
    timeMs = location.timeMs,
    hAccuracyM = location.accuracyM,
    speedMps = location.speedMps,
    courseDeg = location.bearingDeg,
)
