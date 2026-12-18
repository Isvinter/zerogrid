package de.zeibig.zerogrid.trail.map

import android.content.Context
import de.zeibig.zerogrid.core.CoreApp
import de.zeibig.zerogrid.core.CoreException
import de.zeibig.zerogrid.core.TileData
import java.io.IOException
import java.net.URLDecoder
import java.util.concurrent.atomic.AtomicInteger
import okhttp3.Interceptor
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Protocol
import okhttp3.Response
import okhttp3.ResponseBody.Companion.toResponseBody
import org.maplibre.android.MapLibre
import org.maplibre.android.module.http.HttpRequestUtil
import org.maplibre.android.offline.OfflineManager

/**
 * Answers `http://tiles.invalid/…` from the core and the bundled glyphs, so that
 * the map never needs a network. Same answers as the desktop's `tiles` scheme
 * and the iPhone's `TileURLProtocol`:
 *
 *     /<layer>/<z>/<x>/<y>       tile, or 204 if no region has it
 *     /fonts/<font>/<range>.pbf  glyph range bundled with the app
 *
 * Everything else is refused without calling `chain.proceed`, so no byte leaves the phone.
 */
class TileInterceptor(
    private val tile: (String) -> TileData?,
    private val font: (String) -> ByteArray?,
) : Interceptor {
    class Answer(val status: Int, val mime: String, val body: ByteArray)

    /** How the requests ended so far: with content, without, with an error. */
    val served = AtomicInteger()
    val empty = AtomicInteger()
    val failed = AtomicInteger()

    override fun intercept(chain: Interceptor.Chain): Response {
        val request = chain.request()
        val url = request.url
        val answer = if (url.host == HOST) answer(url.encodedPath) else Answer(403, NONE, ByteArray(0))
        when {
            answer.status == 200 && answer.body.isNotEmpty() -> served.incrementAndGet()
            answer.status == 200 || answer.status == 204 -> empty.incrementAndGet()
            else -> failed.incrementAndGet()
        }
        return Response.Builder()
            .request(request)
            .protocol(Protocol.HTTP_1_1)
            .code(answer.status)
            .message(MESSAGES[answer.status] ?: "")
            .header("Content-Type", answer.mime)
            .header("Cache-Control", "no-store")
            .body(answer.body.toResponseBody(answer.mime.toMediaType()))
            .build()
    }

    /** `encodedPath` as the request has it, with the leading slash. */
    fun answer(encodedPath: String): Answer {
        if (encodedPath.startsWith("/fonts/")) {
            // A range the app does not bundle is answered with an empty glyph set,
            // so labels render with what is there.
            val name = try {
                URLDecoder.decode(encodedPath.replace("+", "%2B"), "UTF-8").drop(1)
            } catch (_: IllegalArgumentException) {
                ""
            }
            val glyphs = if (name.isEmpty() || name.contains("..") || name.contains('\\')) null else font(name)
            return Answer(200, "application/x-protobuf", glyphs ?: ByteArray(0))
        }
        return try {
            val tile = tile(encodedPath)
            if (tile == null) Answer(204, NONE, ByteArray(0)) else Answer(200, tile.mime, tile.data)
        } catch (error: Exception) {
            // Whatever the core's call throws must not kill the OkHttp thread, and with it the app.
            if (error is CoreException.Failed && error.code == "tile_path") Answer(400, NONE, ByteArray(0))
            else Answer(500, NONE, ByteArray(0))
        }
    }

    companion object {
        const val HOST = "tiles.invalid"
        const val BASE = "http://$HOST/"
        private const val NONE = "application/octet-stream"
        private val MESSAGES = mapOf(200 to "OK", 204 to "No Content", 400 to "Bad Request", 403 to "Forbidden", 500 to "Internal Server Error")

        /** The interceptor of the running app, for the self-tests. */
        @Volatile var current: TileInterceptor? = null
            private set

        internal fun install(interceptor: TileInterceptor) {
            current = interceptor
        }
    }
}

/**
 * Makes MapLibre fetch its tiles and glyphs from the core. Call before the first map exists, once per process.
 * `tiles.invalid` is no real host: the interceptor answers before anything reaches the
 * network stack, which is also why Android's policy on cleartext traffic never comes into play.
 */
fun installMapNetwork(context: Context, core: () -> CoreApp) {
    val assets = context.applicationContext.assets
    val interceptor = TileInterceptor(
        // Asked at every tile: a test may open the core anew.
        tile = { core().tile(it) },
        font = { name ->
            try {
                assets.open(name).use { it.readBytes() }
            } catch (_: IOException) {
                null
            }
        },
    )
    TileInterceptor.install(interceptor)
    MapLibre.getInstance(context.applicationContext)
    HttpRequestUtil.setOkHttpClient(OkHttpClient.Builder().addInterceptor(interceptor).build())
    // Without a network MapLibre holds its requests back; ours never need one.
    MapLibre.setConnected(true)
    // The regions are the store; a second copy would go stale when a region is replaced.
    OfflineManager.getInstance(context.applicationContext).setMaximumAmbientCacheSize(0, object : OfflineManager.FileSourceCallback {
        override fun onSuccess() {}
        override fun onError(message: String) {}
    })
}
