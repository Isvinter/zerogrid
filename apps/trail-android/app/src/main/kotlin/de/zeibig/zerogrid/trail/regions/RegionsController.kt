package de.zeibig.zerogrid.trail.regions

import de.zeibig.zerogrid.core.CoreApp
import de.zeibig.zerogrid.core.CoreException
import de.zeibig.zerogrid.core.MapOverview
import de.zeibig.zerogrid.core.RegionEntry
import de.zeibig.zerogrid.core.RegionList
import de.zeibig.zerogrid.core.RegionSummary
import de.zeibig.zerogrid.core.ScannedCode
import de.zeibig.zerogrid.trail.core.RegionProgress
import de.zeibig.zerogrid.trail.settings.FoundAddress
import de.zeibig.zerogrid.trail.settings.MapSources
import de.zeibig.zerogrid.trail.settings.foundAddress
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The calls into the core that the region manager makes; the seam where a test makes one of them fail. */
interface RegionCore {
    fun regions(): RegionList
    fun overview(): MapOverview
    fun installRegion(id: String): RegionSummary
    fun cancelRegionDownload(id: String)
    fun deleteRegion(id: String)
    fun setRegionEnabled(id: String, enabled: Boolean)
    fun catalogSource(): String
    fun serverSource(): String
    fun setCatalogSource(source: String): String
    fun setServerSource(source: String): String
    fun pairCodeAddress(text: String): String?
    fun accountScan(text: String): ScannedCode
}

/** [RegionCore] straight on the core. */
class CoreRegions(private val core: CoreApp) : RegionCore {
    override fun regions() = core.regions()
    override fun overview() = core.overview()
    override fun installRegion(id: String) = core.installRegion(id)
    override fun cancelRegionDownload(id: String) = core.cancelRegionDownload(id)
    override fun deleteRegion(id: String) = core.deleteRegion(id)
    override fun setRegionEnabled(id: String, enabled: Boolean) = core.setRegionEnabled(id, enabled)
    override fun catalogSource() = core.catalogSource()
    override fun serverSource() = core.serverSource()
    override fun setCatalogSource(source: String) = core.setCatalogSource(source)
    override fun setServerSource(source: String) = core.setServerSource(source)
    override fun pairCodeAddress(text: String) = core.pairCodeAddress(text)
    override fun accountScan(text: String) = core.accountScan(text)
}

/** How far a download is, in bytes; [total] is 0 until the core has said. */
data class Download(val done: ULong = 0uL, val total: ULong = 0uL)

/**
 * The regions on the phone and those the desktop or the server offer, as the screen sees them.
 * The core compares the catalogs, keeps the states and does the work; this says which change the
 * user asked for and shows the outcome. One per process: a download goes on when the screen is
 * gone. It is also the [MapSources] of the page "Verbindungen". Every call into the core runs on
 * [io], never on the thread that asks; the one exception is stopping a download ([cancel],
 * [cancelAll]), which only sets a flag in the core and must take effect at once.
 */
@OptIn(ExperimentalCoroutinesApi::class)
class RegionsController(
    private val core: RegionCore,
    progress: Flow<RegionProgress>,
    /** Lets the routing engine go of the tiles of a region, before they are removed or replaced. */
    private val forget: (String) -> Unit,
    private val scope: CoroutineScope,
    private val io: CoroutineDispatcher = Dispatchers.IO,
) : MapSources {
    private val _installed = MutableStateFlow<List<RegionSummary>>(emptyList())
    private val _attribution = MutableStateFlow<List<String>>(emptyList())
    private val _bounds = MutableStateFlow<List<Double>?>(null)
    private val _list = MutableStateFlow<RegionList?>(null)
    private val _source = MutableStateFlow(runCatching { core.catalogSource() }.getOrDefault(""))
    private val _serverSource = MutableStateFlow(runCatching { core.serverSource() }.getOrDefault(""))
    private val _sourceError = MutableStateFlow<String?>(null)
    private val _serverError = MutableStateFlow<String?>(null)
    private val _reading = MutableStateFlow(false)
    private val _downloads = MutableStateFlow<Map<String, Download>>(emptyMap())
    private val _reloads = MutableSharedFlow<List<Double>?>(extraBufferCapacity = 1, onBufferOverflow = BufferOverflow.DROP_OLDEST)

    /** The regions on the phone, active or not. */
    val installed: StateFlow<List<RegionSummary>> = _installed.asStateFlow()

    /** The attribution of the map data of the active regions, one line per source. */
    val attribution: StateFlow<List<String>> = _attribution.asStateFlow()

    /** West, south, east, north of what is installed; null if nothing is. */
    val bounds: StateFlow<List<Double>?> = _bounds.asStateFlow()

    /** What the last reading of the catalogs gave; null before the first. */
    val list: StateFlow<RegionList?> = _list.asStateFlow()

    /** The regions of the catalogs that are not on the phone. */
    val offered: StateFlow<List<RegionEntry>> = combine(_installed, _list) { installed, list ->
        val have = installed.map { it.id }.toSet()
        list?.regions.orEmpty().filter { it.id !in have }
    }.stateIn(scope, SharingStarted.Eagerly, emptyList())

    /** The running downloads, by region. */
    val downloads: StateFlow<Map<String, Download>> = _downloads.asStateFlow()

    /** What is installed changed (bounds after it): the map has to read its regions anew, even for the same bounds. */
    val reloads: SharedFlow<List<Double>?> = _reloads.asSharedFlow()

    /** A failure worth telling the user, German; null once it is cleared. */
    val error = MutableStateFlow<String?>(null)

    override val source: StateFlow<String> = _source.asStateFlow()
    override val serverSource: StateFlow<String> = _serverSource.asStateFlow()
    override val sourceError: StateFlow<String?> = _sourceError.asStateFlow()
    override val serverError: StateFlow<String?> = _serverError.asStateFlow()
    override val errors: StateFlow<String?> get() = error
    override val reading: StateFlow<Boolean> = _reading.asStateFlow()

    /** Deleting, switching and every reading of the installed regions, one after the other. */
    private val changes = io.limitedParallelism(1)

    /** Downloads the user stopped; a stop that the core could not take yet is repeated with the next report. */
    private val cancelled = mutableSetOf<String>()

    /** Counts the readings of the catalogs, so that a slow one cannot replace a newer one. */
    private var reads = 0

    init {
        runCatching { core.overview() }.onSuccess { applyOverview(it) }
        // Reports of the download are on their way to the main thread before the end of the call.
        scope.launch { progress.collect { progress(it) } }
    }

    // What the screen shows

    /** The name to show for a region, the id if neither list knows it. */
    fun name(id: String): String =
        _installed.value.firstOrNull { it.id == id }?.name ?: _list.value?.regions?.firstOrNull { it.id == id }?.name ?: id

    /** Whether a catalog has a newer version of an installed region. */
    fun updateAvailable(id: String): Boolean = _list.value?.regions?.firstOrNull { it.id == id }?.state == "update_available"

    private fun applyOverview(overview: MapOverview) {
        _installed.value = overview.regions
        _attribution.value = overview.attribution
        _bounds.value = overview.bounds
    }

    // The catalogs

    /** Reads the catalogs, off the main thread. Only the tab "Karten" and the settings ask for it. */
    override fun refresh() {
        val number = synchronized(this) { ++reads }
        _reading.value = true
        scope.launch(io) {
            val result = runCatching { core.regions() }
            synchronized(this@RegionsController) {
                if (number != reads) return@launch
                _reading.value = false
                result.onSuccess { show(it) }.onFailure { error.value = RegionTexts.error(it) }
            }
        }
    }

    private fun show(list: RegionList) {
        _list.value = list
        _source.value = list.source
        _serverSource.value = list.serverSource
        _sourceError.value = list.catalogError
        _serverError.value = list.serverError
    }

    /** Stores the address of Base (the core puts it into shape; blank removes it) and reads the catalogs there. */
    override fun setSource(text: String) = store {
        _source.value = core.setCatalogSource(text)
        _sourceError.value = null
    }

    /** The same for the server. */
    override fun setServerSource(text: String) = store {
        _serverSource.value = core.setServerSource(text)
        _serverError.value = null
    }

    /** Runs [change] off the main thread; a failure stores nothing and is told, else the catalogs are read anew. */
    private fun store(change: () -> Unit) {
        scope.launch(io) {
            runCatching(change).onSuccess {
                _list.value = null
                refresh()
            }.onFailure { error.value = RegionTexts.error(it) }
        }
    }

    override fun clearError() {
        error.value = null
    }

    override fun foundAddress(text: String): FoundAddress? = foundAddress(text, core::pairCodeAddress, core::accountScan)

    // Changes

    /** Downloads a region and installs it; the same for an update. */
    fun install(id: String) {
        var started = false
        _downloads.update { if (id in it) it else { started = true; it + (id to Download()) } }
        if (!started) return
        error.value = null
        scope.launch(io) {
            var result = Result.failure<RegionSummary>(IllegalStateException("the install did not run"))
            var list: RegionList? = null
            try {
                // An update replaces the routing data; the engine must not hold the old file meanwhile.
                letGo(id)
                result = runCatching { core.installRegion(id) }
                // The new data lies where the engine reads. At once, before the catalog is read, which may take long.
                letGo(id)
                if (result.isSuccess) list = runCatching { core.regions() }.getOrNull()
            } finally {
                // Whatever went wrong above, the download must leave the list: the service stops with it.
                finished(id, result, list)
            }
        }
    }

    /** The engine lets go of the tiles; a failure of that must not stop what the caller does. */
    private fun letGo(id: String) {
        runCatching { forget(id) }.onFailure { android.util.Log.w("RegionsController", "forget failed", it) }
    }

    private suspend fun finished(id: String, result: Result<RegionSummary>, list: RegionList?) {
        synchronized(cancelled) {
            cancelled.remove(id)
            _downloads.update { it - id }
        }
        val failure = result.exceptionOrNull()
        when {
            failure == null -> {
                list?.let { show(it) }
                reload()
            }
            // The user stopped it; what was loaded stays for the next time.
            failure is CoreException.Failed && failure.code == "region_cancelled" -> Unit
            else -> error.value = RegionTexts.error(failure)
        }
    }

    private fun progress(report: RegionProgress) {
        // A report that arrives after the end of its download belongs to nothing.
        _downloads.update { if (report.region in it) it + (report.region to Download(report.done, report.total)) else it }
        // The core only knows a download from the moment it started loading; a cancel before that was lost.
        if (synchronized(cancelled) { report.region in cancelled }) core.cancelRegionDownload(report.region)
    }

    /** Stops a download; what is there stays, and the next one goes on from it. The bar stays until the core confirms. */
    fun cancel(id: String) {
        synchronized(cancelled) {
            if (id !in _downloads.value) return
            cancelled += id
        }
        core.cancelRegionDownload(id)
    }

    /** Stops every download. */
    fun cancelAll() {
        for (id in _downloads.value.keys) cancel(id)
    }

    /**
     * Reads the installed regions anew, for a region that came in behind this controller's back
     * (the trial page of the first phone test). The engine lets go of their tiles and the map follows.
     */
    fun rescan() {
        scope.launch(changes) {
            runCatching { core.overview() }.onSuccess { overview -> overview.regions.forEach { letGo(it.id) } }
            reload()
        }
    }

    fun delete(id: String) = change(before = { letGo(id) }, work = { core.deleteRegion(id) }, after = { letGo(id) })

    /** A region that is not active stays on the phone, but the map, the elevations and the routing leave it out. */
    fun setEnabled(id: String, enabled: Boolean) {
        // The switch follows the finger; the core's answer confirms it.
        _installed.update { regions -> regions.map { if (it.id == id) it.copy(enabled = enabled) else it } }
        change(work = { core.setRegionEnabled(id, enabled) })
    }

    private fun change(before: () -> Unit = {}, work: () -> Unit, after: () -> Unit = {}) {
        error.value = null
        scope.launch(changes) {
            before()
            runCatching(work).onFailure { error.value = RegionTexts.error(it) }.onSuccess { after() }
            reload()
        }
    }

    /** Reads what is installed now (never the catalogs) and has the map follow. Runs on [changes]. */
    private suspend fun reload() {
        withContext(changes) {
            runCatching { core.overview() }
                .onSuccess {
                    applyOverview(it)
                    _reloads.tryEmit(it.bounds)
                }
                .onFailure { if (it is CancellationException) throw it else error.value = RegionTexts.error(it) }
        }
    }
}
