package de.zeibig.zerogrid.trail

import android.Manifest
import android.content.pm.PackageManager
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ActivityScenario
import de.zeibig.zerogrid.trail.sheet.SettingsPage
import org.junit.Assert.assertEquals
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test

/** The page "Verbindungen" with real input: an address is typed, stored by the core and shown. */
class ConnectionsPageTest {
    @get:Rule val compose = createEmptyComposeRule()

    private val core get() = (TestSupport.app.state.value as StartState.Ready).host.core

    private fun open(): ActivityScenario<MainActivity> {
        TestSupport.freshApp(null)
        val scenario = ActivityScenario.launch<MainActivity>(TestSupport.launchIntent())
        scenario.onActivity { it.sheet.openSettings(SettingsPage.CONNECTIONS) }
        compose.waitUntil(10_000) { compose.onAllNodesWithTagExists("server-type") }
        return scenario
    }

    private fun androidx.compose.ui.test.junit4.ComposeTestRule.onAllNodesWithTagExists(tag: String) =
        onAllNodes(androidx.compose.ui.test.hasTestTag(tag)).fetchSemanticsNodes().isNotEmpty()

    @Test fun aTypedAddressIsStoredAndShown() {
        open().use {
            compose.onNodeWithTag("base-state").assertTextContains("○ nicht verbunden")
            compose.onNodeWithTag("base-type").performClick()
            // Without scheme and with spaces around it, as the iPhone takes it.
            compose.onNodeWithTag("address-field").performTextInput("  192.0.2.20:8765 ")
            compose.onNodeWithTag("address-accept").performClick()
            compose.waitUntil(10_000) { compose.onAllNodesWithTagExists("base-address") }
            compose.onNodeWithTag("base-address").assertTextContains("http://192.0.2.20:8765/")
            assertEquals("http://192.0.2.20:8765/", core.catalogSource())
            // Nothing listens there: the state says so once the catalog was tried.
            compose.waitUntil(30_000) {
                compose.onNodeWithTag("base-state").runCatching { assertTextContains("○ gerade nicht erreichbar") }.isSuccess
            }

            compose.onNodeWithTag("server-type").performClick()
            compose.onNodeWithTag("address-field").performTextInput("10.8.0.1:8770")
            compose.onNodeWithTag("address-accept").performClick()
            compose.waitUntil(10_000) { compose.onAllNodesWithTagExists("server-address") }
            assertEquals("http://10.8.0.1:8770/", core.serverSource())

            // Blank removes the server again.
            compose.onNodeWithTag("server-type").performClick()
            compose.onNodeWithTag("address-field").performTextClearance()
            compose.onNodeWithTag("address-accept").performClick()
            compose.waitUntil(10_000) { !compose.onAllNodesWithTagExists("server-address") }
            assertEquals("", core.serverSource())
        }
    }

    @Test fun withoutTheCameraPermissionTheScannerSaysSoAndTheAddressCanBeTyped() {
        val context = TestSupport.instrumentation.targetContext
        assumeTrue(
            "the camera was allowed before",
            context.checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED,
        )
        open().use {
            compose.onNodeWithTag("scan-open").performClick()
            // The test rule drives the effects of the page; the system dialog is asked for by one.
            compose.waitForIdle()
            TestSupport.clickInDialog(
                "com.android.permissioncontroller:id/permission_deny_button",
                "com.android.permissioncontroller:id/permission_deny_and_dont_ask_again_button",
            )
            compose.waitUntil(10_000) { compose.onAllNodesWithTagExists("scan-unavailable") }
            compose.onNodeWithTag("scan-unavailable")
                .assertTextContains("Kein Zugriff auf die Kamera", substring = true)
            compose.onNodeWithTag("scan-cancel").performClick()
            compose.waitUntil(10_000) { !compose.onAllNodesWithTagExists("scan-page") }
            compose.onNodeWithTag("base-type").performClick()
            compose.onNodeWithTag("address-field").assertExists()
        }
    }
}
