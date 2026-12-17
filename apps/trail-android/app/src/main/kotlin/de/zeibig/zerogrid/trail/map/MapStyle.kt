package de.zeibig.zerogrid.trail.map

import android.content.res.AssetManager
import de.zeibig.zerogrid.core.CoreApp

/** The two maps, named after their style files in `styles/`. */
enum class MapBase(val file: String) {
    SUMMER("topo-summer"),
    WINTER("topo-winter"),
}

/** The bundled styles, filled by the core for the installed regions. */
class MapStyle(private val assets: AssetManager, private val core: CoreApp) {
    /** Blocking: reads the asset and asks the core. */
    fun json(base: MapBase, dark: Boolean): String {
        val template = assets.open("styles/${base.file}.json").use { String(it.readBytes(), Charsets.UTF_8) }
        return core.offlineStyle(template, TileInterceptor.BASE, dark)
    }
}
