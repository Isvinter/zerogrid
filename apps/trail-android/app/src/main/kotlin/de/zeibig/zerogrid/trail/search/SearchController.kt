package de.zeibig.zerogrid.trail.search

import de.zeibig.zerogrid.core.CoreApp
import de.zeibig.zerogrid.core.LatLon
import de.zeibig.zerogrid.core.RouteFrom
import de.zeibig.zerogrid.core.SearchHit
import de.zeibig.zerogrid.core.SearchResults
import java.util.concurrent.Executors
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * What the search asks the core; a seam for the tests. Both block: they run on the search thread.
 * [RouteFrom] stays in the signature for the ways of stage 2; stage 1 always passes null.
 */
class SearchBackend(
    val text: (String, LatLon, Double, UInt, RouteFrom?) -> SearchResults,
    val category: (String, LatLon, Double, UInt, RouteFrom?) -> SearchResults,
) {
    companion object {
        fun of(core: CoreApp) = SearchBackend(
            text = { text, near, radius, limit, from -> core.search(text, near, radius, limit, from) },
            category = { key, near, radius, limit, from -> core.searchCategory(key, near, radius, limit, from) },
        )
    }
}

/** What the search needs from the map. All of it is called on the main thread. */
interface SearchMap {
    val searchCentre: LatLon

    /** Half the diagonal of what the map shows, in metres. */
    val searchRadiusM: Double
    val searchCamera: SearchCamera
    fun showSearchHits(points: List<LatLon>, selected: Int?)
    fun showSearchResult(at: LatLon, topInset: Double)
    fun moveSearchCamera(camera: SearchCamera)
}

/**
 * The search above the map: text or a category, a list of hits and their dots on the map, a card
 * for the chosen one (`SearchController` on the iPhone). What is found comes from the core. Lives
 * with the screen: everything but the core calls runs on [scope]'s thread (the main thread); the core
 * is asked one search after the other on an own thread, and an older answer never replaces a newer one.
 */
class SearchController(
    private val backend: SearchBackend,
    private val map: SearchMap,
    private val scope: CoroutineScope,
    private val typingDelayMs: Long = 200,
) {
    private val _text = MutableStateFlow("")
    val text: StateFlow<String> = _text.asStateFlow()
    private val _results = MutableStateFlow<SearchResults?>(null)
    val results: StateFlow<SearchResults?> = _results.asStateFlow()
    private val _selected = MutableStateFlow<SearchHit?>(null)
    val selected: StateFlow<SearchHit?> = _selected.asStateFlow()
    private val _category = MutableStateFlow<String?>(null)
    val category: StateFlow<String?> = _category.asStateFlow()

    /** The field is in use: the panel shows the quick choices. */
    private val _open = MutableStateFlow(false)
    val open: StateFlow<Boolean> = _open.asStateFlow()

    /** Where the panel ends on the screen in dp, so that a chosen hit shows below it. */
    var topInset = 0.0

    private class Anchor(val centre: LatLon, val radiusM: Double)

    private val thread = Executors.newSingleThreadExecutor { Thread(it, "trail-search").apply { isDaemon = true } }
    private val worker = thread.asCoroutineDispatcher()

    /** Counts the searches, so that a slow answer cannot replace a newer one. */
    @Volatile private var request = 0
    private var typing: Job? = null
    private var released = false

    /**
     * The area searched: what the map showed when the search began. The search never moves the map
     * for its list, and only a move by someone else ends the area.
     */
    private var anchor: Anchor? = null

    /** Where "Zurück" takes the map: the view before the first hit was opened. */
    private var returnTo: SearchCamera? = null

    /** The hits or a chosen hit show, or the field is open. */
    val inUse: Boolean get() = _open.value || _results.value != null || _selected.value != null

    /** The list is hidden behind the card of the chosen hit. */
    val showsList: Boolean get() = _selected.value == null && _results.value?.hits?.isNotEmpty() == true

    /** The quick choices show while nothing is typed and no hit is open. */
    val showsCategories: Boolean get() = _open.value && _selected.value == null && _text.value.isBlank()

    /** While the field or the list is open, a tap on the map sets nothing; only the dots answer. */
    val holdsMapTaps: Boolean get() = _open.value && _selected.value == null

    /** Hints below the list. */
    val notes: List<String>
        get() {
            val results = _results.value ?: return emptyList()
            val notes = results.unsearchable.map(SearchTexts::unsearchable).toMutableList()
            if (results.ascentIgnored) notes += SearchTexts.ASCENT_IGNORED
            if (results.hits.all { it.outside }) notes.add(0, SearchTexts.NOTHING_INSIDE)
            return notes
        }

    fun setOpen(on: Boolean) {
        _open.value = on
    }

    fun setText(value: String) {
        if (value == _text.value) return
        _text.value = value
        typed()
    }

    private fun typed() {
        typing?.cancel()
        clearSelection()
        _category.value = null
        val query = _text.value.trim()
        if (query.codePointCount(0, query.length) < MIN_CHARS) {
            request++
            anchor = null
            show(null)
            return
        }
        typing = scope.launch {
            delay(typingDelayMs)
            run { near, radius -> backend.text(query, near, radius, LIMIT, null) }
        }
    }

    fun chooseCategory(key: String) {
        typing?.cancel()
        clearSelection()
        _category.value = key
        run { near, radius -> backend.category(key, near, radius, LIMIT, null) }
    }

    private fun run(work: (LatLon, Double) -> SearchResults) {
        if (released) return
        request++
        val number = request
        val current = anchor ?: Anchor(map.searchCentre, map.searchRadiusM).also { anchor = it }
        scope.launch {
            val answer = try {
                withContext(worker) {
                    // Queued behind another search and superseded meanwhile: the core is not asked.
                    if (number != request) null else work(current.centre, current.radiusM)
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                null
            }
            if (number != request) return@launch
            show(answer)
        }
    }

    private fun show(results: SearchResults?) {
        _results.value = results
        drawDots()
    }

    private fun drawDots() {
        if (released) return
        val hits = _results.value?.hits.orEmpty()
        val chosen = _selected.value
        map.showSearchHits(hits.map(::coordinate), chosen?.let { hits.indexOfFirst { hit -> same(hit, chosen) } }?.takeIf { it >= 0 })
    }

    /** The same thing found. */
    private fun same(a: SearchHit, b: SearchHit) = a.kind == b.kind && a.name == b.name && a.lat == b.lat && a.lon == b.lon

    private fun coordinate(hit: SearchHit) = LatLon(hit.lat, hit.lon)

    /** A dot on the map was tapped. */
    fun tappedDot(index: Int) {
        _results.value?.hits?.getOrNull(index)?.let(::select)
    }

    fun select(hit: SearchHit) {
        // A search still under way must not open its list over the card.
        typing?.cancel()
        request++
        if (returnTo == null) returnTo = map.searchCamera
        _selected.value = hit
        _open.value = false
        drawDots()
        if (!released) map.showSearchResult(coordinate(hit), topInset)
    }

    /** From the chosen hit back to the list and the view it was opened from, without searching. */
    fun back() {
        val camera = returnTo
        clearSelection()
        if (_text.value.isBlank()) _open.value = true
        drawDots()
        if (camera != null && !released) map.moveSearchCamera(camera)
    }

    /**
     * The back gesture: from the card to the list, from the list or the open field to a closed
     * search. False when the search is not in use; the sheet's turn then.
     */
    fun backGesture(): Boolean {
        if (_selected.value != null) {
            back()
            return true
        }
        if (!inUse) return false
        close()
        return true
    }

    /** The map was moved by something other than the search. */
    fun mapMoved() {
        anchor = null
    }

    /** Empties the search and closes the panel. */
    fun close() {
        _open.value = false
        if (_text.value.isEmpty()) typed() else setText("")
    }

    private fun clearSelection() {
        returnTo = null
        _selected.value = null
    }

    /** The screen is gone for good: no answer touches the map any more and the search thread ends. */
    fun release() {
        released = true
        request++
        typing?.cancel()
        worker.close()
    }

    companion object {
        const val MIN_CHARS = 2
        val LIMIT = 30u
    }
}
