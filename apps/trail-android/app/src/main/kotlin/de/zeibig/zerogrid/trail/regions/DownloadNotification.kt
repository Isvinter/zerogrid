package de.zeibig.zerogrid.trail.regions

import de.zeibig.zerogrid.trail.Format

/** What the notification of a running download says. */
data class DownloadNotification(val title: String, val text: String, val percent: Int, val indeterminate: Boolean) {
    companion object {
        /** [name] gives the name of a region by its id. At least one download must run. */
        fun of(downloads: Map<String, Download>, name: (String) -> String): DownloadNotification {
            val ids = downloads.keys.sorted()
            val done = downloads.values.fold(0uL) { sum, it -> sum + it.done }
            val total = downloads.values.fold(0uL) { sum, it -> sum + it.total }
            val names = ids.joinToString(", ") { name(it) }
            // The size is unknown until the core has said it for every download.
            val known = downloads.values.all { it.total > 0uL }
            val text = if (known) "$names · ${Format.bytes(done)} von ${Format.bytes(total)}" else names
            val percent = if (known) minOf(done * 100uL / total, 100uL).toInt() else 0
            return DownloadNotification("Karte wird geladen", text, percent, indeterminate = !known)
        }
    }
}
