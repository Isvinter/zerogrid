package de.zeibig.zerogrid.trail.settings

import de.zeibig.zerogrid.core.CoreApp
import de.zeibig.zerogrid.trail.core.describe
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/**
 * Where the maps come from: the address of Base at home and that of the server. What the page
 * "Verbindungen" works against; the state is read on the main thread, every change and reading
 * runs off it.
 */
interface MapSources {
    /** Base at home, as the core stored it; empty if none. */
    val source: StateFlow<String>

    /** The server, as the core stored it; empty if none. */
    val serverSource: StateFlow<String>

    /** Why the last reading of Base's catalog failed; null if it did not, or before the first. */
    val sourceError: StateFlow<String?>

    /** Why the last reading of the server's catalog failed. */
    val serverError: StateFlow<String?>

    /** A failure worth telling the user, German; null once it is cleared. */
    val errors: StateFlow<String?>

    /** The catalogs are being read. */
    val reading: StateFlow<Boolean>

    /** Reads both catalogs anew; the states above follow. */
    fun refresh()

    /** Stores the address of Base (the core puts it into shape; blank removes it) and reads again. */
    fun setSource(text: String)

    /** The same for the server. */
    fun setServerSource(text: String)

    fun clearError()

    /**
     * What a scanned code leads to, null for a foreign code. Blocks a little for the core:
     * call it off the main thread.
     */
    fun foundAddress(text: String): FoundAddress?
}

/**
 * [MapSources] straight on the core, one per process. Every call into the core runs on [io],
 * never on the thread that asks.
 */
class CoreMapSources(
    private val core: CoreApp,
    private val scope: CoroutineScope,
    private val io: CoroutineDispatcher = Dispatchers.IO,
) : MapSources {
    private val _source = MutableStateFlow(runCatching { core.catalogSource() }.getOrDefault(""))
    private val _serverSource = MutableStateFlow(runCatching { core.serverSource() }.getOrDefault(""))
    private val _sourceError = MutableStateFlow<String?>(null)
    private val _serverError = MutableStateFlow<String?>(null)
    private val _errors = MutableStateFlow<String?>(null)
    private val _reading = MutableStateFlow(false)
    override val source: StateFlow<String> = _source.asStateFlow()
    override val serverSource: StateFlow<String> = _serverSource.asStateFlow()
    override val sourceError: StateFlow<String?> = _sourceError.asStateFlow()
    override val serverError: StateFlow<String?> = _serverError.asStateFlow()
    override val errors: StateFlow<String?> = _errors.asStateFlow()
    override val reading: StateFlow<Boolean> = _reading.asStateFlow()

    /** Counts the readings, so that a slow one cannot replace a newer one. */
    private var reads = 0

    override fun refresh() {
        val number = synchronized(this) { ++reads }
        _reading.value = true
        scope.launch(io) {
            val result = runCatching { core.regions() }
            synchronized(this@CoreMapSources) {
                if (number != reads) return@launch
                _reading.value = false
                result.onSuccess {
                    _source.value = it.source
                    _serverSource.value = it.serverSource
                    _sourceError.value = it.catalogError
                    _serverError.value = it.serverError
                }.onFailure { _errors.value = describe(it) }
            }
        }
    }

    override fun setSource(text: String) = store { _source.value = core.setCatalogSource(text); _sourceError.value = null }

    override fun setServerSource(text: String) = store { _serverSource.value = core.setServerSource(text); _serverError.value = null }

    /** Runs [change] off the main thread; a failure stores nothing and is told, else the catalogs are read anew. */
    private fun store(change: () -> Unit) {
        scope.launch(io) {
            runCatching(change).onSuccess { refresh() }.onFailure { _errors.value = describe(it) }
        }
    }

    override fun clearError() {
        _errors.value = null
    }

    override fun foundAddress(text: String): FoundAddress? =
        foundAddress(text, core::pairCodeAddress, core::accountScan)
}
