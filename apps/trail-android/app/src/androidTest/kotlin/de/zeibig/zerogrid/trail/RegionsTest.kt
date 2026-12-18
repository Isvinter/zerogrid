package de.zeibig.zerogrid.trail

import android.Manifest
import android.app.NotificationManager
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.lifecycle.Lifecycle
import androidx.test.core.app.ActivityScenario
import de.zeibig.zerogrid.trail.sheet.SettingsPage
import de.zeibig.zerogrid.trail.sheet.SheetStep
import de.zeibig.zerogrid.trail.sheet.SheetTab
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test

/**
 * Loading and managing map packages, with real input, against the two `share-serve` that
 * `scripts/test.sh` starts on the PC: the fast one with `mini`, the throttled one (50 KiB/s) with
 * `mini-contours`. The emulator reaches the PC at 10.0.2.2. Killing the process in the middle
 * of a download cannot be done from inside the process; `scripts/kill-download-check.sh` does it.
 */
class RegionsTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val fast = "10.0.2.2:8766"
    private val slow = "10.0.2.2:8767"
    private val pkg get() = TestSupport.instrumentation.targetContext.packageName
    private val regions get() = (TestSupport.app.state.value as StartState.Ready).regions
    private val core get() = (TestSupport.app.state.value as StartState.Ready).host.core

    @Before fun allowNotifications() {
        // The question for it is not what is tested here; without it no dialog stands in the way.
        TestSupport.instrumentation.uiAutomation.grantRuntimePermission(pkg, Manifest.permission.POST_NOTIFICATIONS)
    }

    private fun <R> ActivityScenario<MainActivity>.read(block: (MainActivity) -> R): R {
        var result: R? = null
        onActivity { result = block(it) }
        @Suppress("UNCHECKED_CAST")
        return result as R
    }

    private fun exists(tag: String) = compose.onAllNodes(hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty()

    private fun waitForTag(tag: String, seconds: Int = 30) = TestSupport.waitFor("the node $tag", seconds) { exists(tag) }

    /** Starts without regions at [address] (stored in the core) and the screen up. */
    private fun launch(address: String?): ActivityScenario<MainActivity> {
        TestSupport.freshApp(null)
        address?.let { regions.setSource(it) }
        val scenario = ActivityScenario.launch<MainActivity>(TestSupport.launchIntent())
        TestSupport.waitFor("the first map to draw", 30) { scenario.read { it.controller.rendered.value } }
        return scenario
    }

    private fun load(id: String) {
        compose.onNodeWithTag("region-row-$id").performClick()
        compose.onNodeWithTag("region-load-$id").performClick()
    }

    private fun installed(id: String) = regions.installed.value.any { it.id == id } && regions.downloads.value.isEmpty()

    private fun notificationShown() = TestSupport.shellOutput("dumpsys notification --noredact").let {
        "Karte wird geladen" in it && "pkg=$pkg" in it
    }

    @Test fun loadShowsTheMap() {
        launch(fast).use { scenario ->
            // The empty map offers the way to the tab.
            waitForTag("map-load-maps")
            compose.onNodeWithTag("map-load-maps").performClick()
            TestSupport.waitFor("the tab", 5) { scenario.read { it.sheet.step.value == SheetStep.FULL && it.sheet.tab.value == SheetTab.MAPS } }
            waitForTag("region-row-mini")
            val loads = scenario.read { it.controller.styleLoads }
            load("mini")
            TestSupport.waitFor("the region to be installed", 60) { installed("mini") }
            // The map reads its regions anew and draws the new style.
            TestSupport.waitFor("the map to load the region", 30) { scenario.read { it.controller.styleLoads } > loads }
            TestSupport.waitFor("the style to draw", 30) { scenario.read { it.controller.rendered.value } }
            assertNotNull(core.overview().bounds)
            val camera = scenario.read { it.map!!.cameraPosition.target!! }
            assertTrue("camera at ${camera.latitude}, ${camera.longitude}", camera.longitude in 11.4..11.7 && camera.latitude in 47.5..47.65)
            // Nothing is offered that is on the phone.
            assertTrue(regions.offered.value.none { it.id == "mini" })
        }
    }

    @Test fun addressTypedOnThePageOffersTheRegion() {
        launch(null).use { scenario ->
            scenario.onActivity { it.sheet.openSettings(SettingsPage.CONNECTIONS) }
            waitForTag("base-type")
            compose.onNodeWithTag("base-type").performClick()
            compose.onNodeWithTag("address-field").performTextInput(fast)
            compose.onNodeWithTag("address-accept").performClick()
            // The tab reads what the page stored.
            compose.onNode(hasText("Karten") and hasAnyAncestor(hasTestTag("sheet-tabs"))).performClick()
            waitForTag("region-row-mini")
            assertEquals("http://$fast/", regions.source.value)
        }
    }

    @Test fun deleteAsksFirst() {
        launch(fast).use { scenario ->
            scenario.onActivity { it.sheet.open(SheetTab.MAPS) }
            waitForTag("region-row-mini")
            load("mini")
            TestSupport.waitFor("the region to be installed", 60) { installed("mini") }
            compose.onNodeWithTag("region-row-mini").performClick()
            compose.onNodeWithTag("region-delete-mini").performClick()
            waitForTag("region-delete-cancel")
            assertTrue("nothing is deleted before the answer", regions.installed.value.any { it.id == "mini" })
            compose.onNodeWithTag("region-delete-cancel").performClick()
            TestSupport.waitFor("the question to close", 5) { !exists("region-delete-cancel") }
            assertTrue(regions.installed.value.any { it.id == "mini" })
            compose.onNodeWithTag("region-row-mini").performClick()
            compose.onNodeWithTag("region-delete-mini").performClick()
            waitForTag("region-delete-confirm")
            compose.onNodeWithTag("region-delete-confirm").performClick()
            TestSupport.waitFor("the region to go", 30) { regions.installed.value.isEmpty() }
            assertTrue(core.overview().regions.isEmpty())
        }
    }

    @Test fun downloadGoesOnInTheBackground() {
        val manager = TestSupport.instrumentation.targetContext.getSystemService(NotificationManager::class.java)
        launch(slow).use { scenario ->
            scenario.onActivity { it.sheet.open(SheetTab.MAPS) }
            waitForTag("region-row-mini-contours")
            load("mini-contours")
            TestSupport.waitFor("the download to start", 30) { (regions.downloads.value["mini-contours"]?.done ?: 0uL) > 0uL }
            waitForTag("region-progress-mini-contours")
            TestSupport.waitFor("the notification", 20) { notificationShown() }
            assertEquals(NotificationManager.IMPORTANCE_LOW, manager.getNotificationChannel("downloads")!!.importance)
            // Home, then the screen is destroyed: the download belongs to the process.
            TestSupport.shell("input keyevent KEYCODE_HOME")
            TestSupport.waitFor("the app to leave the screen", 10) { scenario.state < Lifecycle.State.RESUMED }
            scenario.close()
            // The brief: still going after 10 s in the background (the slow server needs about 20 s for it).
            val atHome = regions.downloads.value["mini-contours"]!!.done
            val end = android.os.SystemClock.elapsedRealtime() + 10_000
            TestSupport.waitFor("10 seconds in the background", 30) { android.os.SystemClock.elapsedRealtime() >= end }
            val later = checkNotNull(regions.downloads.value["mini-contours"]) { "the download ended or stopped in the background" }
            assertTrue("no progress in the background: $atHome -> ${later.done}", later.done > atHome)
            assertTrue("the notification was gone", notificationShown())
            TestSupport.waitFor("the download to end in the background", 60) { installed("mini-contours") }
        }
        // The service ends with the last download, and its notification with it.
        TestSupport.waitFor("the notification to go", 20) { !notificationShown() }
        ActivityScenario.launch<MainActivity>(TestSupport.launchIntent()).use { scenario ->
            scenario.onActivity { it.sheet.open(SheetTab.MAPS) }
            waitForTag("region-row-mini-contours")
            assertFalse(exists("region-progress-mini-contours"))
            compose.onNodeWithTag("region-row-mini-contours").performClick()
            waitForTag("region-hide-mini-contours")
        }
    }
}
