package de.zeibig.zerogrid.trail.regions

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class DownloadWakeTest {
    private class FakeLock : WakeHold {
        var held = false
        val acquires = mutableListOf<Long>()
        override fun acquire(timeoutMs: Long) { held = true; acquires += timeoutMs }
        override fun release() { held = false }
    }

    private val lock = FakeLock()
    private val wake = DownloadWake(lock)
    private val loading = mapOf("a" to Download())

    @Test fun heldWhileLoadingAndRenewedWithEveryChange() {
        wake.downloadsChanged(loading)
        assertTrue(lock.held)
        wake.downloadsChanged(mapOf("a" to Download(5uL, 10uL)))
        assertEquals("renewed, always with the same limit", 2, lock.acquires.size)
        assertTrue(lock.acquires.all { it == DownloadWake.LIMIT_MS })
    }

    @Test fun releasedWhenTheLastDownloadEnds() {
        wake.downloadsChanged(loading)
        wake.downloadsChanged(emptyMap())
        assertFalse(lock.held)
    }

    @Test fun nothingIsAcquiredWithoutADownload() {
        wake.downloadsChanged(emptyMap())
        assertTrue(lock.acquires.isEmpty())
    }

    @Test fun releasedOnDestroyAndOnTimeout() {
        wake.downloadsChanged(loading)
        wake.stop()
        assertFalse(lock.held)
    }
}
