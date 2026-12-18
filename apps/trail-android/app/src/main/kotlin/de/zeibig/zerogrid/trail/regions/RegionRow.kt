package de.zeibig.zerogrid.trail.regions

/** A note under the name of a region. */
enum class RegionMark(val text: String) {
    HIDDEN("ausgeblendet"),
    UPDATE_AVAILABLE("neuere Version verfügbar"),
}

enum class RegionAction { UPDATE, HIDE, UNHIDE, DELETE, LOAD, CANCEL }

/** What the row of a region shows: a note, a control in the row itself and the actions behind its tap. */
data class RegionRowView(val mark: RegionMark?, val inRow: RegionAction?, val actions: List<RegionAction>)

object RegionRow {
    /** A region on the phone. */
    fun installed(enabled: Boolean, updateAvailable: Boolean, downloading: Boolean): RegionRowView {
        val mark = when {
            !enabled -> RegionMark.HIDDEN
            updateAvailable -> RegionMark.UPDATE_AVAILABLE
            else -> null
        }
        if (downloading) return RegionRowView(mark, RegionAction.CANCEL, emptyList())
        val actions = buildList {
            if (updateAvailable) add(RegionAction.UPDATE)
            add(if (enabled) RegionAction.HIDE else RegionAction.UNHIDE)
            add(RegionAction.DELETE)
        }
        return RegionRowView(mark, null, actions)
    }

    /** A region Base or the server offers. */
    fun offered(downloading: Boolean): RegionRowView =
        RegionRowView(null, if (downloading) RegionAction.CANCEL else null, if (downloading) emptyList() else listOf(RegionAction.LOAD))
}
