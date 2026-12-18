package de.zeibig.zerogrid.trail.location

import de.zeibig.zerogrid.core.CoreApp
import de.zeibig.zerogrid.core.CoreListener
import de.zeibig.zerogrid.core.GuidanceInfo
import de.zeibig.zerogrid.core.LiveInfo
import de.zeibig.zerogrid.core.RecordingInfo
import de.zeibig.zerogrid.core.SyncInfo
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** Stands in for the GPS: records what the service does and delivers positions on demand. */
class FakeSource(var permission_: LocationPermission = LocationPermission.PRECISE) : LocationSource {
    override var sink: LocationSink? = null
    override val permission get() = permission_
    var starts = 0
    var stops = 0
    var updating = false
        private set

    /** False: the system refuses (a SecurityException in the real source). */
    var canStart = true

    override fun start(profile: LocationProfile): Boolean {
        if (!canStart) return false
        updating = true
        starts++
        return true
    }

    override fun stop() {
        updating = false
        stops++
    }

    fun deliver(location: Location, msl: Double? = 700.0) = sink!!.received(location, msl)

    companion object {
        /** [count] positions one second apart, [step] degrees (0.0001 is about 11 m) to the north each, the last at [endMs]. */
        fun walk(count: Int, endMs: Long, step: Double = 0.0001): List<Location> = (0 until count).map {
            Location(
                lat = 47.575 + it * step, lon = 11.55, altitude = 800.0 + it, timeMs = endMs - (count - 1 - it) * 1000L,
                accuracyM = 5f, speedMps = (step * 111_000).toFloat(), bearingDeg = 0f,
            )
        }
    }
}

class LocationServiceTest {
    @get:Rule val folder = TemporaryFolder()
    private val scope = CoroutineScope(SupervisorJob())
    private lateinit var core: CoreApp
    private lateinit var source: FakeSource
    private var clock = 1_700_000_000_000L
    private lateinit var service: LocationService

    companion object {
        fun quiet(): CoreListener = Quiet()
    }

    private class Quiet : CoreListener {
        override fun onError(message: String) {}
        override fun onRegionProgress(region: String, done: ULong, total: ULong) {}
        override fun onRecording(status: RecordingInfo) {}
        override fun onGuidance(status: GuidanceInfo?) {}
        override fun onSync(status: SyncInfo) {}
        override fun onToursChanged(tracks: List<String>) {}
        override fun onRoutesChanged(routes: List<String>) {}
        override fun onPackChanged() {}
        override fun onMessagesChanged() {}
        override fun onLive(status: LiveInfo?, ended: String) {}
        override fun onLivePositions() {}
    }

    @Before fun setUp() {
        core = CoreApp.open(folder.newFolder("outdoor").path, quiet())
        source = FakeSource()
        service = LocationService(core, source, scope) { clock }
    }

    @After fun tearDown() {
        scope.cancel()
        core.close()
    }

    @Test fun demandsUnionAndRelease() {
        service.require(LocationDemand.MAP)
        service.require(LocationDemand.RECORDING)
        assertTrue(source.updating)
        assertEquals("one start for two demands", 1, source.starts)

        service.release(LocationDemand.RECORDING)
        assertTrue("the map still needs the GPS", source.updating)
        assertTrue(service.running.value)
        assertTrue(service.isRequired(LocationDemand.MAP))
        assertFalse(service.isRequired(LocationDemand.RECORDING))

        service.release(LocationDemand.MAP)
        assertFalse(source.updating)
        assertFalse(service.running.value)
    }

    @Test fun nothingRunsWithoutADemand() {
        assertFalse(service.running.value)
        assertEquals(0, source.starts)
        service.release(LocationDemand.MAP)
        assertEquals(0, source.stops)
    }

    @Test fun approximatePermissionIsNotEnough() {
        source.permission_ = LocationPermission.APPROXIMATE
        service.permissionChanged()
        service.require(LocationDemand.MAP)
        assertFalse(service.running.value)
        assertFalse(source.updating)
        assertEquals(
            "Trail braucht den genauen Standort – in den Einstellungen unter Standort „Genauer Standort“ einschalten.",
            service.hint.value,
        )
        service.release(LocationDemand.MAP)
        assertNull("no demand, nothing to say", service.hint.value)
    }

    @Test fun withoutThePermissionNothingStarts() {
        source.permission_ = LocationPermission.NOT_ASKED
        service.permissionChanged()
        service.require(LocationDemand.MAP)
        assertFalse(service.running.value)
        assertNull(service.hint.value)
        service.release(LocationDemand.MAP)
        assertEquals(0, source.starts)
    }

    @Test fun aSourceThatCannotStartIsNotRunning() {
        source.canStart = false
        service.require(LocationDemand.MAP)
        assertFalse(service.running.value)
        assertFalse(service.knowsPosition)
        // The demand stays; once the source can, the next change starts it.
        source.canStart = true
        service.permissionChanged()
        assertTrue(service.running.value)
    }

    @Test fun startsOnceThePermissionIsGiven() {
        source.permission_ = LocationPermission.NOT_ASKED
        service.permissionChanged()
        service.require(LocationDemand.MAP)
        assertFalse(service.running.value)
        source.permission_ = LocationPermission.PRECISE
        service.permissionChanged()
        assertTrue(service.running.value)
        assertTrue(source.updating)
    }

    @Test fun stopsWhenThePermissionGoes() {
        service.require(LocationDemand.MAP)
        source.deliver(FakeSource.walk(1, clock)[0])
        source.permission_ = LocationPermission.NOT_ASKED
        service.permissionChanged()
        assertFalse(service.running.value)
        assertFalse(source.updating)
        assertNull(service.last.value)
        assertTrue("the demand stays, for when the permission comes back", service.isRequired(LocationDemand.MAP))
    }

    @Test fun knowsPositionFromTheLastTwoMinutes() {
        assertFalse(service.knowsPosition)
        service.require(LocationDemand.MAP)
        assertFalse("running, but no position yet", service.knowsPosition)
        val fix = FakeSource.walk(1, clock)[0]
        source.deliver(fix)
        assertTrue(service.knowsPosition)
        clock += 120_000
        assertTrue("exactly two minutes still count", service.knowsPosition)
        clock += 1
        assertFalse(service.knowsPosition)
        assertEquals(-1L, service.millisUntilStale(fix))
        service.release(LocationDemand.MAP)
        assertFalse(service.knowsPosition)
    }

    @Test fun lastGoesWithTheGps() {
        service.require(LocationDemand.MAP)
        source.deliver(FakeSource.walk(1, clock)[0])
        assertEquals(47.575, service.last.value!!.lat, 1e-9)
        service.release(LocationDemand.MAP)
        assertNull(service.last.value)
    }

    @Test fun fixesReachTheCore() {
        core.startRecording("bike")
        service.require(LocationDemand.RECORDING)
        FakeSource.walk(20, clock).forEach { source.deliver(it) }
        service.drain()
        assertTrue(core.recordingStatus().distanceM > 100)
        assertEquals(47.575 + 19 * 0.0001, service.last.value!!.lat, 1e-9)
        core.stopRecording()
    }

    @Test fun noFixesReachTheCoreWhileStopped() {
        core.startRecording("bike")
        // Delivered by a source that has not been told to start: dropped.
        FakeSource.walk(20, clock).forEach { source.deliver(it) }
        service.drain()
        assertEquals(0.0, core.recordingStatus().distanceM, 0.0)
        assertNull(service.last.value)
        core.stopRecording()
    }

    @Test fun closeEndsEveryDemand() {
        service.require(LocationDemand.MAP)
        service.require(LocationDemand.LIVE)
        service.close()
        assertFalse(service.running.value)
        assertFalse(source.updating)
    }
}
