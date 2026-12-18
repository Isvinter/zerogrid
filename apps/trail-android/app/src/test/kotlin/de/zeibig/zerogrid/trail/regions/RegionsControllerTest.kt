package de.zeibig.zerogrid.trail.regions

import de.zeibig.zerogrid.core.CoreException
import de.zeibig.zerogrid.core.RegionEntry
import de.zeibig.zerogrid.core.RegionList
import de.zeibig.zerogrid.trail.core.CoreHost
import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/** The region manager against the real core and `share-serve` on this machine. */
class RegionsControllerTest {
    @get:Rule val folder = TemporaryFolder()
    private val servers = mutableListOf<ShareServer>()
    private val main = Executors.newSingleThreadExecutor()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    @After fun cleanUp() {
        servers.forEach { it.stop() }
        scope.cancel()
        main.shutdownNow()
    }

    private fun server(vararg seeds: String, port: Int = ShareServer.freePort(), throttle: Int? = null): ShareServer =
        ShareServer.start(folder.newFolder(), seeds.toList(), port, throttle).also { servers += it }

    /** What the engine was told to forget: the region and whether its folder was still there. */
    private class Forgotten(val id: String, val fileThere: Boolean)

    private class Rig(val host: CoreHost, val controller: RegionsController, val forgotten: List<Forgotten>)

    private fun rig(wrap: (RegionCore) -> RegionCore = { it }): Rig {
        val host = CoreHost(folder.newFolder("outdoor"), main.asCoroutineDispatcher())
        val forgotten = java.util.Collections.synchronizedList(mutableListOf<Forgotten>())
        val controller = RegionsController(
            core = wrap(CoreRegions(host.core)),
            progress = host.regionProgress,
            forget = { id -> forgotten += Forgotten(id, File(host.regionsDir, id).isDirectory) },
            scope = scope,
        )
        return Rig(host, controller, forgotten)
    }

    private fun until(what: String, seconds: Int = 30, condition: () -> Boolean) {
        val end = System.nanoTime() + TimeUnit.SECONDS.toNanos(seconds.toLong())
        while (!condition()) {
            if (System.nanoTime() > end) throw AssertionError("Timed out waiting for $what")
            Thread.sleep(25)
        }
    }

    private fun Rig.offered(id: String) {
        until("$id offered") { controller.offered.value.any { it.id == id } }
    }

    private fun Rig.installed(id: String) {
        until("$id installed") { controller.installed.value.any { it.id == id } && controller.downloads.value.isEmpty() }
    }

    @Test fun installsFromTheShare() {
        val share = server("mini")
        val rig = rig()
        val reloads = mutableListOf<List<Double>?>()
        scope.launch { rig.controller.reloads.collect { synchronized(reloads) { reloads += it } } }
        rig.controller.setSource(share.address)
        rig.offered("mini")
        assertEquals("http://${share.address}/", rig.controller.source.value)
        rig.controller.install("mini")
        assertTrue(rig.controller.downloads.value.containsKey("mini"))
        rig.installed("mini")
        assertNull(rig.controller.error.value)
        assertTrue(File(rig.host.regionsDir, "mini").isDirectory)
        until("the offer to go") { rig.controller.offered.value.none { it.id == "mini" } }
        until("the map to be told") { synchronized(reloads) { reloads.isNotEmpty() } }
        assertTrue(rig.controller.bounds.value != null)
        assertTrue(rig.controller.attribution.value.isNotEmpty())
        // Installing makes the engine let go of the tiles, before and after.
        assertTrue(rig.forgotten.all { it.id == "mini" } && rig.forgotten.size >= 2)
    }

    @Test fun rescanSeesARegionInstalledBehindTheBack() {
        val rig = rig()
        val reloads = mutableListOf<List<Double>?>()
        scope.launch { rig.controller.reloads.collect { synchronized(reloads) { reloads += it } } }
        assertTrue(rig.controller.installed.value.isEmpty())
        val pkg = folder.newFolder("pkg")
        File("../../../fixtures/regions/mini").copyRecursively(pkg, overwrite = true)
        rig.host.core.installLocalRegion(pkg.path)
        assertTrue("the controller does not know yet", rig.controller.installed.value.isEmpty())
        rig.controller.rescan()
        until("the region to show") { rig.controller.installed.value.any { it.id == "mini" } && rig.controller.bounds.value != null }
        assertTrue(rig.controller.attribution.value.isNotEmpty())
        until("the map to be told") { synchronized(reloads) { reloads.isNotEmpty() } }
        assertTrue("the engine was told: ${rig.forgotten.map { it.id }}", rig.forgotten.any { it.id == "mini" })
    }

    @Test fun hiddenRegionStaysInstalled() {
        val share = server("mini")
        val rig = rig()
        rig.controller.setSource(share.address)
        rig.offered("mini")
        rig.controller.install("mini")
        rig.installed("mini")
        rig.controller.setEnabled("mini", false)
        until("the region to be hidden for good") { rig.host.core.overview().regions.any { it.id == "mini" && !it.enabled } }
        assertEquals(listOf("mini"), rig.controller.installed.value.map { it.id })
        assertEquals(false, rig.controller.installed.value.single().enabled)
        // The map's bounds follow the reload that comes after the core's change, so wait for it.
        until("the map to let go of the hidden region") { rig.controller.bounds.value == null }
        rig.controller.setEnabled("mini", true)
        until("the region to show again") { rig.controller.bounds.value != null }
        assertTrue(File(rig.host.regionsDir, "mini").isDirectory)
    }

    @Test fun deleteForgetsTheEngine() {
        val share = server("mini")
        val rig = rig()
        rig.controller.setSource(share.address)
        rig.offered("mini")
        rig.controller.install("mini")
        rig.installed("mini")
        val before = rig.forgotten.size
        rig.controller.delete("mini")
        until("the region to go") { rig.controller.installed.value.isEmpty() }
        val calls = rig.forgotten.drop(before)
        assertTrue("the engine was not told: $calls", calls.isNotEmpty())
        // The first call comes while the folder is still there: the engine lets go of it, then it goes.
        assertTrue(calls.first().fileThere)
        assertTrue(!File(rig.host.regionsDir, "mini").exists())
        // It is offered again.
        until("the offer to come back") { rig.controller.offered.value.any { it.id == "mini" } || run { rig.controller.refresh(); false } }
    }

    @Test fun cancelledDownloadGoesOn() {
        val share = server("mini-contours", throttle = 200)
        val rig = rig()
        rig.controller.setSource(share.address)
        rig.offered("mini-contours")
        rig.controller.install("mini-contours")
        until("the first progress") { (rig.controller.downloads.value["mini-contours"]?.done ?: 0uL) > 0uL }
        rig.controller.cancel("mini-contours")
        until("the download to stop") { rig.controller.downloads.value.isEmpty() }
        // Stopping is no failure.
        assertNull(rig.controller.error.value)
        assertTrue(rig.controller.installed.value.isEmpty())

        val seen = java.util.Collections.synchronizedList(mutableListOf<Download>())
        scope.launch { rig.controller.downloads.collect { map -> map["mini-contours"]?.let { seen += it } } }
        rig.controller.install("mini-contours")
        rig.installed("mini-contours")
        val first = seen.first { it.total > 0uL }
        assertTrue("the second load began at 0 again: $first", first.done > 0uL)
        assertNull(rig.controller.error.value)
    }

    @Test fun lostConnectionSaysSoAndGoesOn() {
        val port = ShareServer.freePort()
        val first = server("mini-contours", port = port, throttle = 200)
        val rig = rig()
        rig.controller.setSource(first.address)
        rig.offered("mini-contours")
        rig.controller.install("mini-contours")
        until("the first progress") { (rig.controller.downloads.value["mini-contours"]?.done ?: 0uL) > 0uL }
        first.stop()
        until("the failure to be told") { rig.controller.error.value != null }
        assertTrue(rig.controller.error.value!!, rig.controller.error.value!!.startsWith("Laden fehlgeschlagen – Verbindung unterbrochen"))
        until("the download to end") { rig.controller.downloads.value.isEmpty() }
        assertTrue(rig.controller.installed.value.isEmpty())

        server("mini-contours", port = port)
        rig.controller.install("mini-contours")
        assertNull(rig.controller.error.value)
        rig.installed("mini-contours")
        assertNull(rig.controller.error.value)
    }

    @Test fun slowCatalogDoesNotReplaceNewer() {
        val old = RegionList("http://old/", null, "", null, emptyList())
        val new = RegionList(
            "http://new/", null, "", null,
            listOf(RegionEntry("x", "X", 1uL, "1", null, "available", true)),
        )
        val slowStarted = CountDownLatch(1)
        val release = CountDownLatch(1)
        var calls = 0
        val rig = rig { real ->
            object : RegionCore by real {
                override fun regions(): RegionList {
                    val call = synchronized(this) { ++calls }
                    if (call == 1) {
                        slowStarted.countDown()
                        release.await(30, TimeUnit.SECONDS)
                        return old
                    }
                    return new
                }
            }
        }
        rig.controller.refresh()
        assertTrue(slowStarted.await(10, TimeUnit.SECONDS))
        rig.controller.refresh()
        until("the newer reading") { rig.controller.list.value === new && !rig.controller.reading.value }
        release.countDown()
        Thread.sleep(300)
        assertEquals("http://new/", rig.controller.source.value)
        assertEquals(listOf("x"), rig.controller.offered.value.map { it.id })
    }

    @Test fun fullDiskKeepsTheOldVersion() {
        val share = server("mini")
        var failing = false
        val rig = rig { real ->
            object : RegionCore by real {
                override fun installRegion(id: String) =
                    if (failing) throw CoreException.Failed("region_io", "No space left on device") else real.installRegion(id)
            }
        }
        rig.controller.setSource(share.address)
        rig.offered("mini")
        rig.controller.install("mini")
        rig.installed("mini")
        val before = rig.controller.installed.value
        failing = true
        rig.controller.install("mini")
        until("the failure to be told") { rig.controller.error.value != null }
        assertEquals("Kartendaten können nicht gelesen oder geschrieben werden (No space left on device)", rig.controller.error.value)
        until("the download to end") { rig.controller.downloads.value.isEmpty() }
        assertEquals(before, rig.controller.installed.value)
        assertTrue(File(rig.host.regionsDir, "mini").isDirectory)
    }

    @Test fun cancelBeforeTheCoreHasStartedLoadingStillCancels() {
        // The core registers its cancel flag only after it read the catalogs; a cancel in that window is lost there.
        val share = server("mini-contours", throttle = 200)
        val release = CountDownLatch(1)
        val rig = rig { real ->
            object : RegionCore by real {
                override fun installRegion(id: String): de.zeibig.zerogrid.core.RegionSummary {
                    release.await(30, TimeUnit.SECONDS)
                    return real.installRegion(id)
                }
            }
        }
        rig.controller.setSource(share.address)
        rig.offered("mini-contours")
        rig.controller.install("mini-contours")
        rig.controller.cancel("mini-contours")
        release.countDown()
        until("the download to end") { rig.controller.downloads.value.isEmpty() }
        assertNull(rig.controller.error.value)
        assertTrue("it ran to the end", rig.controller.installed.value.isEmpty())
        // A later load works and goes on from what is there.
        rig.controller.install("mini-contours")
        rig.installed("mini-contours")
        assertNull(rig.controller.error.value)
    }
}
