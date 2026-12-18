package de.zeibig.zerogrid.trail.map

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class MapLookTest {
    private class Store(override var dark: Boolean = false, override var reliefStrength: Double = 0.0) : LookStore

    /** A loaded style as far as the look sees it, with a log of what was set. */
    private class Layers(vararg ids: String) : LookLayers {
        val present = ids.toSet()
        val visible = HashMap<String, Boolean>()
        val opacity = HashMap<String, Double>()
        val exaggeration = HashMap<String, Double>()
        override fun has(id: String) = id in present
        override fun setVisible(id: String, visible: Boolean) { this.visible[id] = visible }
        override fun setRasterOpacity(id: String, opacity: Double) { this.opacity[id] = opacity }
        override fun setHillshadeExaggeration(id: String, exaggeration: Double) { this.exaggeration[id] = exaggeration }
    }

    @Test fun reliefZeroHidesTheHillshade() {
        val look = MapLook(Store(dark = true, reliefStrength = 0.0))
        val layers = Layers("hillshade")
        look.apply(layers)
        assertEquals(false, layers.visible["hillshade"])
        assertTrue(layers.exaggeration.isEmpty())
    }

    @Test fun reliefShowsTheHillshadeWithItsStrength() {
        val look = MapLook(Store(dark = true, reliefStrength = 1.0))
        val layers = Layers("hillshade")
        look.apply(layers)
        assertEquals(true, layers.visible["hillshade"])
        assertEquals(0.8, layers.exaggeration["hillshade"]!!, 1e-9)
        look.reliefStrength.value = 0.5
        look.saveRelief()
        look.applyRelief(layers)
        assertEquals(0.475, layers.exaggeration["hillshade"]!!, 1e-9)
    }

    @Test fun reliefIsOnlyForTheDarkMap() {
        val look = MapLook(Store(dark = false, reliefStrength = 0.7))
        val layers = Layers("hillshade")
        look.apply(layers)
        assertTrue(layers.visible.isEmpty() && layers.exaggeration.isEmpty())
    }

    @Test fun slopeStartsAtSixTenthsAndIsSetAgainAfterEachStyle() {
        val look = MapLook(Store())
        assertEquals(0.6, look.slopeOpacity.value, 0.0)
        look.slopeOpacity.value = 0.3
        val first = Layers("slope")
        look.apply(first)
        assertEquals(0.3, first.opacity["slope"]!!, 0.0)
        // A style change brings a new style with its own value.
        val second = Layers("slope")
        look.apply(second)
        assertEquals(0.3, second.opacity["slope"]!!, 0.0)
    }

    @Test fun slopeIsLeftAloneWhereThereIsNone() {
        val layers = Layers("hillshade")
        MapLook(Store()).apply(layers)
        assertTrue(layers.opacity.isEmpty())
    }

    @Test fun darkAndReliefSurviveARestartButTheSlopeDoesNot() {
        val store = Store()
        val first = MapLook(store)
        first.setDark(true)
        first.reliefStrength.value = 0.4
        first.saveRelief()
        first.slopeOpacity.value = 0.2
        val second = MapLook(store)
        assertTrue(second.dark.value)
        assertEquals(0.4, second.reliefStrength.value, 0.0)
        assertEquals(0.6, second.slopeOpacity.value, 0.0)
    }

    @Test fun firstStartIsLightWithoutRelief() {
        val look = MapLook(Store())
        assertFalse(look.dark.value)
        assertEquals(0.0, look.reliefStrength.value, 0.0)
    }

    @Test fun cameraStartsOverTheRegionsOrInTheAlps() {
        assertEquals(47.5 to 11.0, MapCamera.start(listOf(10.0, 47.0, 12.0, 48.0)))
        assertEquals(47.68 to 11.57, MapCamera.start(null))
        assertEquals(19.0, MapCamera.MAX_ZOOM, 0.0)
        assertEquals(11.0, MapCamera.START_ZOOM, 0.0)
    }

    @Test fun cameraJumpsOnlyToTheFirstRegionAndNotWhenItShowsIt() {
        val bounds = listOf(10.0, 47.0, 12.0, 48.0)
        assertEquals(47.5 to 11.0, MapCamera.jumpAfterRegionsChange(true, bounds, 40.0, 0.0))
        assertNull(MapCamera.jumpAfterRegionsChange(true, bounds, 47.5, 11.5))
        assertNull(MapCamera.jumpAfterRegionsChange(false, bounds, 40.0, 0.0))
        assertNull(MapCamera.jumpAfterRegionsChange(true, null, 40.0, 0.0))
    }
}
