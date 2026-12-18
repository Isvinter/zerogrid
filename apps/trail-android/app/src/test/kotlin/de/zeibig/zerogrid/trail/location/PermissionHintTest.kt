package de.zeibig.zerogrid.trail.location

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PermissionHintTest {
    private val refused = "Position nicht verfügbar – Standortzugriff in den Einstellungen erlauben."

    @Test fun grantedNeedsNoHint() {
        assertNull(permissionHint(LocationPermission.PRECISE, canAskAgain = false))
        assertNull(permissionHint(LocationPermission.PRECISE, canAskAgain = true))
    }

    /** "Nicht zulassen" once: Android still shows the dialog the next time, so no trip into the settings yet. */
    @Test fun refusedOnceCanBeAskedAgain() {
        assertEquals(LocationHint(refused, canOpenSettings = false), permissionHint(LocationPermission.NOT_ASKED, canAskAgain = true))
    }

    /** Refused for good, or the system answered at once without a dialog: only the settings help. */
    @Test fun refusedForGoodSendsToTheSettings() {
        assertEquals(LocationHint(refused, canOpenSettings = true), permissionHint(LocationPermission.NOT_ASKED, canAskAgain = false))
    }

    @Test fun approximateAlwaysSendsToTheSettings() {
        for (again in listOf(true, false)) {
            assertEquals(
                LocationHint(LocationService.APPROXIMATE_HINT, canOpenSettings = true),
                permissionHint(LocationPermission.APPROXIMATE, canAskAgain = again),
            )
        }
    }
}
