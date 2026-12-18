package de.zeibig.zerogrid.trail

import android.location.Location
import android.location.LocationManager
import android.location.provider.ProviderProperties
import android.os.SystemClock
import de.zeibig.zerogrid.trail.location.SystemLocationSource

/**
 * A GPS the test controls: a test provider under the name the app listens to, fed with the same
 * position every 400 ms. `adb emu geo fix` cannot be called from inside the instrumentation, so
 * the app is made the mock location app (an app op the shell may set) and the position comes
 * through the system's test provider API.
 */
class MockGps : AutoCloseable {
    private val context = TestSupport.instrumentation.targetContext
    private val manager = context.getSystemService(LocationManager::class.java)
    val provider = SystemLocationSource(context).provider

    @Volatile private var lat = 0.0
    @Volatile private var lon = 0.0
    @Volatile private var running = true

    init {
        TestSupport.shell("appops set ${context.packageName} android:mock_location allow")
        manager.addTestProvider(
            provider, false, false, false, false, true, true, true,
            ProviderProperties.POWER_USAGE_LOW, ProviderProperties.ACCURACY_FINE,
        )
        manager.setTestProviderEnabled(provider, true)
    }

    private val pusher = Thread {
        while (running) {
            if (lat != 0.0) push()
            Thread.sleep(400)
        }
    }.apply { isDaemon = true; start() }

    private fun push() {
        val location = Location(provider).apply {
            latitude = lat
            longitude = lon
            altitude = 800.0
            accuracy = 5f
            time = System.currentTimeMillis()
            elapsedRealtimeNanos = SystemClock.elapsedRealtimeNanos()
        }
        manager.setTestProviderLocation(provider, location)
    }

    /** From now on the GPS says it is here. */
    fun moveTo(lat: Double, lon: Double) {
        this.lat = lat
        this.lon = lon
    }

    override fun close() {
        running = false
        pusher.join()
        try {
            manager.removeTestProvider(provider)
        } catch (_: IllegalArgumentException) {
            // Already gone.
        }
    }
}
