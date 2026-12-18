package de.zeibig.zerogrid.trail.sheet

import kotlin.math.roundToInt
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** How far the sheet is drawn up. */
enum class SheetStep { COLLAPSED, HALF, FULL }

/**
 * The tabs of the sheet at the full step. The tab of the settings is called "Optionen", so that
 * its word fits beside the others; its page keeps the title "Einstellungen". Stage 1 has two.
 */
enum class SheetTab(val title: String) {
    MAPS("Karten"),
    SETTINGS("Optionen"),
}

/** The pages below the overview of the options. */
enum class SettingsPage(val title: String) {
    CONNECTIONS("Verbindungen"),
    MAP_LOOK("Darstellung"),
    ABOUT("Über ZeroGrid"),
}

/** The heights of the steps, in dp, as on the iPhone (`SheetLayout`). */
object SheetLayout {
    const val COLLAPSED_HEIGHT = 132

    /** A little under half the screen. */
    fun halfHeight(screenHeight: Int): Int = (screenHeight * 0.45).roundToInt()

    /**
     * From the bottom of the screen to the lower edge of what stands above the sheet (the location
     * button), in dp. Up to the half step it rises with the sheet, above that it stays. The bar at the
     * bottom is counted like in the sheet's own heights.
     */
    fun bottomInset(step: SheetStep, screenHeight: Int, navigationBar: Int): Int = when (step) {
        SheetStep.COLLAPSED -> COLLAPSED_HEIGHT + 10 + navigationBar
        SheetStep.HALF, SheetStep.FULL -> halfHeight(screenHeight) + 10 + navigationBar
    }
}

/** Where the sheet stands and what it shows. The steps are set by dragging and by the buttons. */
class SheetModel {
    private val _step = MutableStateFlow(SheetStep.COLLAPSED)
    val step: StateFlow<SheetStep> = _step.asStateFlow()

    private val _tab = MutableStateFlow(SheetTab.MAPS)
    val tab: StateFlow<SheetTab> = _tab.asStateFlow()

    private val _settingsPath = MutableStateFlow<List<SettingsPage>>(emptyList())
    val settingsPath: StateFlow<List<SettingsPage>> = _settingsPath.asStateFlow()

    /** The sheet was dragged or snapped to [step]. */
    fun setStep(step: SheetStep) {
        _step.value = step
    }

    /** Draws the sheet up to [tab]; the settings show their overview. */
    fun open(tab: SheetTab) {
        _tab.value = tab
        if (tab == SheetTab.SETTINGS) _settingsPath.value = emptyList()
        _step.value = SheetStep.FULL
    }

    /** Draws the sheet up to the settings, at [page] or at the overview. */
    fun openSettings(page: SettingsPage?) {
        _tab.value = SheetTab.SETTINGS
        _settingsPath.value = listOfNotNull(page)
        _step.value = SheetStep.FULL
    }

    /** Pushes [page] on the path of the settings. */
    fun push(page: SettingsPage) {
        _settingsPath.value = _settingsPath.value + page
    }

    /** Lowers the sheet; the tab stays. */
    fun collapse() {
        _step.value = SheetStep.COLLAPSED
    }

    /** What comes before the sheet in the back gesture (the search); true if it took it. */
    var beforeBack: (() -> Boolean)? = null

    /**
     * The back gesture, the one place for all of it: first the search (card, list, field), then a
     * page of the options goes back to the overview, an open sheet goes down.
     * False at the lowest step with nothing open: the system closes the app.
     */
    fun back(): Boolean {
        if (beforeBack?.invoke() == true) return true
        if (_step.value == SheetStep.FULL && _tab.value == SheetTab.SETTINGS && _settingsPath.value.isNotEmpty()) {
            _settingsPath.value = _settingsPath.value.dropLast(1)
            return true
        }
        if (_step.value == SheetStep.COLLAPSED) return false
        _step.value = SheetStep.COLLAPSED
        return true
    }
}
