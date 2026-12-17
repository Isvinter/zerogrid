package de.zeibig.zerogrid.trail

import android.content.Context
import android.content.Intent
import android.graphics.RectF
import android.net.ConnectivityManager
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import android.util.Log
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import de.zeibig.zerogrid.trail.map.TileInterceptor
import java.io.File
import java.io.OutputStream
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.maplibre.android.MapLibre

/**
 * The map draws from the core's tiles alone. The instrumentation runs inside the app's process,
 * so the app cannot be restarted from here; instead the map is created for the first time in
 * this process while airplane mode is already on (no other test of this class makes a map).
 */
class MapOfflineTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val app: Context = instrumentation.targetContext

    private fun shell(command: String) {
        instrumentation.uiAutomation.executeShellCommand(command).use { ParcelFileDescriptor.AutoCloseInputStream(it).use { stream -> stream.copyTo(OutputStream.nullOutputStream()) } }
    }

    private fun online(): Boolean =
        (app.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager).activeNetwork != null

    private fun waitFor(what: String, seconds: Int, condition: () -> Boolean) {
        val end = SystemClock.elapsedRealtime() + seconds * 1000L
        while (!condition()) {
            if (SystemClock.elapsedRealtime() > end) throw AssertionError("Timed out waiting for $what")
            Thread.sleep(100)
        }
    }

    @After fun airplaneModeOff() {
        // Also after a failure; the emulator must not stay offline.
        shell("cmd connectivity airplane-mode disable")
    }

    @Test fun mapRendersInAirplaneMode() {
        // The fixture comes with the test APK; the app moves the files it installs, so it gets a copy.
        val fixture = File(app.cacheDir, "fixture/mini")
        fixture.deleteRecursively()
        fixture.mkdirs()
        val assets = instrumentation.context.assets
        for (name in assets.list("mini")!!) {
            assets.open("mini/$name").use { input -> File(fixture, name).outputStream().use { input.copyTo(it) } }
        }
        assertTrue(File(fixture, "manifest.json").isFile)

        shell("cmd connectivity airplane-mode enable")
        try {
            waitFor("the network to go away", 20) { !online() }
            var connectedByDefault: Boolean? = null
            instrumentation.runOnMainSync {
                MapLibre.getInstance(app)
                connectedByDefault = MapLibre.isConnected()
            }
            Log.i("MapOfflineTest", "MapLibre.isConnected() offline, before the app switched it on: $connectedByDefault")

            val intent = Intent(app, MainActivity::class.java)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                .putExtra("resetData", "true")
                .putExtra("importFixture", fixture.path)
                .putExtra("startCenter", "47.575,11.55")
                .putExtra("startZoom", "12")
            ActivityScenario.launch<MainActivity>(intent).use { scenario ->
                var activity: MainActivity? = null
                scenario.onActivity { activity = it }
                waitFor("the map to draw completely", 20) { activity!!.fullyRendered }
                assertFalse(online())

                var features = -1
                var connected: Boolean? = null
                scenario.onActivity {
                    val view = it.mapView!!
                    features = it.map!!.queryRenderedFeatures(RectF(0f, 0f, view.width.toFloat(), view.height.toFloat())).size
                    connected = MapLibre.isConnected()
                }
                assertTrue("features on screen: $features", features > 0)
                assertEquals(true, connected)

                // The tiles really came through the core's interceptor, and nothing else was asked.
                val interceptor = TileInterceptor.current!!
                assertTrue("tiles served: ${interceptor.served.get()}", interceptor.served.get() > 0)
                assertEquals(0, interceptor.failed.get())
                Log.i("MapOfflineTest", "served=${interceptor.served.get()} empty=${interceptor.empty.get()} features=$features")
            }
        } finally {
            shell("cmd connectivity airplane-mode disable")
        }
    }
}
