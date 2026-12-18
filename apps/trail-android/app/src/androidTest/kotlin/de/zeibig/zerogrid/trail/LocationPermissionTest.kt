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
 * The refused and the approximate permission, through the real dialog of the system. Revoking a
 * permission kills the app's process, so this cannot be done from inside the instrumentation: the
 * tests skip unless the app starts in the right state, and `scripts/test.sh` runs them on a fresh
 * install after `pm revoke`. The refused test needs an app that was never refused before: after two
 * refusals Android answers at once without a dialog.
 */
class LocationPermissionTest {
    @get:Rule val compose = createEmptyComposeRule()
    private val context get() = TestSupport.instrumentation.targetContext

    private fun has(permission: String) = context.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED

    private fun requestsPositions() = TestSupport.shellOutput("dumpsys location").lines().any {
        Regex("""^\s+\d+/${Regex.escape(context.packageName)}\S*/\S+ Request\[""").containsMatchIn(it)
    }

    private fun launch(): ActivityScenario<MainActivity> {
        TestSupport.freshApp("mini")
        val scenario = ActivityScenario.launch<MainActivity>(TestSupport.launchIntent(47.575, 11.55, 12.0))
        TestSupport.waitFor("the screen", 30) {
            runCatching { compose.onNodeWithTag("center-location").assertExists() }.isSuccess
        }
        return scenario
    }

    private fun tap() = compose.onNodeWithTag("center-location").performClick()

    /** Waits for the hint panel and returns its text. */
    private fun ActivityScenario<MainActivity>.hintAppears(): String {
        compose.waitUntil(15_000) { runCatching { compose.onNodeWithTag("location-hint").assertExists() }.isSuccess }
        assertFalse("nothing is shown on", read { it.position.locating.value })
        assertFalse("no GPS", requestsPositions())
        return read { it.position.hint.value!!.text }
    }

    private fun <R> ActivityScenario<MainActivity>.read(block: (MainActivity) -> R): R {
        var result: R? = null
        onActivity { result = block(it) }
        @Suppress("UNCHECKED_CAST")
        return result as R
    }

    private fun hasSettingsButton() = runCatching { compose.onNodeWithTag("location-settings").assertExists() }.isSuccess

    @Test fun refusedPermissionIsAskedForAgainUntilItIsRefusedForGood() {
        assumeTrue(
            "needs a fresh app without any location permission",
            !has(Manifest.permission.ACCESS_FINE_LOCATION) && !has(Manifest.permission.ACCESS_COARSE_LOCATION),
        )
        launch().use { scenario ->
            // First refusal: Android would ask again, so no way into the settings yet.
            tap()
            TestSupport.clickInDialog("com.android.permissioncontroller:id/permission_deny_button")
            scenario.hintAppears()
            assertFalse("no settings button after one refusal", hasSettingsButton())

            // The tap asks again: the dialog comes, and this refusal is for good.
            tap()
            // The second dialog offers "Don't allow" as "deny and don't ask again".
            TestSupport.clickInDialog("com.android.permissioncontroller:id/permission_deny_and_dont_ask_again_button")
            scenario.hintAppears()
            assertEquals(true, hasSettingsButton())

            // Now the system answers at once without a dialog; the hint with the settings comes again.
            scenario.onActivity { it.position.dismissHint() }
            compose.waitUntil(5_000) { !hasSettingsButton() }
            tap()
            scenario.hintAppears()
            assertEquals(true, hasSettingsButton())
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
        assumeTrue(
            "needs the app with the approximate position only",
            !has(Manifest.permission.ACCESS_FINE_LOCATION) && has(Manifest.permission.ACCESS_COARSE_LOCATION),
        )
        launch().use { scenario ->
            tap()
            assertEquals(
                "Trail braucht den genauen Standort – in den Einstellungen unter Standort „Genauer Standort“ einschalten.",
                scenario.hintAppears(),
            )
            assertEquals(true, hasSettingsButton())
        }
    }
}
