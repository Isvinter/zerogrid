package de.zeibig.zerogrid.trail.design

import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ComponentsTest {
    @Test
    fun smallTapAreasGrowToTheMinimum() {
        assertEquals(48.dp, touchHeight(32.dp))
        assertEquals(48.dp, touchHeight(0.dp))
    }

    @Test
    fun bigTapAreasStay() {
        assertEquals(64.dp, touchHeight(64.dp))
        assertEquals(48.dp, touchHeight(48.dp))
    }

    @Test
    fun onlyAnOpenRowIsAnnounced() {
        assertEquals("aufgeklappt", expandedState(true))
        assertNull(expandedState(false))
    }

    @Test
    fun darkSurfacesAreOneBlack() {
        assertEquals(ZG.dark.ground, ZG.dark.surface)
        assertEquals(ZG.dark.surface, ZG.dark.tile)
    }
}
