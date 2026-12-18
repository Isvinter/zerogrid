package de.zeibig.zerogrid.trail.regions

/** What the wake lock offers; the seam where a test stands in for the PowerManager. */
interface WakeHold {
    /** Holds the CPU awake for at most [timeoutMs]; again while held restarts the time. */
    fun acquire(timeoutMs: Long)
    fun release()
}

/**
 * Keeps the CPU awake while a map package loads, with the screen locked. The hold always has a
 * time limit that every report of the download renews, so that a release that gets lost cannot
 * keep the CPU awake for long.
 */
class DownloadWake(private val lock: WakeHold) {
    private var held = false

    /** The running downloads changed: hold (again) while any loads, let go when none does. */
    fun downloadsChanged(downloads: Map<String, Download>) {
        if (downloads.isEmpty()) {
            stop()
        } else {
            lock.acquire(LIMIT_MS)
            held = true
        }
    }

    /** Lets go, whatever the reason: no download left, Android's timeout, the service ends. */
    fun stop() {
        if (!held) return
        held = false
        lock.release()
    }

    companion object {
        /** Longer than a pause between two reports of the core, short enough not to matter if a release is lost. */
        const val LIMIT_MS = 2 * 60_000L
    }
}
