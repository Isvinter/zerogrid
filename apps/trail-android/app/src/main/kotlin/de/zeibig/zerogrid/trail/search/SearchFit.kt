package de.zeibig.zerogrid.trail.search

import de.zeibig.zerogrid.core.LatLon
import kotlin.math.PI
import kotlin.math.atan
import kotlin.math.ln
import kotlin.math.log2
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin
import kotlin.math.sinh

/** Where the map looks. */
data class SearchCamera(val centre: LatLon, val zoom: Double)

/** Where the map has to look to show points inside the free part of the screen; sizes in dp. */
object SearchFit {
    const val MAX_ZOOM = 15.0
    private const val TILE_SIZE = 512.0

    fun camera(
        points: List<LatLon>,
        width: Double,
        height: Double,
        top: Double,
        left: Double,
        bottom: Double,
        right: Double,
        currentZoom: Double,
    ): SearchCamera? {
        if (points.isEmpty()) return null
        var minX = Double.POSITIVE_INFINITY
        var maxX = Double.NEGATIVE_INFINITY
        var minY = Double.POSITIVE_INFINITY
        var maxY = Double.NEGATIVE_INFINITY
        for (point in points) {
            val (x, y) = mercator(point)
            minX = min(minX, x)
            maxX = max(maxX, x)
            minY = min(minY, y)
            maxY = max(maxY, y)
        }
        val spanX = maxX - minX
        val spanY = maxY - minY
        val freeWidth = max(width - left - right, 1.0)
        val freeHeight = max(height - top - bottom, 1.0)
        val zoom = if (spanX <= 0 && spanY <= 0) {
            max(currentZoom, MAX_ZOOM)
        } else {
            val fitX = if (spanX > 0) log2(freeWidth / (spanX * TILE_SIZE)) else MAX_ZOOM
            val fitY = if (spanY > 0) log2(freeHeight / (spanY * TILE_SIZE)) else MAX_ZOOM
            max(min(min(fitX, fitY), MAX_ZOOM), 0.0)
        }
        val scale = TILE_SIZE * 2.0.pow(zoom)
        val x = (minX + maxX) / 2 - (left - right) / 2 / scale
        val y = ((minY + maxY) / 2 - (top - bottom) / 2 / scale).coerceIn(0.0, 1.0)
        return SearchCamera(
            LatLon(lat = atan(sinh(PI * (1 - 2 * y))) * 180 / PI, lon = x * 360 - 180),
            zoom,
        )
    }

    private fun mercator(point: LatLon): Pair<Double, Double> {
        val sine = sin(point.lat * PI / 180)
        return (point.lon + 180) / 360 to 0.5 - ln((1 + sine) / (1 - sine)) / (4 * PI)
    }
}
