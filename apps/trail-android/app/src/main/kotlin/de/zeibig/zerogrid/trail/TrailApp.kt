package de.zeibig.zerogrid.trail

import android.app.Application
import android.content.Context
import androidx.annotation.VisibleForTesting
import de.zeibig.zerogrid.core.CoreApp
import de.zeibig.zerogrid.trail.core.CoreHost
import de.zeibig.zerogrid.trail.core.ValhallaMobileEngine
import de.zeibig.zerogrid.trail.core.describe
import de.zeibig.zerogrid.trail.location.LocationService
import de.zeibig.zerogrid.trail.location.SystemLocationSource
import de.zeibig.zerogrid.trail.map.LookStore
import de.zeibig.zerogrid.trail.map.MapLook
import de.zeibig.zerogrid.trail.map.installMapNetwork
import de.zeibig.zerogrid.trail.regions.CoreRegions
import de.zeibig.zerogrid.trail.regions.RegionsController
import de.zeibig.zerogrid.trail.settings.MapSources
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext

/** Where the start of the process is. */
sealed interface StartState {
    data object Starting : StartState

    class Ready(
        val host: CoreHost,
        val engine: ValhallaMobileEngine,
        /** The one GPS of the process, on this core. */
        val location: LocationService,
        /** The regions and their downloads; one for the process, so that a download outlives the screen. */
        val regions: RegionsController,
    ) : StartState {
        /** Where the maps come from. */
        val sources: MapSources get() = regions
    }

    /** [message] is German and carries the reason. */
    class Failed(val message: String) : StartState
}

/** "Dunkel" and "Relief" in the app's preferences, as the iPhone keeps them in its defaults. */
private class PrefsLookStore(context: Context) : LookStore {
    private val prefs = context.getSharedPreferences("map", Context.MODE_PRIVATE)
    override var dark: Boolean
        get() = prefs.getBoolean("map.dark", false)
        set(value) = prefs.edit().putBoolean("map.dark", value).apply()
    override var reliefStrength: Double
        get() = prefs.getFloat("map.reliefStrength", 0f).toDouble()
        set(value) = prefs.edit().putFloat("map.reliefStrength", value.toFloat()).apply()
}

/**
 * Owns what lives once per process: the core, the routing engine and the look of the map. An
 * activity that is created anew finds them here and never opens the core a second time.
 */
class TrailApp : Application() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val _state = MutableStateFlow<StartState>(StartState.Starting)
    val state: StateFlow<StartState> = _state.asStateFlow()
    private var started = false
    private var networkInstalled = false
    @Volatile private var openCore: CoreApp? = null

    /** The look of the map; the theme reads it before the map exists. */
    val look: MapLook by lazy { MapLook(PrefsLookStore(this)) }

    // Built at the start, not here: loading the native libraries may fail, and the screen has to say so.
    private var engine: ValhallaMobileEngine? = null

    /** The GPS of the phone; one for the process, whatever core it feeds. */
    val locationSource: SystemLocationSource by lazy { SystemLocationSource(this) }

    /** The first call of a process starts; later ones, such as a recreated activity's, change nothing. */
    @Synchronized fun start(options: AppStart.Options) {
        if (started) return
        started = true
        scope.launch { _state.value = begin(options) }
    }

    /**
     * For the device tests: closes the core and starts again with [options]. Blocking; no screen
     * may be open meanwhile.
     */
    @VisibleForTesting fun restartForTest(options: AppStart.Options) = runBlocking(Dispatchers.Default) {
        (_state.value as? StartState.Ready)?.let {
            it.location.close()
            it.host.core.close()
        }
        openCore = null
        _state.value = StartState.Starting
        started = true
        _state.value = begin(options)
    }

    private suspend fun begin(options: AppStart.Options): StartState = try {
        // Opening the core and installing a region read and write files.
        val ready = withContext(Dispatchers.IO) {
            val engine = engine ?: ValhallaMobileEngine(this@TrailApp).also { engine = it }
            val host = AppStart.run(this@TrailApp, options, engine, Dispatchers.Main)
            val location = LocationService(host.core, locationSource, scope)
            val regions = RegionsController(
                core = CoreRegions(host.core),
                progress = host.regionProgress,
                forget = { id -> engine.forget(host.routingTiles(id)) },
                scope = scope,
            )
            StartState.Ready(host, engine, location, regions)
        }
        // MapLibre insists on the main thread.
        withContext(Dispatchers.Main) {
            if (!networkInstalled) {
                installMapNetwork(this@TrailApp) { requireNotNull(openCore) { "core is not open" } }
                networkInstalled = true
            }
            openCore = ready.host.core
            _state.value = ready
        }
        ready
    } catch (e: CancellationException) {
        throw e
    } catch (e: Throwable) {
        // Errors such as UnsatisfiedLinkError are Throwables, not Exceptions.
        android.util.Log.e("TrailApp", "start failed", e)
        StartState.Failed("Der Start ist fehlgeschlagen: ${describe(e)}")
    }
}
