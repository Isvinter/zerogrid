package de.zeibig.zerogrid.trail

import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import de.zeibig.zerogrid.trail.core.CoreHost
import de.zeibig.zerogrid.trail.core.ValhallaMobileEngine
import de.zeibig.zerogrid.trail.map.MapBase
import java.io.File
import kotlinx.coroutines.CoroutineDispatcher

/** What the app does before the map appears: open the core and install the region waiting to be imported. */
object AppStart {
    /** What the start of a process does; only the first start of a process reads these. */
    class Options(
        /** Start without regions and database. */
        val resetData: Boolean = false,
        /** A region package on the device; it is copied inside the app first, as the core moves the files. */
        val importFixture: String? = null,
        /** The address of Base's share, as typed in the connections page. */
        val catalogSource: String? = null,
    )

    /** Where the camera of one screen starts, as asked for by a device test. */
    class Camera(val zoom: Double?, /** Latitude, longitude. */ val centre: Pair<Double, Double>?)

    private fun debuggable(context: Context) = context.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0

    /** The options of the device tests, as intent extras (strings, as `am start --es` gives them); debug builds only. */
    fun options(context: Context, intent: Intent): Options {
        if (!debuggable(context)) return Options()
        return Options(
            resetData = intent.getStringExtra("resetData") == "true",
            importFixture = intent.getStringExtra("importFixture"),
            catalogSource = intent.getStringExtra("catalogSource"),
        )
    }

    /** The region that a script has the app load as soon as it is up (`--es loadRegion <id>`); debug builds only. */
    fun loadRegion(context: Context, intent: Intent): String? =
        if (debuggable(context)) intent.getStringExtra("loadRegion") else null

    fun camera(context: Context, intent: Intent): Camera {
        if (!debuggable(context)) return Camera(null, null)
        val centre = intent.getStringExtra("startCenter")?.split(",")?.mapNotNull { it.trim().toDoubleOrNull() }
        return Camera(
            zoom = intent.getStringExtra("startZoom")?.toDoubleOrNull(),
            centre = centre?.takeIf { it.size == 2 }?.let { it[0] to it[1] },
        )
    }

    // Trial page: remove after the trial on the S23
    /** `--es trial true` opens the page "Geräteprüfung" at once; honoured in every build, it only opens that page. */
    fun opensTrial(intent: Intent): Boolean = intent.hasExtra("trial")

    /** A failure at the start that the screen tells in German. */
    class StartFailure(message: String) : Exception(message)

    /** Blocking: reads and writes files. The engine is given to the core here, once per process. */
    fun run(context: Context, options: Options, engine: ValhallaMobileEngine, main: CoroutineDispatcher): CoreHost {
        // A missing style is a broken build; say so before anything else.
        for (base in MapBase.entries) {
            try {
                context.assets.open("styles/${base.file}.json").close()
            } catch (e: java.io.IOException) {
                throw StartFailure("Der Kartenstil ${base.file} fehlt in der App.")
            }
        }
        val data = File(context.filesDir, "outdoor")
        if (options.resetData) data.deleteRecursively()
        val host = CoreHost(data, main)
        host.core.setValhallaEngine(engine)
        options.catalogSource?.let { host.core.setCatalogSource(it) }
        options.importFixture?.let { fixture ->
            val copy = File(context.cacheDir, "import/${File(fixture).name}")
            copy.deleteRecursively()
            File(fixture).copyRecursively(copy, overwrite = true)
            host.core.installLocalRegion(copy.path)
        }
        return host
    }
}
