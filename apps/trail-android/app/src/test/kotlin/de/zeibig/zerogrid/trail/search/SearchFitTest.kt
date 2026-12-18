package de.zeibig.zerogrid.trail.search

import de.zeibig.zerogrid.core.LatLon
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SearchFitTest {
    @Test fun fitKeepsPointsInTheFreePartOfTheScreen() {
        val points = listOf(LatLon(-13.50, -72.00), LatLon(-13.55, -71.95))
        val camera = SearchFit.camera(points, 400.0, 800.0, top = 300.0, left = 40.0, bottom = 170.0, right = 40.0, currentZoom = 10.0)
        assertNotNull(camera)
        assertTrue(camera!!.zoom <= SearchFit.MAX_ZOOM)
        // The free part lies below the middle of the screen, so the map looks further north.
        assertTrue(camera.centre.lat > -13.525)
    }

    @Test fun fitOfOnePointKeepsAStreetLevelZoom() {
        val camera = SearchFit.camera(listOf(LatLon(-13.5, -72.0)), 400.0, 800.0, 0.0, 0.0, 0.0, 0.0, currentZoom = 16.0)!!
        assertEquals(16.0, camera.zoom, 0.0)
        assertEquals(-13.5, camera.centre.lat, 1e-9)
    }

    @Test fun fitOfNothingIsNothing() {
        assertNull(SearchFit.camera(emptyList(), 400.0, 800.0, 0.0, 0.0, 0.0, 0.0, currentZoom = 10.0))
    }

    @Test fun fitOfOnePointNeverZoomsOutBelowTheMaximum() {
        val camera = SearchFit.camera(listOf(LatLon(47.6, 11.5)), 400.0, 800.0, 0.0, 0.0, 0.0, 0.0, currentZoom = 9.0)!!
        assertEquals(SearchFit.MAX_ZOOM, camera.zoom, 0.0)
    }
}
