package de.zeibig.zerogrid.trail.map

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** What of the look outlives the app: "Dunkel" and "Relief". The slope shading does not. */
interface LookStore {
    var dark: Boolean
    var reliefStrength: Double
}

/** The layers of a loaded style that the look touches; the map's implementation wraps MapLibre's. */
interface LookLayers {
    /** The layer with this id is there. */
    fun has(id: String): Boolean
    fun setVisible(id: String, visible: Boolean)
    fun setRasterOpacity(id: String, opacity: Double)
    fun setHillshadeExaggeration(id: String, exaggeration: Double)
}

/**
 * The look of the map beside its base: the dark theme, how strongly the relief shows in it and
 * how strongly the winter map shades the slope. Kept across style changes and set again after
 * each, because a style starts with its own values.
 */
class MapLook(private val store: LookStore) {
    private val _dark = MutableStateFlow(store.dark)
    val dark: StateFlow<Boolean> = _dark.asStateFlow()

    /** How strongly the slope shading of the winter map shows, 0…1. */
    val slopeOpacity = MutableStateFlow(DEFAULT_SLOPE)

    /** How strongly the dark map shades the terrain, 0…1; at 0 it is not drawn at all. */
    val reliefStrength = MutableStateFlow(store.reliefStrength)

    fun setDark(dark: Boolean) {
        _dark.value = dark
        store.dark = dark
    }

    /** Remembers the slider's value; call [apply] to show it. */
    fun setRelief(strength: Double) {
        reliefStrength.value = strength
        store.reliefStrength = strength
    }

    /** Gives a loaded style the slope and the relief as the sliders stand. */
    fun apply(layers: LookLayers) {
        applySlope(layers)
        applyRelief(layers)
    }

    fun applySlope(layers: LookLayers) {
        if (layers.has(SLOPE_LAYER)) layers.setRasterOpacity(SLOPE_LAYER, slopeOpacity.value)
    }

    /** Only the dark map has a relief to set; the light styles keep their own. */
    fun applyRelief(layers: LookLayers) {
        if (!_dark.value || !layers.has(RELIEF_LAYER)) return
        val strength = reliefStrength.value
        layers.setVisible(RELIEF_LAYER, strength > 0)
        if (strength > 0) layers.setHillshadeExaggeration(RELIEF_LAYER, exaggeration(strength))
    }

    companion object {
        const val DEFAULT_SLOPE = 0.6
        const val SLOPE_LAYER = "slope"
        /** The layer of the relief, as `RELIEF_LAYERS` in core-maps; contour lines do not depend on it. */
        const val RELIEF_LAYER = "hillshade"

        fun exaggeration(strength: Double): Double = 0.15 + 0.65 * strength
    }
}

/** Where the camera starts and when it jumps; plain numbers, so that it can be tested. */
object MapCamera {
    const val MAX_ZOOM = 19.0
    const val START_ZOOM = 11.0

    /** Where the map starts while no region is installed (as on the desktop). */
    const val FALLBACK_LAT = 47.68
    const val FALLBACK_LON = 11.57

    /** The middle of west, south, east, north as latitude and longitude; null without bounds. */
    fun centre(bounds: List<Double>?): Pair<Double, Double>? =
        bounds?.takeIf { it.size == 4 }?.let { (it[1] + it[3]) / 2 to (it[0] + it[2]) / 2 }

    fun start(bounds: List<Double>?): Pair<Double, Double> = centre(bounds) ?: (FALLBACK_LAT to FALLBACK_LON)

    /**
     * The first active region brings the map to it, unless the map shows it already:
     * the middle to jump to, or null for staying.
     */
    fun jumpAfterRegionsChange(hadNone: Boolean, bounds: List<Double>?, shownLat: Double, shownLon: Double): Pair<Double, Double>? {
        if (!hadNone || bounds == null || bounds.size != 4) return null
        val inside = shownLon in bounds[0]..bounds[2] && shownLat in bounds[1]..bounds[3]
        return if (inside) null else centre(bounds)
    }
}
