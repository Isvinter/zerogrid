package de.zeibig.zerogrid.trail

import androidx.compose.ui.test.click
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.percentOffset
import androidx.test.core.app.ActivityScenario
import de.zeibig.zerogrid.trail.map.MapBase
import de.zeibig.zerogrid.trail.sheet.SettingsPage
import de.zeibig.zerogrid.trail.sheet.SheetStep
import de.zeibig.zerogrid.trail.sheet.SheetTab
import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.maplibre.android.camera.CameraPosition

/**
 * The main screen with real input: taps and swipes go through the window, as a finger's do.
 * The map is the one MapLibre makes; what it draws is read back from its style.
 * `processDeathKeepsCamera` needs a process that dies for real, which the instrumentation
 * cannot be (it lives in the app's process); `scripts/process-death-check.sh` does it.
 */
class MapScreenTest {
    @get:Rule val compose = createEmptyComposeRule()

    private fun <R> ActivityScenario<MainActivity>.read(block: (MainActivity) -> R): R {
        var result: R? = null
        onActivity { result = block(it) }
        @Suppress("UNCHECKED_CAST")
        return result as R
    }

    /** Launches and waits until the first style is drawn completely. */
    private fun launch(lat: Double? = 47.575, lon: Double? = 11.55, zoom: Double? = 12.0): ActivityScenario<MainActivity> {
        val scenario = ActivityScenario.launch<MainActivity>(TestSupport.launchIntent(lat, lon, zoom))
        TestSupport.waitFor("the first map to draw completely", 30) {
            scenario.read { it.runCatching { controller.rendered.value }.getOrDefault(false) }
        }
        return scenario
    }

    private fun ActivityScenario<MainActivity>.camera(): CameraPosition = read { it.map!!.cameraPosition }

    /** Waits for the style that [action] causes to be loaded and drawn. */
    private fun ActivityScenario<MainActivity>.afterStyleChange(action: () -> Unit) {
        val before = read { it.controller.styleLoads }
        action()
        TestSupport.waitFor("a new style to load", 20) { read { it.controller.styleLoads } > before }
        TestSupport.waitFor("the new style to draw", 20) { read { it.controller.rendered.value } }
    }

    private fun openHalf() {
        compose.onNodeWithTag("sheet-handle").performClick()
    }

    @Test fun summerToWinterShowsSlope() {
        TestSupport.freshApp("mini")
        launch().use { scenario ->
            assertNull("no slope in the summer map", scenario.read { it.controller.slopeOpacityOnMap() })
            openHalf()
            TestSupport.waitFor("the half step", 5) { scenario.read { it.sheet.step.value } == SheetStep.HALF }
            scenario.afterStyleChange { compose.onNodeWithText("Winter").performClick() }
            assertEquals(MapBase.WINTER, scenario.read { it.controller.base.value })
            assertEquals(0.6, scenario.read { it.controller.slopeOpacityOnMap() }!!, 0.001)
            // Dragging the slider moves the map live, without a new style.
            val loads = scenario.read { it.controller.styleLoads }
            compose.onNodeWithTag("slope-opacity").performTouchInput { click(percentOffset(0.25f, 0.5f)) }
            TestSupport.waitFor("the slope to change", 10) { scenario.read { it.controller.slopeOpacityOnMap()!! } < 0.45 }
            val chosen = scenario.read { it.controller.slopeOpacity.value }
            assertEquals(chosen, scenario.read { it.controller.slopeOpacityOnMap()!! }, 0.001)
            assertEquals(loads, scenario.read { it.controller.styleLoads })
            // Back to summer and again: the value is set once more on the new style.
            scenario.afterStyleChange { compose.onNodeWithText("Sommer").performClick() }
            assertNull(scenario.read { it.controller.slopeOpacityOnMap() })
            scenario.afterStyleChange { compose.onNodeWithText("Winter").performClick() }
            assertEquals(chosen, scenario.read { it.controller.slopeOpacityOnMap()!! }, 0.001)
        }
    }

    @Test fun darkKeepsTheCamera() {
        TestSupport.freshApp("mini")
        launch().use { scenario ->
            val before = scenario.camera()
            openHalf()
            TestSupport.waitFor("the half step", 5) { scenario.read { it.sheet.step.value } == SheetStep.HALF }
            scenario.afterStyleChange { compose.onNodeWithText("Dunkel").performClick() }
            assertTrue(scenario.read { it.controller.dark.value })
            val after = scenario.camera()
            assertEquals(before.target!!.latitude, after.target!!.latitude, 1e-6)
            assertEquals(before.target!!.longitude, after.target!!.longitude, 1e-6)
            assertEquals(before.zoom, after.zoom, 1e-6)
            // The relief starts off in the dark map; the slider brings it.
            assertEquals(false, scenario.read { it.controller.reliefVisibleOnMap() })
            compose.onNodeWithTag("relief-strength").performTouchInput { click(percentOffset(0.7f, 0.5f)) }
            TestSupport.waitFor("the relief to show", 10) { scenario.read { it.controller.reliefVisibleOnMap() } }
            // The look is remembered across starts, the slope is not.
            scenario.afterStyleChange { compose.onNodeWithText("Hell").performClick() }
            // The light styles keep their own relief; the look does not touch it.
            scenario.afterStyleChange { compose.onNodeWithText("Dunkel").performClick() }
            assertEquals("the relief value stayed", true, scenario.read { it.controller.reliefVisibleOnMap() })
            val prefs = TestSupport.app.getSharedPreferences("map", 0)
            assertTrue(prefs.getBoolean("map.dark", false))
            assertTrue(prefs.getFloat("map.reliefStrength", 0f) > 0.3f)
            scenario.afterStyleChange { compose.onNodeWithText("Hell").performClick() }
        }
    }

    @Test fun contoursShowWithFixture() {
        TestSupport.freshApp("mini-contours")
        launch(lat = null, lon = null, zoom = 13.0).use { scenario ->
            TestSupport.waitFor("contour lines on the map", 20) { scenario.read { it.controller.contoursOnMap() } > 0 }
        }
    }

    @Test fun stateSurvivesRecreation() {
        TestSupport.freshApp("mini")
        launch().use { scenario ->
            val coreBefore = TestSupport.app.state.value
            // A finger moves the map, above the collapsed sheet.
            val origin = IntArray(2)
            val size = scenario.read { it.mapView!!.getLocationOnScreen(origin); it.mapView!!.width to it.mapView!!.height }
            val x = origin[0] + size.first / 2f
            val y = origin[1] + size.second * 0.4f
            val start = scenario.camera()
            TestSupport.swipe(x, y, x - 220f, y + 160f)
            TestSupport.waitFor("the map to follow the finger", 10) {
                scenario.camera().target!!.let { abs(it.latitude - start.target!!.latitude) > 1e-4 }
            }
            // Idle, so that nothing moves while it is read.
            TestSupport.waitFor("the camera to rest", 10) {
                val first = scenario.camera(); Thread.sleep(200); first == scenario.camera()
            }
            compose.onNodeWithText("Optionen").performClick()
            TestSupport.waitFor("the full step", 5) { scenario.read { it.sheet.step.value } == SheetStep.FULL }
            compose.onNodeWithTag("settings-mapLook").performClick()
            TestSupport.waitFor("the page Darstellung", 5) { scenario.read { it.sheet.settingsPath.value } == listOf(SettingsPage.MAP_LOOK) }
            val moved = scenario.camera()

            scenario.recreate()
            TestSupport.waitFor("the map of the new screen", 30) {
                scenario.read { it.runCatching { map != null && controller.rendered.value }.getOrDefault(false) }
            }
            val after = scenario.camera()
            assertEquals(moved.target!!.latitude, after.target!!.latitude, 1e-4)
            assertEquals(moved.target!!.longitude, after.target!!.longitude, 1e-4)
            assertEquals(moved.zoom, after.zoom, 1e-3)
            assertEquals(SheetStep.FULL, scenario.read { it.sheet.step.value })
            assertEquals(SheetTab.SETTINGS, scenario.read { it.sheet.tab.value })
            assertEquals(listOf(SettingsPage.MAP_LOOK), scenario.read { it.sheet.settingsPath.value })
            assertSame("the core is not opened a second time", coreBefore, TestSupport.app.state.value)
            // Down with the back gesture, page by page.
            compose.onNodeWithTag("settings-back").performClick()
            TestSupport.waitFor("the overview", 5) { scenario.read { it.sheet.settingsPath.value }.isEmpty() }
        }
    }

    @Test fun theSheetCatchesTouchesOnItsEmptyParts() {
        TestSupport.freshApp("mini")
        launch().use { scenario ->
            val before = scenario.camera()
            // The empty strip under "Karten" and "Optionen" in the collapsed step, and the area at its bottom.
            val bounds = compose.onNodeWithTag("sheet").fetchSemanticsNode().boundsInWindow
            val x = bounds.center.x
            for (y in listOf(bounds.bottom - 70f, bounds.bottom - 20f)) {
                TestSupport.swipe(x - 200f, y, x + 200f, y)
                TestSupport.swipe(x, y, x, y - 40f)
            }
            Thread.sleep(500)
            val after = scenario.camera()
            assertEquals(before.target!!.latitude, after.target!!.latitude, 1e-9)
            assertEquals(before.target!!.longitude, after.target!!.longitude, 1e-9)
            assertEquals(before.zoom, after.zoom, 1e-9)
        }
    }

    @Test fun recreationWhileAStyleLoadsLeavesAWorkingMap() {
        TestSupport.freshApp("mini")
        launch().use { scenario ->
            val loads = scenario.read { it.controller.styleLoads }
            // The style for the dark map is made off the main thread; the screen goes away meanwhile.
            scenario.onActivity { it.controller.setDark(true) }
            scenario.recreate()
            TestSupport.waitFor("the map of the new screen", 30) {
                scenario.read { it.runCatching { map != null && controller.styleLoads > loads && controller.rendered.value }.getOrDefault(false) }
            }
            assertTrue(scenario.read { it.controller.dark.value })
            assertEquals(0, scenario.read { it.controller.loadFailures })
            assertNull(scenario.read { it.controller.message.value })
        }
    }

    @Test fun backGestureWalksTheSheetDown() {
        TestSupport.freshApp("mini")
        launch().use { scenario ->
            scenario.onActivity { it.sheet.openSettings(SettingsPage.ABOUT) }
            compose.onNodeWithText("Kartendaten").assertExists()
            compose.onNodeWithText("Geräteprüfung").assertExists()
            scenario.onActivity { it.onBackPressedDispatcher.onBackPressed() }
            TestSupport.waitFor("the overview", 5) { scenario.read { it.sheet.settingsPath.value }.isEmpty() }
            scenario.onActivity { it.onBackPressedDispatcher.onBackPressed() }
            TestSupport.waitFor("the collapsed sheet", 5) { scenario.read { it.sheet.step.value } == SheetStep.COLLAPSED }
        }
    }

    @Test fun failedStartShowsItsReason() {
        try {
            TestSupport.app.restartForTest(AppStart.Options(resetData = true, importFixture = "/nonexistent/region"))
            val failed = TestSupport.app.state.value
            assertTrue("state: $failed", failed is StartState.Failed)
            assertTrue((failed as StartState.Failed).message.startsWith("Der Start ist fehlgeschlagen: "))
            ActivityScenario.launch<MainActivity>(TestSupport.launchIntent()).use {
                compose.onNodeWithTag("start-failed").assertExists()
                compose.onNodeWithText(failed.message).assertExists()
            }
        } finally {
            TestSupport.freshApp("mini")
        }
        assertNotNull(TestSupport.app.state.value as? StartState.Ready)
    }
}
