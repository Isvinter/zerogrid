package de.zeibig.zerogrid.trail.regions

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class DownloadNotificationTest {
    private val names = mapOf("a" to "Isarwinkel", "b" to "Südtirol")

    @Test fun oneDownloadSaysHowFarItIs() {
        val shown = DownloadNotification.of(mapOf("a" to Download(412_000_000uL, 1_200_000_000uL))) { names.getValue(it) }
        assertEquals("Karte wird geladen", shown.title)
        assertEquals("Isarwinkel · 412 MB von 1,2 GB", shown.text)
        assertEquals(34, shown.percent)
        assertEquals(false, shown.indeterminate)
    }

    @Test fun anUnknownSizeShowsNoPercent() {
        val shown = DownloadNotification.of(mapOf("a" to Download())) { names.getValue(it) }
        assertTrue(shown.indeterminate)
        assertEquals("Isarwinkel", shown.text)
    }

    @Test fun severalAreSummedUp() {
        val shown = DownloadNotification.of(
            mapOf("b" to Download(500uL, 1000uL), "a" to Download(1500uL, 3000uL)),
        ) { names.getValue(it) }
        assertEquals("Isarwinkel, Südtirol · 2 KB von 4 KB", shown.text)
        assertEquals(50, shown.percent)
    }
}
