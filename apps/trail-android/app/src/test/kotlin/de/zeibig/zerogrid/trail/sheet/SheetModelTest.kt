package de.zeibig.zerogrid.trail.sheet

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SheetModelTest {
    @Test fun heights() {
        assertEquals(380, SheetLayout.halfHeight(844))
        assertEquals(132, SheetLayout.COLLAPSED_HEIGHT)
    }

    @Test fun theButtonRisesWithTheSheetUpToHalf() {
        // 10 above the collapsed sheet, 10 above the half step, which the full one does not pass.
        assertEquals(132 + 10, SheetLayout.bottomInset(SheetStep.COLLAPSED, 844, 0))
        assertEquals(132 + 10 + 24, SheetLayout.bottomInset(SheetStep.COLLAPSED, 844, 24))
        assertEquals(380 + 10, SheetLayout.bottomInset(SheetStep.HALF, 844, 0))
        assertEquals(380 + 10 + 24, SheetLayout.bottomInset(SheetStep.FULL, 844, 24))
    }

    @Test fun startsCollapsedOnTheMaps() {
        val sheet = SheetModel()
        assertEquals(SheetStep.COLLAPSED, sheet.step.value)
        assertEquals(SheetTab.MAPS, sheet.tab.value)
        assertEquals(emptyList<SettingsPage>(), sheet.settingsPath.value)
        assertEquals(listOf("Karten", "Optionen"), SheetTab.entries.map { it.title })
    }

    @Test fun openDrawsUpToTheTab() {
        val sheet = SheetModel()
        sheet.open(SheetTab.SETTINGS)
        assertEquals(SheetStep.FULL, sheet.step.value)
        assertEquals(SheetTab.SETTINGS, sheet.tab.value)
    }

    @Test fun openSettingsLandsOnThePage() {
        val sheet = SheetModel()
        sheet.openSettings(SettingsPage.CONNECTIONS)
        assertEquals(SheetStep.FULL, sheet.step.value)
        assertEquals(SheetTab.SETTINGS, sheet.tab.value)
        assertEquals(listOf(SettingsPage.CONNECTIONS), sheet.settingsPath.value)
        sheet.openSettings(null)
        assertEquals(emptyList<SettingsPage>(), sheet.settingsPath.value)
    }

    @Test fun reopeningTheOptionsShowsTheOverview() {
        val sheet = SheetModel()
        sheet.openSettings(SettingsPage.ABOUT)
        sheet.collapse()
        sheet.open(SheetTab.SETTINGS)
        assertEquals(emptyList<SettingsPage>(), sheet.settingsPath.value)
    }

    @Test fun collapseKeepsTheTab() {
        val sheet = SheetModel()
        sheet.open(SheetTab.SETTINGS)
        sheet.collapse()
        assertEquals(SheetStep.COLLAPSED, sheet.step.value)
        assertEquals(SheetTab.SETTINGS, sheet.tab.value)
    }

    @Test fun backGoesStepByStep() {
        val sheet = SheetModel()
        sheet.openSettings(SettingsPage.MAP_LOOK)
        assertTrue(sheet.back())
        assertEquals(emptyList<SettingsPage>(), sheet.settingsPath.value)
        assertEquals(SheetStep.FULL, sheet.step.value)
        assertTrue(sheet.back())
        assertEquals(SheetStep.COLLAPSED, sheet.step.value)
        assertFalse("the system closes the app", sheet.back())
    }

    @Test fun backLowersTheHalfStep() {
        val sheet = SheetModel()
        sheet.setStep(SheetStep.HALF)
        assertTrue(sheet.back())
        assertEquals(SheetStep.COLLAPSED, sheet.step.value)
        assertFalse(sheet.back())
    }

    @Test fun backFromAMapsTabGoesDown() {
        val sheet = SheetModel()
        sheet.open(SheetTab.MAPS)
        assertTrue(sheet.back())
        assertEquals(SheetStep.COLLAPSED, sheet.step.value)
    }

    @Test fun theSearchTakesTheBackGestureBeforeTheSheet() {
        val sheet = SheetModel()
        var open = true
        sheet.beforeBack = { open.also { open = false } }
        sheet.open(SheetTab.MAPS)
        assertTrue(sheet.back())
        assertEquals("the sheet stays while the search takes it", SheetStep.FULL, sheet.step.value)
        assertTrue(sheet.back())
        assertEquals(SheetStep.COLLAPSED, sheet.step.value)
        assertFalse(sheet.back())
    }
}
