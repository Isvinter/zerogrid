package de.zeibig.zerogrid.trail.location

import de.zeibig.zerogrid.core.CoreApp
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

@OptIn(ExperimentalCoroutinesApi::class)
class PositionControllerTest {
    @get:Rule val folder = TemporaryFolder()

    private class FakeMap : PositionMap {
        var shown: Location? = null
        var cone: Double? = null
        val centred = mutableListOf<Triple<Double, Double, Double>>()
        override fun showPosition(location: Location?, heading: Double?) {
            shown = location
            cone = heading
        }

        override fun centre(lat: Double, lon: Double, minZoom: Double) {
            centred += Triple(lat, lon, minZoom)
        }
    }

    private class FakeCompass : HeadingProvider {
        override var onHeading: ((Double?) -> Unit)? = null
        var running = false
        override fun start() { running = true }
        override fun stop() { running = false }
    }

    private val serviceScope = CoroutineScope(SupervisorJob())
    private lateinit var core: CoreApp
    private val source = FakeSource()
    private val map = FakeMap()
    private val compass = FakeCompass()
    private var clock = 1_700_000_000_000L
    private lateinit var service: LocationService

    @Before fun setUp() {
        core = CoreApp.open(folder.newFolder("outdoor").path, LocationServiceTest.quiet())
        service = LocationService(core, source, serviceScope) { clock }
    }

    @After fun tearDown() {
        serviceScope.cancel()
        core.close()
    }

    private fun TestScope.controller() = PositionController(service, map, compass, backgroundScope).also {
        it.setMapVisible(true)
        runCurrent()
    }

    private fun fix(accuracy: Float = 12f) = FakeSource.walk(1, clock)[0].copy(accuracyM = accuracy)

    @Test fun buttonShowsTheDotAndCentresOnTheFirstFix() = runTest {
        val position = controller()
        position.toggle()
        runCurrent()
        assertTrue(position.locating.value)
        assertTrue(source.updating)
        assertTrue("nothing to centre on yet", map.centred.isEmpty())
        assertNull(map.shown)

        source.deliver(fix(12f))
        runCurrent()
        assertEquals(listOf(Triple(47.575, 11.55, 14.0)), map.centred)
        assertEquals(12.0, position.accuracy.value!!, 0.0)
        assertNotNull(map.shown)
        assertNull(position.hint.value)
    }

    @Test fun centresAtOnceWhenThePositionIsKnown() = runTest {
        val position = controller()
        service.require(LocationDemand.RECORDING)
        source.deliver(fix())
        runCurrent()
        position.toggle()
        assertEquals(1, map.centred.size)
        assertEquals(12.0, position.accuracy.value!!, 0.0)
    }

    @Test fun movingTheMapIsNotUndoneByLaterFixes() = runTest {
        val position = controller()
        position.toggle()
        source.deliver(fix())
        runCurrent()
        source.deliver(fix())
        runCurrent()
        assertEquals("only the first fix centres", 1, map.centred.size)
    }

    @Test fun saysSoWhenNoFixComesWithinTenSeconds() = runTest {
        val position = controller()
        position.toggle()
        advanceTimeBy(9_999)
        assertNull(position.hint.value)
        advanceTimeBy(2)
        assertEquals(LocationHint("Position noch nicht verfügbar."), position.hint.value)
        // After that the map stays where the user moved it.
        source.deliver(fix())
        runCurrent()
        assertTrue(map.centred.isEmpty())
    }

    @Test fun buttonAgainSwitchesEverythingOff() = runTest {
        val position = controller()
        position.toggle()
        source.deliver(fix())
        runCurrent()
        position.toggle()
        runCurrent()
        assertFalse(position.locating.value)
        assertNull(position.accuracy.value)
        assertFalse(source.updating)
        assertNull(map.shown)
        assertFalse(compass.running)
    }

    @Test fun tapWithoutThePermissionAsksForItEveryTime() = runTest {
        source.permission_ = LocationPermission.NOT_ASKED
        service.permissionChanged()
        val position = controller()
        var asked = 0
        position.askPermission = { asked++ }
        position.toggle()
        assertEquals(1, asked)
        assertFalse(position.locating.value)
        assertFalse(source.updating)

        source.permission_ = LocationPermission.PRECISE
        position.permissionAnswered()
        assertTrue(position.locating.value)
        assertTrue(source.updating)
        source.deliver(fix())
        runCurrent()
        assertEquals(1, map.centred.size)
    }

    @Test fun refusedOnceAsksAgainAtTheNextTap() = runTest {
        source.permission_ = LocationPermission.NOT_ASKED
        service.permissionChanged()
        val position = controller()
        var asked = 0
        position.askPermission = { asked++ }
        position.canAskAgain = { true }
        position.toggle()
        position.permissionAnswered()
        assertFalse(position.locating.value)
        assertEquals(LocationHint(PositionController.NO_PERMISSION_HINT, canOpenSettings = false), position.hint.value)
        position.toggle()
        assertEquals("the dialog comes again", 2, asked)
        assertNull("the hint goes with the new tap", position.hint.value)
    }

    @Test fun refusedForGoodGivesTheHintWithTheSettings() = runTest {
        source.permission_ = LocationPermission.NOT_ASKED
        service.permissionChanged()
        val position = controller()
        position.askPermission = {}
        position.canAskAgain = { false }
        position.toggle()
        position.permissionAnswered()
        assertFalse(position.locating.value)
        assertEquals(
            LocationHint("Position nicht verfügbar – Standortzugriff in den Einstellungen erlauben.", canOpenSettings = true),
            position.hint.value,
        )
    }

    @Test fun hintGoesWhenThePermissionComesBackThroughTheSettings() = runTest {
        source.permission_ = LocationPermission.NOT_ASKED
        service.permissionChanged()
        val position = controller()
        position.askPermission = {}
        position.toggle()
        position.permissionAnswered()
        assertTrue(position.hint.value!!.canOpenSettings)
        source.permission_ = LocationPermission.PRECISE
        position.permissionChanged()
        assertNull(position.hint.value)
    }

    @Test fun backFromTheScreenWhileTheDialogIsOpenSaysNothing() = runTest {
        source.permission_ = LocationPermission.NOT_ASKED
        service.permissionChanged()
        val position = controller()
        position.askPermission = {}
        position.toggle()
        // The screen stops and starts again behind the dialog; the answer has not come.
        position.setMapVisible(false)
        position.setMapVisible(true)
        assertNull(position.hint.value)
    }

    @Test fun approximateAtTheDialogSaysWhatIsNeeded() = runTest {
        source.permission_ = LocationPermission.NOT_ASKED
        service.permissionChanged()
        val position = controller()
        position.askPermission = {}
        position.toggle()
        source.permission_ = LocationPermission.APPROXIMATE
        position.permissionAnswered()
        assertFalse(position.locating.value)
        assertFalse(source.updating)
        assertEquals(LocationService.APPROXIMATE_HINT, position.hint.value!!.text)
        assertTrue(position.hint.value!!.canOpenSettings)
    }

    @Test fun permissionTakenAwayWhileShownSwitchesOff() = runTest {
        val position = controller()
        position.toggle()
        source.deliver(fix())
        runCurrent()
        source.permission_ = LocationPermission.NOT_ASKED
        position.permissionChanged()
        assertFalse(position.locating.value)
        assertFalse(source.updating)
    }

    @Test fun theGpsStopsWithTheScreenAndComesBack() = runTest {
        val position = controller()
        position.toggle()
        source.deliver(fix())
        runCurrent()
        assertTrue(compass.running)
        position.setMapVisible(false)
        runCurrent()
        assertTrue("the button stays on", position.locating.value)
        assertFalse(source.updating)
        assertNull(map.shown)
        assertFalse(compass.running)
        position.setMapVisible(true)
        runCurrent()
        assertTrue(source.updating)
        assertEquals(2, source.starts)
        source.deliver(fix())
        runCurrent()
        assertNotNull(map.shown)
        assertTrue(compass.running)
    }

    @Test fun theCompassRunsOnlyWithAVisibleMapAndDot() = runTest {
        val position = controller()
        assertFalse(compass.running)
        position.toggle()
        source.deliver(fix())
        runCurrent()
        assertTrue(compass.running)
        compass.onHeading!!(123.0)
        assertEquals(123.0, map.cone!!, 0.0)
        position.toggle()
        runCurrent()
        assertFalse(compass.running)
        assertNull(map.cone)
        // A value that comes in after the stop draws nothing.
        compass.onHeading!!(10.0)
        assertNull(map.cone)
    }

    @Test fun aStalePositionIsNotDrawnAsCurrent() = runTest {
        val position = controller()
        position.toggle()
        source.deliver(fix())
        runCurrent()
        assertNotNull(map.shown)
        // The clock of the service runs on; the dot goes when the fix is older than two minutes.
        clock += 121_000
        advanceTimeBy(121_001)
        runCurrent()
        assertNull(map.shown)
        assertTrue(position.locating.value)
        source.deliver(fix().copy(timeMs = clock))
        runCurrent()
        assertNotNull(map.shown)
    }

    @Test fun anOldFixIsNotShownAtAll() = runTest {
        val position = controller()
        position.toggle()
        source.deliver(fix().copy(timeMs = clock - 300_000))
        runCurrent()
        assertNull(map.shown)
        assertTrue("an old fix does not centre the map either", map.centred.isEmpty())
        assertNull(position.accuracy.value)
    }
}
