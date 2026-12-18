package de.zeibig.zerogrid.trail

import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import android.view.accessibility.AccessibilityNodeInfo
import androidx.test.core.app.ActivityScenario
import java.io.File
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test

/**
 * A guard for the panel redrawing when an answer arrives. It has no compose test rule on purpose: the
 * rule's clock redraws on every sync and hid a panel that did not redraw by itself. Here only real
 * frames run, and the screen is read from outside through the accessibility tree (the panel's tags
 * are resource ids). Needs the package with its `search.sqlite`, as `SearchTest`.
 */
class SearchRedrawTest {
    private val packageDir = File("/data/local/tmp/isarwinkel-achensee")
    private val ui get() = TestSupport.instrumentation.uiAutomation

    /** The node with the resource id [id] (a test tag), found by walking the tree: Compose does not answer id queries. */
    private fun node(id: String): AccessibilityNodeInfo? {
        fun walk(from: AccessibilityNodeInfo?): AccessibilityNodeInfo? {
            from ?: return null
            if (from.viewIdResourceName == id) return from
            for (i in 0 until from.childCount) walk(from.getChild(i))?.let { return it }
            return null
        }
        return walk(ui.rootInActiveWindow)
    }

    private fun tap(x: Float, y: Float) {
        val down = SystemClock.uptimeMillis()
        for ((action, time) in listOf(MotionEvent.ACTION_DOWN to down, MotionEvent.ACTION_UP to down + 60)) {
            val event = MotionEvent.obtain(down, time, action, x, y, 0)
            event.source = InputDevice.SOURCE_TOUCHSCREEN
            TestSupport.instrumentation.sendPointerSync(event)
            event.recycle()
        }
    }

    @Test fun theListAppearsByItselfWhenTheAnswerArrives() {
        assumeTrue("the package with its search file is not on the device", File(packageDir, "search.sqlite").isFile)
        TestSupport.shell("settings put secure show_ime_with_hard_keyboard 1")
        TestSupport.app.restartForTest(AppStart.Options(resetData = true, importFixture = packageDir.path))
        ActivityScenario.launch<MainActivity>(TestSupport.launchIntent(47.68, 11.57, 13.0)).use { scenario ->
            TestSupport.waitFor("the search field on the screen", 60) { node("search-field") != null }
            val bounds = android.graphics.Rect().also { node("search-field")!!.getBoundsInScreen(it) }
            tap(bounds.exactCenterX(), bounds.exactCenterY())
            TestSupport.instrumentation.sendStringSync("Lenggries")
            TestSupport.waitFor("the first row of the list on the screen", 30) { node("search-hit-0") != null }
            var results = false
            scenario.onActivity { results = it.search.results.value?.hits?.isNotEmpty() == true }
            assertTrue("the search shows no results", results)
        }
    }
}
