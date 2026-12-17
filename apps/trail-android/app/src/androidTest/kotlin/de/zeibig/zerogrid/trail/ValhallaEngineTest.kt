package de.zeibig.zerogrid.trail

import android.content.Context
import android.os.SystemClock
import android.util.Log
import androidx.test.platform.app.InstrumentationRegistry
import de.zeibig.zerogrid.core.EngineFailure
import de.zeibig.zerogrid.core.LatLon
import de.zeibig.zerogrid.core.LegInput
import de.zeibig.zerogrid.core.OptionValue
import de.zeibig.zerogrid.core.PlanInput
import de.zeibig.zerogrid.core.planAddWaypoint
import de.zeibig.zerogrid.core.planEmpty
import de.zeibig.zerogrid.trail.core.CoreHost
import de.zeibig.zerogrid.trail.core.ValhallaMobileEngine
import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.Dispatchers
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test

/**
 * Routing through the core with valhalla-mobile. The tests with real routing data need the
 * package `isarwinkel-achensee` in /data/local/tmp (`scripts/test.sh` pushes it) and skip without.
 */
class ValhallaEngineTest {
    private val app: Context = InstrumentationRegistry.getInstrumentation().targetContext
    private val root = File(app.cacheDir, "valhalla-test")
    private lateinit var engine: ValhallaMobileEngine

    @Before fun setUp() {
        root.deleteRecursively()
        root.mkdirs()
        engine = ValhallaMobileEngine(app)
    }

    @After fun tearDown() {
        root.deleteRecursively()
    }

    /** Installs the package on a copy (the core moves the files it installs); returns the host and the routing data. */
    private fun installed(): Pair<CoreHost, String> {
        val source = File("/data/local/tmp/isarwinkel-achensee")
        assumeTrue("the package is not on the device", File(source, "routing.tar").isFile)
        val copy = File(root, "package")
        source.copyRecursively(copy)
        val host = CoreHost(File(root, "outdoor"), Dispatchers.Default)
        val region = host.core.installLocalRegion(copy.path)
        host.core.setValhallaEngine(engine)
        return host to host.routingTiles(region.id)
    }

    private fun hike(vararg points: Pair<Double, Double>): PlanInput {
        val leg = LegInput(
            profile = "hike",
            options = listOf(OptionValue("use_hills", 0.8), OptionValue("max_hiking_difficulty", 3.0)),
        )
        return points.fold(planEmpty()) { plan, (lat, lon) -> planAddWaypoint(plan, LatLon(lat, lon), leg) }
    }

    private fun referenceHike() = hike(47.6803 to 11.5741, 47.6625 to 11.5233, 47.645 to 11.556)

    private fun pedestrian(from: Pair<Double, Double>, to: Pair<Double, Double>) =
        """{"costing":"pedestrian","directions_type":"none","locations":""" +
            """[{"lat":${from.first},"lon":${from.second}},{"lat":${to.first},"lon":${to.second}}],"units":"kilometers"}"""

    @Test fun routesReferenceHike() {
        val (host, _) = installed()

        val started = SystemClock.elapsedRealtime()
        val plan = host.core.planRoute(referenceHike())
        val first = SystemClock.elapsedRealtime() - started

        assertEquals(plan.legs.map { it.errorMessage }.toString(), 0u, plan.total.failedLegs)
        assertEquals(12353.0, plan.total.distanceM, 124.0)
        assertEquals(2, plan.legs.size)
        assertTrue(plan.legs[0].line.size > 100)

        // A different question, so that the core cannot answer from what it kept.
        val later = SystemClock.elapsedRealtime()
        val other = host.core.planRoute(hike(47.6625 to 11.5233, 47.67 to 11.56))
        val second = SystemClock.elapsedRealtime() - later
        assertEquals(0u, other.total.failedLegs)
        Log.i("ValhallaEngineTest", "reference route: first ${first} ms (opens the tiles), later route ${second} ms")
    }

    @Test fun concurrentRoutesShareOneInstance() {
        val (_, tiles) = installed()
        val request = pedestrian(47.6803 to 11.5741, 47.6625 to 11.5233)
        val answers = java.util.Collections.synchronizedList(mutableListOf<String>())
        val failures = java.util.Collections.synchronizedList(mutableListOf<Throwable>())
        val pool = Executors.newFixedThreadPool(4)
        repeat(4) {
            pool.execute {
                try { answers += engine.route(tiles, request) } catch (e: Throwable) { failures += e }
            }
        }
        pool.shutdown()
        assertTrue(pool.awaitTermination(120, TimeUnit.SECONDS))

        assertEquals(emptyList<Throwable>(), failures)
        assertEquals(1, engine.opened)
        assertEquals(1, answers.toSet().size)
        assertTrue(answers[0].contains("\"trip\""))
    }

    @Test fun missingTilesFailTheLeg() {
        val (host, tiles) = installed()
        assertTrue(File(tiles).delete())

        val plan = host.core.planRoute(referenceHike())

        assertEquals(2u, plan.total.failedLegs)
        assertNotNull(plan.legs[0].errorCode)
        assertTrue(plan.legs[0].line.isEmpty())
    }

    @Test fun missingTilesAreNamedByTheEngine() {
        val missing = File(root, "nothing/routing.tar").path
        try {
            engine.route(missing, "{}")
            throw AssertionError("expected a failure")
        } catch (failure: EngineFailure.Failed) {
            assertTrue(failure.reason, failure.reason.contains("routing tiles are missing"))
        }
        assertEquals(0, engine.opened)
    }

    @Test fun versionMatchesThePackage() {
        assertEquals("3.9.1", engine.version())
    }

    @Test fun noRouteKeepsValhallasWords() {
        val (host, tiles) = installed()

        // The south-west corner of the region, where the data holds no way to it from here.
        val plan = host.core.planRoute(hike(47.6803 to 11.5741, 47.36 to 11.36))
        assertEquals(plan.legs.map { it.errorMessage }.toString(), 1u, plan.total.failedLegs)
        assertEquals(plan.legs.map { it.errorMessage }.toString(), "route_not_found", plan.legs[0].errorCode)

        // Outside the region's routing data (the core itself would not ask): Valhalla's words arrive as they are.
        try {
            engine.route(tiles, pedestrian(47.6803 to 11.5741, 48.9 to 13.4))
            throw AssertionError("expected a failure")
        } catch (failure: EngineFailure.Failed) {
            Log.i("ValhallaEngineTest", "outside the data: ${failure.reason}")
            assertTrue(failure.reason, failure.reason.contains("No suitable edges") || failure.reason.contains("No path could be found"))
        }
    }

    @Test fun forgetOpensWhatLiesThereNow() {
        val (_, tiles) = installed()
        val request = pedestrian(47.6803 to 11.5741, 47.6625 to 11.5233)
        engine.route(tiles, request)
        engine.route(tiles, request)
        assertEquals(1, engine.opened)

        // The file is gone: the open instance goes on, a new one finds nothing.
        assertTrue(File(tiles).delete())
        assertTrue(engine.route(tiles, request).contains("\"trip\""))
        engine.forget(tiles)
        try {
            engine.route(tiles, request)
            throw AssertionError("expected a failure")
        } catch (failure: EngineFailure.Failed) {
            assertTrue(failure.reason, failure.reason.contains("routing tiles are missing"))
        }

        // Back again: a request after forget opens what lies there now.
        File("/data/local/tmp/isarwinkel-achensee/routing.tar").copyTo(File(tiles))
        assertTrue(engine.route(tiles, request).contains("\"trip\""))
        assertEquals(2, engine.opened)

        // Another path lets go of nothing.
        engine.forget(File(root, "other/routing.tar").path)
        engine.route(tiles, request)
        assertEquals(2, engine.opened)
    }

    @Test fun forgetWhileOthersRouteNeitherCrashesNorHangs() {
        val (_, tiles) = installed()
        val request = pedestrian(47.6803 to 11.5741, 47.6625 to 11.5233)
        val stop = AtomicBoolean(false)
        val failures = java.util.Collections.synchronizedList(mutableListOf<Throwable>())
        val routed = java.util.concurrent.atomic.AtomicInteger()
        val ready = CountDownLatch(1)
        val pool = Executors.newFixedThreadPool(2)
        repeat(2) {
            pool.execute {
                try {
                    while (!stop.get()) {
                        assertTrue(engine.route(tiles, request).contains("\"trip\""))
                        routed.incrementAndGet()
                        ready.countDown()
                    }
                } catch (e: Throwable) { failures += e }
            }
        }
        assertTrue(ready.await(60, TimeUnit.SECONDS))
        // Each forget has to wait for a running request; none may use an instance after it was closed.
        repeat(8) {
            val before = routed.get()
            engine.forget(tiles)
            val end = SystemClock.elapsedRealtime() + 60_000
            while (routed.get() < before + 2 && failures.isEmpty()) {
                assertTrue("no request completed after forget", SystemClock.elapsedRealtime() < end)
                Thread.sleep(10)
            }
        }
        stop.set(true)
        pool.shutdown()
        assertTrue("a request hangs", pool.awaitTermination(60, TimeUnit.SECONDS))

        assertEquals(emptyList<Throwable>(), failures)
        assertTrue("opened ${engine.opened}", engine.opened >= 2)
    }
}
