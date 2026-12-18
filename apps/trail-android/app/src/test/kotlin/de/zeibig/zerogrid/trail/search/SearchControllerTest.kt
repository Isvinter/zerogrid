package de.zeibig.zerogrid.trail.search

import de.zeibig.zerogrid.core.LatLon
import de.zeibig.zerogrid.core.RouteFrom
import de.zeibig.zerogrid.core.SearchResults
import de.zeibig.zerogrid.trail.sheet.SheetModel
import de.zeibig.zerogrid.trail.sheet.SheetStep
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

private class FakeMap : SearchMap {
    override var searchCentre = LatLon(-13.5, -72.0)
    override var searchRadiusM = 5_000.0
    override var searchCamera = SearchCamera(LatLon(-13.5, -72.0), 14.0)
    var dots: List<LatLon> = emptyList()
    var selectedDot: Int? = null
    var moves = 0
    var calls = 0
    val shown = mutableListOf<List<LatLon>>()

    override fun showSearchHits(points: List<LatLon>, selected: Int?) {
        calls++
        shown += points
        dots = points
        selectedDot = selected
    }

    override fun showSearchResult(at: LatLon, topInset: Double) {
        moves++
        searchCamera = SearchCamera(at, 15.0)
    }

    override fun moveSearchCamera(camera: SearchCamera) {
        moves++
        searchCamera = camera
    }
}

private class Calls {
    val all = CopyOnWriteArrayList<Pair<String, LatLon>>()
    val radii = CopyOnWriteArrayList<Double>()
    val threads = CopyOnWriteArrayList<Thread>()
    val from = CopyOnWriteArrayList<RouteFrom?>()

    fun add(text: String, near: LatLon, radius: Double, start: RouteFrom? = null) {
        from += start
        all += text to near
        radii += radius
        threads += Thread.currentThread()
    }
}

private fun answer(hits: List<de.zeibig.zerogrid.core.SearchHit>, ascentIgnored: Boolean = false) =
    SearchResults(hits = hits, unsearchable = emptyList(), radiusM = 5_000.0, ascentIgnored = ascentIgnored)

@OptIn(ExperimentalCoroutinesApi::class)
class SearchControllerTest {
    private val made = mutableListOf<SearchController>()

    @After fun tearDown() {
        made.forEach { it.release() }
    }

    private fun TestScope.controller(
        map: FakeMap,
        calls: Calls = Calls(),
        text: (String) -> SearchResults = { answer(listOf(hit("A"), hit("B", lat = -13.52))) },
    ): SearchController {
        val backend = SearchBackend(
            text = { query, near, radius, _, from ->
                calls.add(query, near, radius, from)
                text(query)
            },
            category = { key, near, radius, _, from ->
                calls.add(key, near, radius, from)
                answer(listOf(hit("Kategorie")))
            },
        )
        return SearchController(backend, map, backgroundScope, typingDelayMs = 10).also { made += it }
    }

    /** Lets the virtual clock run and the answers of the real search thread arrive. */
    private fun TestScope.settle(what: String, condition: () -> Boolean) {
        repeat(500) {
            testScheduler.advanceTimeBy(20)
            runCurrent()
            if (condition()) return
            Thread.sleep(10)
        }
        assertTrue(what, condition())
    }

    @Test fun olderAnswerDoesNotReplaceNewer() = runTest {
        val entered = CountDownLatch(1)
        val release = CountDownLatch(1)
        val map = FakeMap()
        val search = controller(map) { query ->
            if (query == "alt") {
                entered.countDown()
                release.await(5, TimeUnit.SECONDS)
            }
            answer(listOf(hit(query, lat = if (query == "alt") -13.7 else -13.5)))
        }
        search.setText("alt")
        settle("the old search to start") { entered.count == 0L }
        search.setText("neu")
        testScheduler.advanceTimeBy(50)
        runCurrent()
        release.countDown()
        settle("newer answer") { search.results.value?.hits?.firstOrNull()?.name == "neu" }
        Thread.sleep(100)
        runCurrent()
        assertEquals("neu", search.results.value?.hits?.first()?.name)
        assertTrue("the old answer was never drawn", map.shown.none { points -> points.any { it.lat == -13.7 } })
    }

    @Test fun searchesRunOneAfterTheOtherOffTheCallingThread() = runTest {
        val calls = Calls()
        val search = controller(FakeMap(), calls) { query ->
            answer(listOf(hit(query)))
        }
        search.setText("alt")
        settle("first") { calls.all.size == 1 }
        search.setText("neu")
        settle("second") { calls.all.size == 2 }
        assertEquals(1, calls.threads.toSet().size)
        assertFalse(calls.threads[0] === Thread.currentThread())
    }

    @Test fun shortTextDoesNotSearch() = runTest {
        val calls = Calls()
        val search = controller(FakeMap(), calls)
        search.setText("a")
        testScheduler.advanceTimeBy(80)
        runCurrent()
        Thread.sleep(50)
        runCurrent()
        assertTrue(calls.all.isEmpty())
        assertNull(search.results.value)
    }

    @Test fun hitsAppearAsDotsAndTheMapStays() = runTest {
        val map = FakeMap()
        val before = map.searchCamera
        val search = controller(map)
        search.setText("Hostel")
        settle("dots") { map.dots.size == 2 }
        search.chooseCategory("lodging")
        settle("category dots") { map.dots.size == 1 }
        assertEquals(0, map.moves)
        assertEquals(before, map.searchCamera)
    }

    @Test fun typingKeepsTheSearchArea() = runTest {
        val map = FakeMap()
        val calls = Calls()
        val search = controller(map, calls)
        search.setText("Hostel")
        settle("first search") { calls.all.size == 1 }
        // Opening a hit moves the map; the area stays the one searched.
        search.tappedDot(0)
        map.searchCentre = LatLon(-13.6, -72.0)
        map.searchRadiusM = 900.0
        search.back()
        search.setText("Pension")
        settle("second search") { calls.all.size == 2 }
        assertEquals(listOf(-13.5, -13.5), calls.all.map { it.second.lat })
        assertEquals(listOf(5_000.0, 5_000.0), calls.radii.toList())
    }

    @Test fun aMapMoveStartsANewSearchArea() = runTest {
        val map = FakeMap()
        val calls = Calls()
        val search = controller(map, calls)
        search.setText("Hostel")
        settle("first search") { calls.all.size == 1 }
        map.searchCentre = LatLon(-13.6, -72.0)
        search.mapMoved()
        search.setText("Hostels")
        settle("second search") { calls.all.size == 2 }
        assertEquals(-13.6, calls.all[1].second.lat, 0.0)
    }

    @Test fun backRestoresListAndOverview() = runTest {
        val map = FakeMap()
        val calls = Calls()
        val search = controller(map, calls)
        search.setText("Hostel")
        settle("dots") { map.dots.size == 2 }
        val overview = map.searchCamera
        search.tappedDot(0)
        assertEquals("A", search.selected.value?.name)
        assertEquals(0, map.selectedDot)
        assertFalse(search.showsList)
        search.tappedDot(1)
        assertEquals("B", search.selected.value?.name)
        search.back()
        assertNull(search.selected.value)
        assertTrue(search.showsList)
        assertEquals(overview, map.searchCamera)
        assertNull(map.selectedDot)
        assertEquals("Hostel", search.text.value)
        assertEquals(1, calls.all.size)
    }

    @Test fun backBringsTheCategoriesBack() = runTest {
        val map = FakeMap()
        val search = controller(map)
        search.setOpen(true)
        search.chooseCategory("lodging")
        settle("dots") { map.dots.size == 1 }
        search.tappedDot(0)
        assertFalse(search.showsCategories)
        search.back()
        assertTrue(search.showsCategories)
        assertEquals("lodging", search.category.value)
    }

    @Test fun categoryWithoutHitsSaysToZoomOut() = runTest {
        val backend = SearchBackend(
            text = { _, _, _, _, _ -> answer(emptyList()) },
            category = { _, _, _, _, _ -> answer(emptyList()) },
        )
        val search = SearchController(backend, FakeMap(), backgroundScope, typingDelayMs = 10).also { made += it }
        search.chooseCategory("fuel")
        settle("answer") { search.results.value != null }
        assertEquals(listOf("Nichts im Bereich. Zoome heraus."), search.notes)
    }

    @Test fun onlyFarPlacesSayToZoomOut() = runTest {
        val search = controller(FakeMap()) { answer(listOf(hit("Bozen", distance = 60_000.0, outside = true))) }
        search.setText("Bozen")
        settle("answer") { search.results.value != null }
        assertEquals(listOf("Nichts im Bereich. Zoome heraus."), search.notes)
        assertTrue(search.showsList)
    }

    @Test fun unsearchableRegionsAreNamed() = runTest {
        val search = controller(FakeMap()) { answer(listOf(hit("A"))).copy(unsearchable = listOf("Alt")) }
        search.setText("Hostel")
        settle("answer") { search.results.value != null }
        assertEquals(listOf("Alt ist nicht durchsuchbar. Baue die Region neu."), search.notes)
    }

    @Test fun openSearchHoldsMapTaps() = runTest {
        val search = controller(FakeMap())
        assertFalse(search.holdsMapTaps)
        search.setOpen(true)
        assertTrue(search.holdsMapTaps)
        search.setText("Hostel")
        settle("answer") { search.results.value != null }
        assertTrue(search.holdsMapTaps)
        search.tappedDot(0)
        assertFalse(search.holdsMapTaps)
        search.close()
        assertFalse(search.holdsMapTaps)
    }

    @Test fun closeEmptiesTheSearch() = runTest {
        val map = FakeMap()
        val search = controller(map)
        search.setText("Hostel")
        settle("dots") { map.dots.size == 2 }
        search.close()
        assertEquals("", search.text.value)
        assertNull(search.results.value)
        assertTrue(map.dots.isEmpty())
        assertFalse(search.open.value)
        assertFalse(search.inUse)
    }

    @Test fun backGestureGoesResultThenListThenClosed() = runTest {
        val map = FakeMap()
        val search = controller(map)
        assertFalse("nothing to go back from", search.backGesture())
        search.setText("Hostel")
        settle("dots") { map.dots.size == 2 }
        search.tappedDot(0)
        assertTrue(search.backGesture())
        assertNull(search.selected.value)
        assertTrue(search.showsList)
        assertTrue(search.backGesture())
        assertFalse(search.inUse)
        assertEquals("", search.text.value)
        assertFalse(search.backGesture())
    }

    @Test fun nothingTouchesTheMapAfterRelease() = runTest {
        val map = FakeMap()
        val search = controller(map)
        search.setText("Hostel")
        settle("dots") { map.dots.size == 2 }
        search.release()
        val calls = map.calls
        search.setText("Pension")
        search.close()
        testScheduler.advanceTimeBy(100)
        runCurrent()
        Thread.sleep(50)
        runCurrent()
        assertEquals(calls, map.calls)
    }

    @Test fun selectingWhileAnAnswerIsUnderWayKeepsTheCard() = runTest {
        val release = CountDownLatch(1)
        val entered = CountDownLatch(1)
        val map = FakeMap()
        val search = controller(map) { query ->
            if (query == "Pension") {
                entered.countDown()
                release.await(5, TimeUnit.SECONDS)
            }
            answer(listOf(hit(query), hit("B", lat = -13.52)))
        }
        search.setText("Hostel")
        settle("dots") { map.dots.size == 2 }
        search.setText("Pension")
        settle("search running") { entered.count == 0L }
        search.tappedDot(1)
        release.countDown()
        Thread.sleep(100)
        runCurrent()
        // The late answer must not open its list over the card.
        assertEquals("B", search.selected.value?.name)
        assertFalse(search.showsList)
    }

    @Test fun routesOffPassesNoRouteStart() = runTest {
        val calls = Calls()
        val search = controller(FakeMap(), calls)
        search.setText("Hostel")
        settle("text search") { calls.all.size == 1 }
        search.chooseCategory("lodging")
        settle("category search") { calls.all.size == 2 }
        assertEquals(listOf(null, null), calls.from.toList())
    }

    @Test fun aSearchSupersededBeforeItStartsNeverCallsTheCore() = runTest {
        val entered = CountDownLatch(1)
        val release = CountDownLatch(1)
        val calls = Calls()
        val search = controller(FakeMap(), calls) { query ->
            if (query == "alt") {
                entered.countDown()
                release.await(5, TimeUnit.SECONDS)
            }
            answer(listOf(hit(query)))
        }
        search.setText("alt")
        settle("the first search to block the thread") { entered.count == 0L }
        // "mitte" queues behind "alt" and is superseded by "neu" before the thread is free.
        search.setText("mitte")
        testScheduler.advanceTimeBy(50)
        runCurrent()
        search.setText("neu")
        testScheduler.advanceTimeBy(50)
        runCurrent()
        release.countDown()
        settle("the newest answer") { search.results.value?.hits?.firstOrNull()?.name == "neu" }
        assertEquals(listOf("alt", "neu"), calls.all.map { it.first })
    }

    @Test fun openingOrChoosingCollapsesTheSheet() = runTest {
        val sheet = SheetModel()
        val map = FakeMap()
        val search = controller(map)
        keepSheetClear(search, sheet, backgroundScope)
        sheet.setStep(SheetStep.HALF)
        search.setOpen(true)
        runCurrent()
        assertEquals(SheetStep.COLLAPSED, sheet.step.value)
        search.setText("Hostel")
        settle("hits") { map.dots.size == 2 }
        sheet.setStep(SheetStep.HALF)
        search.tappedDot(0)
        runCurrent()
        assertEquals("a chosen hit is not left behind a raised sheet", SheetStep.COLLAPSED, sheet.step.value)
    }
}
