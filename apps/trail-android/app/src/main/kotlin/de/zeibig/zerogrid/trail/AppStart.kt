package de.zeibig.zerogrid.trail

import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import de.zeibig.zerogrid.trail.core.CoreHost
import java.io.File
import kotlinx.coroutines.CoroutineDispatcher

/**
 * What the app does before the map appears: open the core and install the region
 * waiting to be imported. Hooking the tiles into the map (`installMapNetwork`) follows on the main thread.
 */
object AppStart {
    /** Start options of the device tests, as intent extras; debug builds only, otherwise ignored. */
    class Options(
        /** Start without regions and database. */
        val resetData: Boolean = false,
        /** A region package on the device; it is copied inside the app first, as the core moves the files. */
        val importFixture: String? = null,
        val startZoom: Double? = null,
        /** Latitude, longitude. */
        val startCenter: Pair<Double, Double>? = null,
    )

    fun options(context: Context, intent: Intent): Options {
        if (context.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE == 0) return Options()
        // All four are strings, as `am start --es` and the tests give them.
        val center = intent.getStringExtra("startCenter")?.split(",")?.mapNotNull { it.trim().toDoubleOrNull() }
        return Options(
            resetData = intent.getStringExtra("resetData") == "true",
            importFixture = intent.getStringExtra("importFixture"),
            startZoom = intent.getStringExtra("startZoom")?.toDoubleOrNull(),
            startCenter = center?.takeIf { it.size == 2 }?.let { it[0] to it[1] },
        )
    }

    /** Blocking: reads and writes files. */
    fun run(context: Context, options: Options, main: CoroutineDispatcher): CoreHost {
        val data = File(context.filesDir, "outdoor")
        if (options.resetData) data.deleteRecursively()
        val host = CoreHost(data, main)
        options.importFixture?.let { fixture ->
            val copy = File(context.cacheDir, "import/${File(fixture).name}")
            copy.deleteRecursively()
            File(fixture).copyRecursively(copy, overwrite = true)
            host.core.installLocalRegion(copy.path)
        }
        return host
    }
}
