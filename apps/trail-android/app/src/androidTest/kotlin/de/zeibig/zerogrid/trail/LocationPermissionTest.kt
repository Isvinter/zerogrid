package de.zeibig.zerogrid.trail

import android.Manifest
import android.content.pm.PackageManager
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ActivityScenario
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test

/**
 * The refused and the approximate permission. Revoking a permission kills the app's process, so
 * this cannot be done from inside the instrumentation: the tests skip unless the app starts
 * without the exact position, and `scripts/test.sh` runs them after `pm revoke`.
 */
class LocationPermissionTest {
    @get:Rule val compose = createEmptyComposeRule()
    private val context get() = TestSupport.instrumentation.targetContext

    private fun has(permission: String) = context.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED

    private fun tapButtonAndSeeTheHint(expected: String): ActivityScenario<MainActivity> {
        TestSupport.freshApp("mini")
        // The dialog was shown and answered before, as it was in the situation under test.
        TestSupport.app.locationSource.markAsked()
        TestSupport.app.state.value.let { (it as StartState.Ready).location.permissionChanged() }
        val scenario = ActivityScenario.launch<MainActivity>(TestSupport.launchIntent(47.575, 11.55, 12.0))
        TestSupport.waitFor("the screen", 30) {
            runCatching { compose.onNodeWithTag("center-location").assertExists() }.isSuccess
        }
        compose.onNodeWithTag("center-location").performClick()
        compose.waitUntil(10_000) {
            runCatching { compose.onNodeWithTag("location-hint").assertExists() }.isSuccess
        }
        var text = ""
        scenario.onActivity { text = it.position.hint.value!!.text }
        assertEquals(expected, text)
        assertFalse("nothing is shown on", scenario.read { it.position.locating.value })
        assertFalse("no GPS", TestSupport.shellOutput("dumpsys location").lines().any {
            Regex("""^\s+\d+/${Regex.escape(context.packageName)}\S*/\S+ Request\[""").containsMatchIn(it)
        })
        return scenario
    }

    private fun <R> ActivityScenario<MainActivity>.read(block: (MainActivity) -> R): R {
        var result: R? = null
        onActivity { result = block(it) }
        @Suppress("UNCHECKED_CAST")
        return result as R
    }

    @Test fun refusedPermissionSaysSoAndOffersTheSettings() {
        assumeTrue("needs the app without any location permission", !has(Manifest.permission.ACCESS_FINE_LOCATION) && !has(Manifest.permission.ACCESS_COARSE_LOCATION))
        tapButtonAndSeeTheHint("Position nicht verfügbar – Standortzugriff in den Einstellungen erlauben.").use {
            compose.onNodeWithTag("location-settings").assertExists()
            compose.onNodeWithTag("location-settings").performClick()
            TestSupport.waitFor("the app's page in the settings", 15) {
                TestSupport.shellOutput("dumpsys activity activities").lines().any {
                    it.contains("ResumedActivity") && it.contains("settings", ignoreCase = true)
                }
            }
            TestSupport.shell("input keyevent KEYCODE_BACK")
        }
    }

    @Test fun approximatePermissionAsksForTheExactOne() {
        assumeTrue("needs the app with the approximate position only", !has(Manifest.permission.ACCESS_FINE_LOCATION) && has(Manifest.permission.ACCESS_COARSE_LOCATION))
        tapButtonAndSeeTheHint(
            "Trail braucht den genauen Standort – in den Einstellungen unter Standort „Genauer Standort“ einschalten.",
        ).use { compose.onNodeWithTag("location-settings").assertExists() }
    }
}
