package de.zeibig.zerogrid.trail.location

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class FixTest {
    private fun location(
        speed: Float? = null,
        bearing: Float? = null,
        accuracy: Float? = null,
    ) = Location(47.578, 11.555, altitude = 748.0, timeMs = 1_700_000_000_000, accuracyM = accuracy, speedMps = speed, bearingDeg = bearing)

    @Test fun altitudeIsAboveSeaLevel() {
        // Android's altitude (748 m) counts from the ellipsoid, some 45 m too high in the Alps.
        assertEquals(700.0, fixOf(location(), mslAltitude = 700.0).ele!!, 0.0)
        assertNull(fixOf(location(), mslAltitude = null).ele)
    }

    @Test fun carriesPlaceAndTime() {
        val fix = fixOf(location(), 700.0)
        assertEquals(47.578, fix.lat, 0.0)
        assertEquals(11.555, fix.lon, 0.0)
        assertEquals(1_700_000_000_000, fix.timeMs)
    }

    @Test fun missingValuesStayNull() {
        val fix = fixOf(location(), null)
        assertNull(fix.speedMps)
        assertNull(fix.courseDeg)
        assertNull(fix.hAccuracyM)
        val full = fixOf(location(speed = 2.5f, bearing = 90f, accuracy = 4f), null)
        assertEquals(2.5f, full.speedMps!!, 0f)
        assertEquals(90f, full.courseDeg!!, 0f)
        assertEquals(4f, full.hAccuracyM!!, 0f)
    }
}
