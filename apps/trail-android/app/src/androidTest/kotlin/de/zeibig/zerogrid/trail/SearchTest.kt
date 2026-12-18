package de.zeibig.zerogrid.trail

import android.graphics.PointF
import android.os.SystemClock
import android.view.MotionEvent
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.ViewCompat
import androidx.test.core.app.ActivityScenario
import de.zeibig.zerogrid.trail.search.SearchOverlay
import de.zeibig.zerogrid.trail.sheet.SheetStep
import de.zeibig.zerogrid.trail.sheet.SheetTab
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.maplibre.android.geometry.LatLng

/**
 * The offline search of the real package `isarwinkel-achensee` (in /data/local/tmp, pushed by
 * `scripts/test.sh`; skipped without it or without its `search.sqlite`, which `scripts/build-region.sh isarwinkel-achensee --steps osm,search,manifest` adds): real text in the real field, real taps on the rows and on the dots.
 */
class SearchTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val packageDir = File("/data/local/tmp/isarwinkel-achensee")

    private fun <R> ActivityScenario<MainActivity>.read(block: (MainActivity) -> R): R {
        var result: R? = null
        onActivity { result = block(it) }
        @Suppress("UNCHECKED_CAST")
        return result as R
    }

    private fun launch(): ActivityScenario<MainActivity> {
        assumeTrue("the package with its search file is not on the device", File(packageDir, "search.sqlite").isFile)
        // The soft keyboard shows even though the emulator has a hardware keyboard.
        TestSupport.shell("settings put secure show_ime_with_hard_keyboard 1")
        TestSupport.app.restartForTest(AppStart.Options(resetData = true, importFixture = packageDir.path))
        TestSupport.app.look.setDark(false)
        TestSupport.app.look.reliefStrength.value = 0.0
        TestSupport.app.look.saveRelief()
        val scenario = ActivityScenario.launch<MainActivity>(TestSupport.launchIntent(47.68, 11.57, 13.0))
        TestSupport.waitFor("the first map to draw completely", 60) {
            scenario.read { it.runCatching { controller.rendered.value }.getOrDefault(false) }
        }
        return scenario
    }

    private fun ActivityScenario<MainActivity>.camera() = read { it.map!!.cameraPosition }

    /** Waits until the camera has stopped. */
    private fun ActivityScenario<MainActivity>.rest() = TestSupport.waitFor("the camera to rest", 10) {
        val first = camera(); Thread.sleep(300); first == camera()
    }

    /** A real tap at a place of the screen. */
    private fun tap(x: Float, y: Float) {
        val down = SystemClock.uptimeMillis()
        for ((action, time) in listOf(MotionEvent.ACTION_DOWN to down, MotionEvent.ACTION_UP to down + 60)) {
            val event = MotionEvent.obtain(down, time, action, x, y, 0)
            event.source = android.view.InputDevice.SOURCE_TOUCHSCREEN
            TestSupport.instrumentation.sendPointerSync(event)
            event.recycle()
        }
    }

    /** A real finger on the middle of the node with [tag], where the screen shows it. */
    private fun tapTag(tag: String) {
        val bounds = compose.onNodeWithTag(tag).fetchSemanticsNode().boundsInRoot
        tap(bounds.center.x, bounds.center.y)
    }

    /** The real BACK key; the system routes it to the keyboard first, then to the screen. */
    private fun pressBack() = TestSupport.instrumentation.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)

    private fun typeInField(text: String) {
        tapTag("search-field")
        TestSupport.instrumentation.sendStringSync(text)
    }

    /** Where the screen is free: below the panel, above the sheet. */
    private fun freeBand(): Pair<Float, Float> {
        val panel = compose.onNodeWithTag("search-panel").fetchSemanticsNode().boundsInRoot
        val sheet = compose.onNodeWithTag("sheet").fetchSemanticsNode().boundsInRoot
        return panel.bottom to sheet.top
    }

    private fun ActivityScenario<MainActivity>.screenOf(lat: Double, lon: Double): PointF = read {
        it.map!!.projection.toScreenLocation(LatLng(lat, lon)).let { p -> PointF(p.x, p.y) }
    }

    /** The answer is in and its first row is on the screen. */
    private fun waitForList(scenario: ActivityScenario<MainActivity>) {
        TestSupport.waitFor("hits", 20) { scenario.read { it.search.results.value?.hits?.isNotEmpty() == true } }
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("search-hit-0").fetchSemanticsNodes().isNotEmpty() }
    }

    @Test fun lenggriesIsFoundShownInTheFreePartAndBackRestoresTheView() {
        launch().use { scenario ->
            typeInField("Lenggries")
            waitForList(scenario)
            compose.onNodeWithTag("search-hit-0").assertExists()
            // The keyboard is open and covers neither the list nor the sheet's place.
            TestSupport.waitFor("the keyboard", 10) {
                scenario.read { ViewCompat.getRootWindowInsets(it.window.decorView)?.isVisible(WindowInsetsCompat.Type.ime()) == true }
            }
            val keyboardTop = scenario.read {
                it.window.decorView.height - ViewCompat.getRootWindowInsets(it.window.decorView)!!.getInsets(WindowInsetsCompat.Type.ime()).bottom
            }
            val list = compose.onNodeWithTag("search-list").fetchSemanticsNode().boundsInRoot
            assertTrue("the list ends above the keyboard (${list.bottom} < $keyboardTop)", list.bottom <= keyboardTop)
            assertEquals("the sheet did not jump", SheetStep.COLLAPSED, scenario.read { it.sheet.step.value })

            val overview = scenario.camera()
            val hit = scenario.read { it.search.results.value!!.hits[0] }
            tapTag("search-hit-0")
            TestSupport.waitFor("the card", 10) { scenario.read { it.search.selected.value } != null }
            compose.waitForIdle()
            compose.onNodeWithTag("search-card-title").assertExists()
            scenario.rest()
            val (top, bottom) = freeBand()
            val at = scenario.screenOf(hit.lat, hit.lon)
            val width = scenario.read { it.mapView!!.width }
            assertTrue("the result is in the free part: y=${at.y} in $top..$bottom", at.y in top..bottom)
            assertTrue("and inside the width: x=${at.x}", at.x in 0f..width.toFloat())
            assertNotNull("the chosen dot is on the map", scenario.read { it.controller.search.onMap.takeIf { on -> on } })

            tapTag("search-back")
            TestSupport.waitFor("the list again", 10) { scenario.read { it.search.selected.value == null && it.search.showsList } }
            scenario.rest()
            val after = scenario.camera()
            assertEquals(overview.target!!.latitude, after.target!!.latitude, 1e-4)
            assertEquals(overview.target!!.longitude, after.target!!.longitude, 1e-4)
            assertEquals(overview.zoom, after.zoom, 1e-3)
            assertEquals("Lenggries", scenario.read { it.search.text.value })
            compose.onNodeWithTag("search-hit-0").assertExists()
        }
    }

    @Test fun categoryShowsDotsAndADotIsTappable() {
        launch().use { scenario ->
            tapTag("search-field")
            compose.waitForIdle()
            tapTag("search-category-lodging")
            TestSupport.waitFor("dots", 20) { scenario.read { it.controller.search.dotCount > 0 } }
            scenario.rest()
            // The map really draws them.
            val drawn = scenario.read { activity ->
                val map = activity.map!!
                map.queryRenderedFeatures(
                    android.graphics.RectF(0f, 0f, activity.mapView!!.width.toFloat(), activity.mapView!!.height.toFloat()),
                    SearchOverlay.DOTS,
                ).size
            }
            assertTrue("dots drawn: $drawn", drawn > 0)
            // A real finger on a dot that lies in the free part chooses it.
            val (top, bottom) = freeBand()
            val width = scenario.read { it.mapView!!.width }
            val hits = scenario.read { it.search.results.value!!.hits }
            val index = hits.indices.first { i ->
                val at = scenario.screenOf(hits[i].lat, hits[i].lon)
                at.y in (top + 20)..(bottom - 20) && at.x in 20f..(width - 20f)
            }
            val at = scenario.screenOf(hits[index].lat, hits[index].lon)
            tap(at.x, at.y)
            TestSupport.waitFor("the tapped dot to be chosen", 10) { scenario.read { it.search.selected.value } != null }
            assertEquals(hits[index].name, scenario.read { it.search.selected.value!!.name })
        }
    }

    @Test fun backGoesResultListClosedThenSheet() {
        launch().use { scenario ->
            typeInField("Lenggries")
            waitForList(scenario)
            tapTag("search-hit-0")
            TestSupport.waitFor("the card", 10) { scenario.read { it.search.selected.value } != null }
            scenario.read { it.sheet.open(SheetTab.MAPS) }
            TestSupport.waitFor("the sheet up", 10) { scenario.read { it.sheet.step.value } == SheetStep.FULL }
            fun back() = pressBack()
            back()
            TestSupport.waitFor("back to the list", 5) { scenario.read { it.search.selected.value == null && it.search.showsList } }
            assertEquals(SheetStep.FULL, scenario.read { it.sheet.step.value })
            back()
            TestSupport.waitFor("the search closed", 5) { scenario.read { !it.search.inUse } }
            assertEquals(SheetStep.FULL, scenario.read { it.sheet.step.value })
            assertEquals("", scenario.read { it.search.text.value })
            back()
            TestSupport.waitFor("the sheet down", 5) { scenario.read { it.sheet.step.value } == SheetStep.COLLAPSED }
        }
    }

    @Test fun tappingTheMapPutsTheKeyboardAway() {
        launch().use { scenario ->
            tapTag("search-field")
            TestSupport.waitFor("the keyboard", 10) {
                scenario.read { ViewCompat.getRootWindowInsets(it.window.decorView)?.isVisible(WindowInsetsCompat.Type.ime()) == true }
            }
            val (top, bottom) = freeBand()
            val width = scenario.read { it.mapView!!.width }
            tap(width / 2f, (top + bottom) / 2f + 200f)
            TestSupport.waitFor("the keyboard to go", 10) {
                scenario.read { ViewCompat.getRootWindowInsets(it.window.decorView)?.isVisible(WindowInsetsCompat.Type.ime()) == false }
            }
        }
    }

    @Test fun recreationWithTheSearchOpenKeepsItAndDoesNotCrash() {
        launch().use { scenario ->
            typeInField("Lenggries")
            waitForList(scenario)
            tapTag("search-hit-0")
            TestSupport.waitFor("the card", 10) { scenario.read { it.search.selected.value } != null }
            val chosen = scenario.read { it.search.selected.value!! }
            scenario.rest()
            scenario.recreate()
            TestSupport.waitFor("the map of the new screen", 30) {
                scenario.read { it.runCatching { map != null && controller.rendered.value }.getOrDefault(false) }
            }
            // The state lives in the screen's model: text, hits and the chosen hit stay, and the dots are drawn again.
            assertEquals("Lenggries", scenario.read { it.search.text.value })
            assertEquals(chosen, scenario.read { it.search.selected.value })
            TestSupport.waitFor("the dots in the new style", 20) { scenario.read { it.controller.search.onMap } }
            compose.onNodeWithTag("search-card-title").assertExists()
            tapTag("search-back")
            TestSupport.waitFor("the list", 10) { scenario.read { it.search.showsList } }
            assertNull(scenario.read { it.search.selected.value })
        }
    }

    @Test fun aRaisedSheetGoesDownAndTheChosenHitStaysInTheFreePart() {
        launch().use { scenario ->
            scenario.read { it.sheet.setStep(SheetStep.HALF) }
            typeInField("Lenggries")
            waitForList(scenario)
            TestSupport.waitFor("the sheet down for the open search", 10) { scenario.read { it.sheet.step.value } == SheetStep.COLLAPSED }
            scenario.read { it.sheet.setStep(SheetStep.HALF) }
            val hit = scenario.read { it.search.results.value!!.hits[0] }
            tapTag("search-hit-0")
            TestSupport.waitFor("the card", 10) { scenario.read { it.search.selected.value } != null }
            TestSupport.waitFor("the sheet down for the chosen hit", 10) { scenario.read { it.sheet.step.value } == SheetStep.COLLAPSED }
            scenario.rest()
            val (top, bottom) = freeBand()
            val at = scenario.screenOf(hit.lat, hit.lon)
            assertTrue("the hit is in the free part: y=${at.y} in $top..$bottom", at.y in top..bottom)
        }
    }
}
