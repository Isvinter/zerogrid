package de.zeibig.zerogrid.trail.regions

import org.junit.Assert.assertEquals
import org.junit.Test

class RegionRowTest {
    @Test fun installed() {
        assertEquals(
            RegionRowView(null, null, listOf(RegionAction.HIDE, RegionAction.DELETE)),
            RegionRow.installed(enabled = true, updateAvailable = false, downloading = false),
        )
        assertEquals(
            RegionRowView(RegionMark.HIDDEN, null, listOf(RegionAction.UPDATE, RegionAction.UNHIDE, RegionAction.DELETE)),
            RegionRow.installed(enabled = false, updateAvailable = true, downloading = false),
        )
        assertEquals(RegionMark.UPDATE_AVAILABLE, RegionRow.installed(enabled = true, updateAvailable = true, downloading = false).mark)
    }

    @Test fun installedWhileDownloading() {
        assertEquals(
            RegionRowView(RegionMark.UPDATE_AVAILABLE, RegionAction.CANCEL, emptyList()),
            RegionRow.installed(enabled = true, updateAvailable = true, downloading = true),
        )
    }

    @Test fun offered() {
        assertEquals(listOf(RegionAction.LOAD), RegionRow.offered(downloading = false).actions)
        assertEquals(RegionRowView(null, RegionAction.CANCEL, emptyList()), RegionRow.offered(downloading = true))
    }

    @Test fun markTexts() {
        assertEquals("ausgeblendet", RegionMark.HIDDEN.text)
        assertEquals("neuere Version verfügbar", RegionMark.UPDATE_AVAILABLE.text)
    }
}
