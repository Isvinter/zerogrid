package de.zeibig.zerogrid.trail.location

import de.zeibig.zerogrid.core.CoreApp
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext

/** Who needs the GPS. It runs while anyone does; stage 1 only knows the map. */
enum class LocationDemand { MAP, RECORDING, GUIDANCE, PLACE, LIVE }

enum class LocationPermission {
    /** Not granted: never asked, refused, or taken back. Whether asking again shows a dialog is up to Android. */
    NOT_ASKED,
    PRECISE,

    /** The user chose "Ungefähr" in Android's dialog; Trail needs the exact position. */
    APPROXIMATE,
}

/** How the GPS is set. */
data class LocationProfile(val intervalMs: Long) {
    companion object {
        val STANDARD = LocationProfile(intervalMs = 1000)
    }
}

/** Told about positions by a [LocationSource]; on the main thread. */
interface LocationSink {
    /** [mslAltitude] is the height above sea level, null where it is not known. */
    fun received(location: Location, mslAltitude: Double?)

    fun failed(error: Throwable)
}

/** What [LocationService] uses of the system's GPS; replaced in the tests. */
interface LocationSource {
    var sink: LocationSink?
    val permission: LocationPermission
    /** True if it listens now; false if the system refused. */
    fun start(profile: LocationProfile): Boolean
    fun stop()
}

/**
 * The one GPS of the app, shared by everyone who needs it. Every position goes to the core
 * (`handleFix`), in order and off the main thread; the map shows [last]. It does not ask for the
 * permission: that is a dialog of the screen, which then calls [permissionChanged].
 * Everything but the fixes' way to the core runs on the main thread.
 */
@OptIn(ExperimentalCoroutinesApi::class)
class LocationService(
    private val core: CoreApp,
    private val source: LocationSource,
    private val scope: CoroutineScope,
    private val now: () -> Long = System::currentTimeMillis,
) : LocationSink {
    private val _last = MutableStateFlow<Location?>(null)
    val last: StateFlow<Location?> = _last.asStateFlow()

    private val _running = MutableStateFlow(false)

    /** The GPS runs. */
    val running: StateFlow<Boolean> = _running.asStateFlow()

    private val _permission = MutableStateFlow(source.permission)
    val permission: StateFlow<LocationPermission> = _permission.asStateFlow()

    private val _hint = MutableStateFlow<String?>(null)

    /** Why the GPS does not run although somebody needs it, in German; null if nothing is wrong. */
    val hint: StateFlow<String?> = _hint.asStateFlow()

    private val demands = mutableSetOf<LocationDemand>()

    /** The core may compute on a fix; that stays off the main thread, in the order the fixes came. */
    private val fixes = Dispatchers.IO.limitedParallelism(1)

    init {
        source.sink = this
    }

    private val mayLocate get() = _permission.value == LocationPermission.PRECISE

    fun isRequired(demand: LocationDemand) = demand in demands

    /** The GPS runs and has a position from the last two minutes. */
    val knowsPosition: Boolean
        get() = running.value && last.value?.let { now() - it.timeMs <= KNOWN_FOR_MS } == true

    /** How long [location] still counts as current, in milliseconds; zero or less once it does not. */
    fun millisUntilStale(location: Location): Long = KNOWN_FOR_MS - (now() - location.timeMs)

    fun require(demand: LocationDemand) {
        demands += demand
        update()
    }

    fun release(demand: LocationDemand) {
        demands -= demand
        update()
    }

    /** The user answered the dialog, or the settings changed: read the permission anew. */
    fun permissionChanged() {
        _permission.value = source.permission
        update()
    }

    /** For a core that is closed: no demand and no GPS any more. */
    fun close() {
        demands.clear()
        update()
    }

    private fun update() {
        _hint.value = if (demands.isNotEmpty() && _permission.value == LocationPermission.APPROXIMATE) APPROXIMATE_HINT else null
        if (demands.isNotEmpty() && mayLocate) {
            // A source the system refuses is not running; the next change tries again.
            if (!_running.value && source.start(LocationProfile.STANDARD)) _running.value = true
        } else if (_running.value) {
            source.stop()
            _running.value = false
            _last.value = null
        }
    }

    override fun received(location: Location, mslAltitude: Double?) {
        if (!_running.value) return
        val fix = fixOf(location, mslAltitude)
        scope.launch(fixes) { core.handleFix(fix) }
        _last.value = location
    }

    override fun failed(error: Throwable) {
        android.util.Log.w("LocationService", "the GPS failed", error)
    }

    /** Waits until the core has taken every position received so far; for the tests. */
    fun drain() = runBlocking { withContext(fixes) {} }

    companion object {
        const val KNOWN_FOR_MS = 120_000L
        const val APPROXIMATE_HINT =
            "Trail braucht den genauen Standort – in den Einstellungen unter Standort „Genauer Standort“ einschalten."
    }
}
