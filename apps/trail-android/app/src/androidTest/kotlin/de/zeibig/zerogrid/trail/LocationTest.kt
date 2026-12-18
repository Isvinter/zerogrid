package de.zeibig.zerogrid.trail

import android.Manifest
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ActivityScenario
import de.zeibig.zerogrid.trail.sheet.SheetStep
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.maplibre.android.geometry.LatLng
import android.graphics.Bitmap
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlin.math.atan2
import org.maplibre.android.camera.CameraPosition
import org.maplibre.android.camera.CameraUpdateFactory
import org.maplibre.android.maps.Style
import de.zeibig.zerogrid.trail.location.Location

/**
 * The own position with real input: the button is tapped, the GPS is a test provider (see [MockGps]),
 * and what the map draws is asked of the map. The compass cannot be tested on the emulator beyond its
 * mathematics (`HeadingConeTest`). The refused permission needs a process that starts without it:
 * `LocationPermissionTest`, run by `scripts/test.sh` after the permission was taken away.
 */
class LocationTest {
    @get:Rule val compose = createEmptyComposeRule()
    private var gps: MockGps? = null
    private val pkg get() = TestSupport.instrumentation.targetContext.packageName

    // The place the tests are at, in the Isarwinkel; the map starts a few kilometres away from it.
    private val here = LatLng(47.578, 11.555)

    @Before fun setUp() {
        for (permission in listOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION)) {
            TestSupport.instrumentation.uiAutomation.grantRuntimePermission(pkg, permission)
        }
        TestSupport.freshApp("mini")
        gps = MockGps().also { it.moveTo(here.latitude, here.longitude) }
    }

    @After fun tearDown() {
        gps?.close()
    }

    private fun <R> ActivityScenario<MainActivity>.read(block: (MainActivity) -> R): R {
        var result: R? = null
        onActivity { result = block(it) }
        @Suppress("UNCHECKED_CAST")
        return result as R
    }

    private fun launch(): ActivityScenario<MainActivity> {
        val scenario = ActivityScenario.launch<MainActivity>(TestSupport.launchIntent(47.575, 11.55, 12.0))
        TestSupport.waitFor("the first map to draw completely", 30) {
            scenario.read { it.runCatching { controller.rendered.value }.getOrDefault(false) }
        }
        return scenario
    }

    private fun ActivityScenario<MainActivity>.dot(): LatLng? = read { it.controller.dotDrawnAt() }

    private fun ActivityScenario<MainActivity>.waitForDot() =
        TestSupport.waitFor("the dot on the map", 30) { dot() != null }

    private fun ActivityScenario<MainActivity>.metresFromHere(): Double {
        val target = read { it.map!!.cameraPosition.target!! }
        return target.distanceTo(here)
    }

    /** Whether this app has a request for positions at the system right now. */
    private fun requestsPositions(): Boolean = TestSupport.shellOutput("dumpsys location").lines().any {
        // The listeners are listed as "<uid>/<package>[<tag>]/<hash> Request[...]".
        Regex("""^\s+\d+/${Regex.escape(pkg)}\S*/\S+ Request\[""").containsMatchIn(it)
    }

    private fun tapButton() = compose.onNodeWithTag("center-location").performClick()

    @Test fun buttonShowsTheDotAndCentresThenSwitchesOff() {
        launch().use { scenario ->
            assertNull("no dot before the button", scenario.dot())
            assertTrue("no GPS before the button", !requestsPositions())
            tapButton()
            scenario.waitForDot()
            // The camera glides there; it is done when both hold.
            TestSupport.waitFor("the camera to arrive at the position, at zoom 14 or closer", 20) {
                scenario.metresFromHere() < 50 && scenario.read { it.map!!.cameraPosition.zoom } >= 14.0 - 1e-6
            }
            assertEquals(here.latitude, scenario.dot()!!.latitude, 1e-6)
            compose.onNodeWithTag("location-accuracy").assertExists()
            compose.onNodeWithText("± 5 m").assertExists()
            assertTrue("the GPS runs for the dot", requestsPositions())

            tapButton()
            TestSupport.waitFor("the dot to go", 10) { scenario.dot() == null }
            TestSupport.waitFor("the GPS to stop", 10) { !requestsPositions() }
            compose.onNodeWithTag("location-accuracy").assertDoesNotExist()
        }
    }

    @Test fun dotComesBackAfterAStyleReload() {
        launch().use { scenario ->
            tapButton()
            scenario.waitForDot()
            scenario.onActivity { it.sheet.setStep(SheetStep.HALF) }
            for (action in listOf("Dunkel", "Winter", "Hell", "Sommer")) {
                val before = scenario.read { it.controller.styleLoads }
                compose.onNodeWithText(action).performClick()
                TestSupport.waitFor("the style for $action", 20) {
                    scenario.read { it.controller.styleLoads } > before && scenario.read { it.controller.rendered.value }
                }
                scenario.waitForDot()
            }
        }
    }

    @Test fun dotIsOnAgainAfterARecreation() {
        launch().use { scenario ->
            tapButton()
            scenario.waitForDot()
            val starts = TestSupport.app.locationSource.starts
            scenario.recreate()
            TestSupport.waitFor("the map of the new screen", 30) {
                scenario.read { it.runCatching { map != null && controller.rendered.value }.getOrDefault(false) }
            }
            scenario.waitForDot()
            assertTrue(scenario.read { it.position.locating.value })
            assertTrue(requestsPositions())
            assertEquals("the GPS went on through the recreation", starts, TestSupport.app.locationSource.starts)
        }
    }

    @Test fun theGpsStopsInTheBackgroundAndComesBack() {
        launch().use { scenario ->
            tapButton()
            scenario.waitForDot()
            scenario.moveToState(androidx.lifecycle.Lifecycle.State.CREATED)
            TestSupport.waitFor("the GPS to stop in the background", 10) { !requestsPositions() }
            assertTrue("the button stays on", scenario.read { it.position.locating.value })
            scenario.moveToState(androidx.lifecycle.Lifecycle.State.RESUMED)
            TestSupport.waitFor("the GPS to come back", 10) { requestsPositions() }
            scenario.waitForDot()
        }
    }

    @Test fun theButtonStandsAboveTheSheetAndRisesWithIt() {
        launch().use { scenario ->
            val density = TestSupport.instrumentation.targetContext.resources.displayMetrics.density
            val collapsed = compose.onNodeWithTag("center-location").fetchSemanticsNode().boundsInWindow
            assertTrue("at least 48 dp wide", collapsed.width >= 48 * density - 1)
            assertTrue("at least 48 dp high", collapsed.height >= 48 * density - 1)
            val sheetTop = compose.onNodeWithTag("sheet").fetchSemanticsNode().boundsInWindow.top
            assertTrue("above the collapsed sheet", collapsed.bottom <= sheetTop)
            scenario.onActivity { it.sheet.setStep(SheetStep.HALF) }
            TestSupport.waitFor("the button to rise with the half step", 10) {
                val half = compose.onNodeWithTag("center-location").fetchSemanticsNode().boundsInWindow
                half.bottom <= compose.onNodeWithTag("sheet").fetchSemanticsNode().boundsInWindow.top && half.top < collapsed.top - 100
            }
            val half = compose.onNodeWithTag("center-location").fetchSemanticsNode().boundsInWindow
            scenario.onActivity { it.sheet.setStep(SheetStep.FULL) }
            Thread.sleep(500)
            assertEquals("the full step does not push it further", half.top, compose.onNodeWithTag("center-location").fetchSemanticsNode().boundsInWindow.top, 1f)
            assertNotNull(scenario.read { it.position })
        }
    }

    private fun place(lat: Double, lon: Double) =
        Location(lat, lon, altitude = null, timeMs = System.currentTimeMillis(), accuracyM = 5f, speedMps = null, bearingDeg = null)

    @Test fun aPositionWhileANewStyleLoadsDoesNotCrash() {
        launch().use { scenario ->
            scenario.onActivity { it.controller.dot.show(place(here.latitude, here.longitude), 10.0) }
            scenario.waitForDot()
            scenario.onActivity { activity ->
                // setStyle clears the old style at once; the callback of the new one comes later.
                activity.map!!.setStyle(Style.Builder().fromJson("""{"version":8,"sources":{},"layers":[]}"""))
                activity.controller.dot.show(place(here.latitude, here.longitude), 20.0)
                activity.controller.dot.onMap
            }
        }
    }

    @Test fun fixesAndHeadingsDuringAStyleReloadAreKeptForTheNewStyle() {
        launch().use { scenario ->
            val later = LatLng(here.latitude + 0.002, here.longitude)
            scenario.onActivity { it.controller.dot.show(place(here.latitude, here.longitude), 10.0) }
            scenario.waitForDot()
            val before = scenario.read { it.controller.styleLoads }
            scenario.onActivity { it.controller.setDark(true) }
            // A fix and a compass step every few milliseconds, as fast as they can come, until the style is in.
            var step = 0
            while (scenario.read { it.controller.styleLoads } == before) {
                scenario.onActivity { it.controller.dot.show(place(later.latitude, later.longitude), (step++ % 36) * 10.0) }
                Thread.sleep(2)
            }
            scenario.waitForDot()
            assertEquals("the last fix of the window is shown", later.latitude, scenario.dot()!!.latitude, 1e-6)
        }
    }

    /** What the map draws now, as a picture; null if it cannot be had. */
    private fun ActivityScenario<MainActivity>.snapshot(): Bitmap? {
        var picture: Bitmap? = null
        val done = CountDownLatch(1)
        onActivity { it.map!!.snapshot { bitmap -> picture = bitmap; done.countDown() } }
        return if (done.await(10, TimeUnit.SECONDS)) picture else null
    }

    /**
     * The direction the cone points to on the screen, degrees clockwise from the top, read from the pixels: the cone is the
     * only pale green near the dot (the dot itself is the full accent, the rim white, the map there empty).
     */
    private fun ActivityScenario<MainActivity>.coneAngle(): Double? {
        val picture = snapshot() ?: return null
        val centre = read { it.map!!.projection.toScreenLocation(here) }
        val ratio = picture.width.toFloat() / read { it.mapView!!.width }
        var sumX = 0.0
        var sumY = 0.0
        var count = 0
        val reach = (60 * TestSupport.instrumentation.targetContext.resources.displayMetrics.density * ratio).toInt()
        val cx = (centre.x * ratio).toInt()
        val cy = (centre.y * ratio).toInt()
        for (y in (cy - reach).coerceAtLeast(0)..(cy + reach).coerceAtMost(picture.height - 1)) {
            for (x in (cx - reach).coerceAtLeast(0)..(cx + reach).coerceAtMost(picture.width - 1)) {
                val c = picture.getPixel(x, y)
                val r = android.graphics.Color.red(c)
                val g = android.graphics.Color.green(c)
                if (g - r > 15 && g > 150) {
                    sumX += x - cx
                    sumY += y - cy
                    count++
                }
            }
        }
        if (count < 50) return null
        return (Math.toDegrees(atan2(sumX / count, -(sumY / count))) + 360) % 360
    }

    @Test fun theConePointsToTheSameCompassDirectionOnARotatedMap() {
        launch().use { scenario ->
            scenario.onActivity {
                it.map!!.moveCamera(CameraUpdateFactory.newLatLngZoom(here, 15.0))
                it.controller.dot.show(place(here.latitude, here.longitude), 90.0)
            }
            scenario.waitForDot()
            // (map turned to, heading) -> where the cone points on the screen: heading minus the map's turn.
            for ((bearing, heading) in listOf(0.0 to 90.0, 90.0 to 90.0, 90.0 to 0.0, 270.0 to 45.0, 180.0 to 350.0)) {
                scenario.onActivity {
                    val camera = it.map!!.cameraPosition
                    it.map!!.moveCamera(CameraUpdateFactory.newCameraPosition(CameraPosition.Builder(camera).bearing(bearing).build()))
                    it.controller.dot.show(place(here.latitude, here.longitude), heading)
                }
                val expected = ((heading - bearing) % 360 + 360) % 360
                var seen: Double? = null
                TestSupport.waitFor("the cone to point $expected degrees on the screen (map turned $bearing, heading $heading)", 20) {
                    seen = scenario.coneAngle()
                    seen?.let { angle -> Math.abs(((angle - expected + 540) % 360) - 180) < 12 } == true
                }
            }
        }
    }
}
