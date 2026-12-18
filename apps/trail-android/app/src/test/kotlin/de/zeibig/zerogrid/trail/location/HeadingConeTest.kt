package de.zeibig.zerogrid.trail.location

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class HeadingConeTest {
    @Test fun degreesWithinTheLimit() {
        assertEquals(90.0, HeadingCone.degrees(90.0, 10.0)!!, 0.0)
        assertEquals(90.0, HeadingCone.degrees(90.0, 30.0)!!, 0.0)
        assertEquals(90.0, HeadingCone.degrees(90.0, 0.0)!!, 0.0)
    }

    @Test fun noDegreesWithoutAReliableCompass() {
        assertNull(HeadingCone.degrees(90.0, -1.0))
        assertNull(HeadingCone.degrees(90.0, 31.0))
    }

    @Test fun rotationAgainstTheMap() {
        assertEquals(20.0, HeadingCone.rotation(10.0, 350.0), 1e-9)
        assertEquals(340.0, HeadingCone.rotation(350.0, 10.0), 1e-9)
        assertEquals(90.0, HeadingCone.rotation(90.0, 0.0), 1e-9)
        assertEquals(0.0, HeadingCone.rotation(360.0, 0.0), 1e-9)
    }

    @Test fun wantedOnlyWithVisibleMapAndDot() {
        assertTrue(HeadingCone.wanted(mapVisible = true, locating = true))
        assertFalse(HeadingCone.wanted(mapVisible = true, locating = false))
        assertFalse(HeadingCone.wanted(mapVisible = false, locating = true))
        assertFalse(HeadingCone.wanted(mapVisible = false, locating = false))
    }

    /** The rotation matrix of a phone lying flat, its top edge [degrees] clockwise from north; the columns are the device axes in east, north, up. */
    private fun flat(degrees: Double): FloatArray {
        val a = Math.toRadians(degrees)
        val sin = Math.sin(a).toFloat()
        val cos = Math.cos(a).toFloat()
        return floatArrayOf(cos, sin, 0f, -sin, cos, 0f, 0f, 0f, 1f)
    }

    /** A phone held upright, its back pointing [degrees] from north: device z points away from the viewer, y up. */
    private fun upright(degrees: Double): FloatArray {
        val a = Math.toRadians(degrees)
        val east = Math.sin(a).toFloat()
        val north = Math.cos(a).toFloat()
        // Device axes in world: x = right of the viewer, y = up, z = towards the viewer (opposite the back).
        // Back direction b = (east, north, 0); z = -b; y = up; x = y × z.
        val z = floatArrayOf(-east, -north, 0f)
        val y = floatArrayOf(0f, 0f, 1f)
        val x = floatArrayOf(y[1] * z[2] - y[2] * z[1], y[2] * z[0] - y[0] * z[2], y[0] * z[1] - y[1] * z[0])
        // The columns are the device axes in east, north, up.
        return floatArrayOf(x[0], y[0], z[0], x[1], y[1], z[1], x[2], y[2], z[2])
    }

    @Test fun azimuthOfAFlatPhone() {
        for (degrees in listOf(0.0, 45.0, 90.0, 180.0, 270.0, 359.0)) {
            assertEquals("$degrees", degrees, HeadingCone.azimuth(flat(degrees)), 1e-3)
        }
    }

    @Test fun azimuthOfAnUprightPhoneFollowsTheBack() {
        for (degrees in listOf(0.0, 45.0, 90.0, 180.0, 270.0, 359.0)) {
            assertEquals("$degrees", degrees, HeadingCone.azimuth(upright(degrees)), 1e-3)
        }
    }

    @Test fun trueNorthWrapsAround() {
        assertEquals(5.0, HeadingCone.trueNorth(355.0, 10.0), 1e-9)
        assertEquals(355.0, HeadingCone.trueNorth(5.0, -10.0), 1e-9)
    }

    @Test fun accuracyFromTheSensorOrItsLevel() {
        assertEquals(10.0, HeadingCone.accuracyDegrees(Math.toRadians(10.0).toFloat(), 1), 1e-4)
        // The sensor says it does not know: the level decides.
        assertEquals(15.0, HeadingCone.accuracyDegrees(-1f, 3), 0.0)
        assertEquals(30.0, HeadingCone.accuracyDegrees(null, 2), 0.0)
        assertEquals(-1.0, HeadingCone.accuracyDegrees(null, 1), 0.0)
        assertEquals(-1.0, HeadingCone.accuracyDegrees(null, 0), 0.0)
    }
}
