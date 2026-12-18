package de.zeibig.zerogrid.trail.map

import de.zeibig.zerogrid.trail.core.CoreHost
import java.io.File
import kotlin.math.PI
import kotlin.math.asinh
import kotlin.math.pow
import kotlin.math.tan
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import org.junit.Assert.assertEquals
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

@OptIn(ExperimentalCoroutinesApi::class)
class TileInterceptorTest {
    @get:Rule val folder = TemporaryFolder()
    private lateinit var host: CoreHost
    private lateinit var client: OkHttpClient
    private lateinit var interceptor: TileInterceptor

    /** Where the glyphs of the repository lie; the app gets them as assets under `fonts/`. */
    private val mapAssets = File("../../../assets/map")

    @Before fun setUp() {
        host = CoreHost(folder.newFolder("outdoor"), UnconfinedTestDispatcher())
        val pkg = folder.newFolder("pkg")
        File("../../../fixtures/regions/mini").copyRecursively(pkg, overwrite = true)
        assertEquals("mini", host.core.installLocalRegion(pkg.path).id)
        interceptor = TileInterceptor(
            tile = { host.core.tile(it) },
            font = { name -> File(mapAssets, name).takeIf { it.isFile }?.readBytes() },
        )
        // No network is configured: whatever is not answered here would fail on its own.
        client = OkHttpClient.Builder().addInterceptor(interceptor).build()
    }

    private fun get(url: String): Response = client.newCall(Request.Builder().url(url).build()).execute()
    private fun getPath(path: String) = get(TileInterceptor.BASE + path)

    /** The tile at `zoom` around a place, as `z/x/y`. */
    private fun tile(zoom: Int, latitude: Double, longitude: Double): String {
        val n = 2.0.pow(zoom)
        val x = ((longitude + 180) / 360 * n).toInt()
        val y = ((1 - asinh(tan(latitude * PI / 180)) / PI) / 2 * n).toInt()
        return "$zoom/$x/$y"
    }

    @Test fun tileInsideRegionIs200() {
        // The middle of the fixture's bbox.
        val path = "basemap/" + tile(12, 47.575, 11.55)
        val expected = host.core.tile("/$path")!!

        getPath(path).use { response ->
            assertEquals(200, response.code)
            assertEquals(expected.mime, response.header("Content-Type"))
            assertEquals("no-store", response.header("Cache-Control"))
            val body = response.body!!.bytes()
            assertFalse(body.isEmpty())
            assertArrayEquals(expected.data, body)
        }
        assertEquals(1, interceptor.served.get())
    }

    @Test fun tileOutsideRegionIs204() {
        getPath("basemap/" + tile(12, 0.0, 0.0)).use { response ->
            assertEquals(204, response.code)
            assertEquals(0, response.body!!.bytes().size)
        }
        assertEquals(1, interceptor.empty.get())
    }

    @Test fun unknownLayerIs400() {
        getPath("nonsense/1/2/3").use { response ->
            assertEquals(400, response.code)
            assertEquals(0, response.body!!.bytes().size)
        }
        assertEquals(1, interceptor.failed.get())
    }

    @Test fun fontFromAssets() {
        getPath("fonts/Noto%20Sans%20Regular/0-255.pbf").use { response ->
            assertEquals(200, response.code)
            assertTrue(response.body!!.bytes().isNotEmpty())
        }
    }

    @Test fun missingFontRangeIsEmpty200() {
        getPath("fonts/Noto%20Sans%20Regular/1024-1279.pbf").use { response ->
            assertEquals(200, response.code)
            assertEquals(0, response.body!!.bytes().size)
        }
    }

    @Test fun fontPathCannotLeaveTheFonts() {
        // The style lies in the assets next to the fonts; here it is the one in the repository.
        assertTrue(File("../../../styles/topo-summer.json").isFile)
        val seen = mutableListOf<String>()
        val spy = TileInterceptor(tile = { null }, font = { seen += it; null })
        // OkHttp itself folds "%2E%2E" into the path before any interceptor sees it, so the
        // raw path is given to the interceptor's own answer as well.
        for (raw in listOf("/fonts/%2E%2E/styles/topo-summer.json", "/fonts/../styles/topo-summer.json", "/fonts/a/%2e%2e%2f%2e%2e/x")) {
            val answer = spy.answer(raw)
            assertEquals(raw, 200, answer.status)
            assertEquals(raw, 0, answer.body.size)
        }
        assertEquals("nothing outside the fonts was even looked up", emptyList<String>(), seen)
        // Through OkHttp the same request arrives as a plain, unknown path.
        getPath("fonts/%2E%2E/styles/topo-summer.json").use { assertEquals(0, it.body!!.bytes().size) }
    }

    @Test fun anyFailureOfTheCoreIs500() {
        val broken = TileInterceptor(tile = { throw IllegalStateException("boom") }, font = { null })
        assertEquals(500, broken.answer("/basemap/1/2/3").status)
        val client = OkHttpClient.Builder().addInterceptor(broken).build()
        client.newCall(Request.Builder().url(TileInterceptor.BASE + "basemap/1/2/3").build()).execute().use {
            assertEquals(500, it.code)
        }
        assertEquals(1, broken.failed.get())
    }

    @Test fun otherHostsAreRefused() {
        get("http://example.org/x").use { response ->
            assertEquals(403, response.code)
            assertEquals(0, response.body!!.bytes().size)
        }
        assertEquals(1, interceptor.failed.get())
    }
}
