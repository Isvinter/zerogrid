package de.zeibig.zerogrid.trail.core

import android.content.Context
import com.valhalla.valhalla.Valhalla
import com.valhalla.valhalla.ValhallaException
import com.valhalla.valhalla.config.ValhallaConfigFactory
import com.valhalla.valhalla.config.ValhallaConfigManager
import com.valhalla.valhalla.files.ValhallaFile
import de.zeibig.zerogrid.core.EngineFailure
import de.zeibig.zerogrid.core.ValhallaEngine
import java.io.File
import java.util.concurrent.atomic.AtomicInteger

/** The Valhalla inside valhalla-mobile 0.6.4 (`libs.versions.toml`); the core compares it with the routing data. */
const val VALHALLA_VERSION = "3.9.1"

/**
 * Valhalla's own words from a failure of valhalla-mobile: the core tells "no route" from other
 * failures by them. The library wraps the text as `ValhallaError(code=442, <text>)`.
 */
internal fun valhallaReason(error: Throwable): String {
    val text = error.message ?: return error.toString()
    if (error !is ValhallaException.Internal) return text
    return text.removePrefix("ValhallaError(code=").substringAfter(", ", text).removeSuffix(")")
}

/** What a request for routing data that is not there fails with. */
internal fun missingTilesFailure(tilesPath: String) =
    EngineFailure.Failed("routing tiles are missing: $tilesPath")

/**
 * Valhalla in the app, as the router of the core: the core builds the request and reads the
 * answer, this only passes the JSON text to valhalla-mobile.
 *
 * One Valhalla instance per `routing.tar`, opened at the first request (about 100 ms) and kept.
 * An instance is never asked from two threads at once.
 */
class ValhallaMobileEngine(context: Context) : ValhallaEngine {
    /** The instance for one `routing.tar` and the lock that serialises its use. */
    private class Region(val configName: String) {
        var valhalla: Valhalla? = null

        /** Set by `forget` under the region's lock; whoever finds it set asks the map again. */
        var released = false
    }

    // Config files live where Android does not back them up; each instance reads its own.
    private val configDir: File = context.noBackupFilesDir
    private val appContext: Context = context.applicationContext ?: context

    /** Guards `regions`; never held while a region's lock is waited for. */
    private val regions = HashMap<String, Region>()
    private val opens = AtomicInteger()

    /** How many Valhalla instances were opened so far; for the tests. */
    val opened: Int get() = opens.get()

    /**
     * Lets go of the instance for `tilesPath`: the file was replaced or deleted, and the next
     * request has to open what lies there now. Waits for a request that is running, then closes
     * the instance, which also closes the old file.
     */
    override fun forget(tilesPath: String) {
        val region = synchronized(regions) { regions.remove(tilesPath) } ?: return
        synchronized(region) {
            region.released = true
            region.valhalla?.close()
            region.valhalla = null
        }
    }

    override fun version(): String = VALHALLA_VERSION

    override fun route(tilesPath: String, requestJson: String): String {
        while (true) {
            val region = region(tilesPath)
            synchronized(region) {
                // Forgotten while we waited for the lock: the map holds a fresh one by now.
                if (region.released) return@synchronized
                try {
                    val valhalla = region.valhalla ?: open(tilesPath, region).also {
                        region.valhalla = it
                        opens.incrementAndGet()
                    }
                    return valhalla.routeRaw(requestJson)
                } catch (failure: EngineFailure) {
                    throw failure
                } catch (error: Exception) {
                    throw EngineFailure.Failed(valhallaReason(error))
                }
            }
        }
    }

    private fun region(tilesPath: String): Region = synchronized(regions) {
        regions.getOrPut(tilesPath) { Region("valhalla-${nextConfig.getAndIncrement()}.json") }
    }

    private fun open(tilesPath: String, region: Region): Valhalla {
        // Valhalla would open without the file and then find no way anywhere.
        if (!File(tilesPath).isFile) throw missingTilesFailure(tilesPath)
        val base = ValhallaConfigFactory.usingTileExtract(tilesPath)
        // The default names a traffic archive that does not exist, and Valhalla warns about it.
        val config = base.copy(mjolnir = base.mjolnir?.copy(trafficExtract = null))
        val file = ValhallaFile(appContext, region.configName, configDir)
        try {
            return Valhalla(appContext, config, ValhallaConfigManager(appContext, file))
        } finally {
            // Valhalla read it while it was built.
            file.delete()
        }
    }

    private companion object {
        /** Counts the configuration files of the whole process, so that no two instances share one. */
        val nextConfig = AtomicInteger()
    }
}
