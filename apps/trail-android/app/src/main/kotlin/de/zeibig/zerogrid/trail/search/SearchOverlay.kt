package de.zeibig.zerogrid.trail.search

import android.graphics.Color
import android.graphics.PointF
import android.os.SystemClock
import de.zeibig.zerogrid.core.LatLon
import kotlin.math.hypot
import org.maplibre.android.camera.CameraUpdateFactory
import org.maplibre.android.geometry.LatLng
import org.maplibre.android.maps.MapLibreMap
import org.maplibre.android.maps.MapView
import org.maplibre.android.maps.Style
import org.maplibre.android.style.expressions.Expression
import org.maplibre.android.style.layers.CircleLayer
import org.maplibre.android.style.layers.PropertyFactory
import org.maplibre.android.style.sources.GeoJsonSource
import org.maplibre.geojson.Feature
import org.maplibre.geojson.FeatureCollection
import org.maplibre.geojson.Point

/**
 * The search hits on the map: a dot for each, the chosen one larger (`SearchOverlay` on the iPhone).
 * Drawing and camera only; what a tap means decides the [SearchController]. Like the position dot it
 * keeps what it is to show, puts its source and layers into every style that is loaded, and touches
 * neither a map that is gone nor a style that is not fully loaded.
 */
class SearchOverlay(private val density: Float, private val fallback: () -> LatLon) : SearchMap {
    private var map: MapLibreMap? = null
    private var view: MapView? = null
    private var style: Style? = null
    private var points: List<LatLon> = emptyList()
    private var selected: Int? = null
    private var searchMoveEnds = 0L

    /** The last place the map looked at, for a search while no map is there. */
    private var lastCamera: SearchCamera? = null

    /** The map started moving for another reason than the search. */
    var onOtherMove: (() -> Unit)? = null

    /** From the lower edge of the screen to the lowest point a result may be shown at, in dp. */
    var fitBottomDp = 190.0

    /** The dots are in the style of the map now. For the device tests. */
    val onMap: Boolean get() = usable()?.getLayer(DOTS) != null

    /** How many dots there are to show; for the device tests. */
    val dotCount: Int get() = points.size

    fun attach(map: MapLibreMap, view: MapView) {
        this.map = map
        this.view = view
        style = null
    }

    /** The map view is gone; what it showed is not touched any more. What the dots are to show stays. */
    fun detach() {
        remember()
        map = null
        view = null
        style = null
    }

    /** The map's style is loaded: put the source and the layers into it. */
    fun attachStyle(style: Style) {
        this.style = style
        style.addSource(GeoJsonSource(SOURCE, features()))
        style.addLayer(
            CircleLayer(DOTS, SOURCE).withProperties(
                PropertyFactory.circleRadius(RADIUS),
                PropertyFactory.circleColor(RED),
                PropertyFactory.circleStrokeColor(Color.WHITE),
                PropertyFactory.circleStrokeWidth(RIM),
            ),
        )
        style.addLayer(
            CircleLayer(CHOSEN, SOURCE).withFilter(Expression.eq(Expression.get(SELECTED), Expression.literal(true))).withProperties(
                PropertyFactory.circleRadius(CHOSEN_RADIUS),
                PropertyFactory.circleColor(RED),
                PropertyFactory.circleStrokeColor(Color.WHITE),
                PropertyFactory.circleStrokeWidth(CHOSEN_RIM),
            ),
        )
    }

    /** `setStyle` clears the old style at once; nothing touches it until the new one is in. */
    fun detachStyle() {
        style = null
    }

    private fun usable(): Style? = style?.takeIf { it.isFullyLoaded }

    private fun features(): FeatureCollection = FeatureCollection.fromFeatures(
        points.mapIndexed { index, point ->
            Feature.fromGeometry(Point.fromLngLat(point.lon, point.lat)).also {
                it.addNumberProperty(INDEX, index)
                it.addBooleanProperty(SELECTED, index == selected)
            }
        },
    )

    private fun render() {
        usable()?.getSourceAs<GeoJsonSource>(SOURCE)?.setGeoJson(features())
    }

    /** The dot nearest to a tap at [point] (screen pixels), if the finger was on one. */
    fun dotAt(point: PointF): Int? {
        val map = map ?: return null
        val tolerance = TAP_TOLERANCE * density
        var best: Pair<Int, Double>? = null
        for ((index, dot) in points.withIndex()) {
            val at = map.projection.toScreenLocation(LatLng(dot.lat, dot.lon))
            val distance = hypot((at.x - point.x).toDouble(), (at.y - point.y).toDouble())
            if (distance <= tolerance && distance < (best?.second ?: Double.MAX_VALUE)) best = index to distance
        }
        return best?.first
    }

    /** Called when the camera starts to move: a move that is not the search's own ends the searched area. */
    fun cameraMoveStarted(byGesture: Boolean) {
        if (byGesture || SystemClock.elapsedRealtime() > searchMoveEnds) onOtherMove?.invoke()
    }

    private fun remember() {
        map?.cameraPosition?.let { position ->
            position.target?.let { lastCamera = SearchCamera(LatLon(it.latitude, it.longitude), position.zoom) }
        }
    }

    // SearchMap

    override val searchCentre: LatLon
        get() {
            remember()
            return lastCamera?.centre ?: fallback()
        }

    override val searchRadiusM: Double
        get() {
            val map = map ?: return FALLBACK_RADIUS_M
            val bounds = map.projection.visibleRegion.latLngBounds
            return bounds.center.distanceTo(bounds.northEast)
        }

    override val searchCamera: SearchCamera
        get() {
            remember()
            return lastCamera ?: SearchCamera(fallback(), 11.0)
        }

    override fun showSearchHits(points: List<LatLon>, selected: Int?) {
        this.points = points
        this.selected = selected
        render()
    }

    override fun showSearchResult(at: LatLon, topInset: Double) {
        val map = map ?: return
        val view = view ?: return
        val camera = SearchFit.camera(
            listOf(at), width = view.width / density.toDouble(), height = view.height / density.toDouble(),
            top = topInset + 24, left = 40.0, bottom = fitBottomDp, right = 40.0,
            currentZoom = map.cameraPosition.zoom,
        ) ?: return
        moveSearchCamera(camera)
    }

    override fun moveSearchCamera(camera: SearchCamera) {
        val map = map ?: return
        searchMoveEnds = SystemClock.elapsedRealtime() + MOVE_MS + 200
        map.animateCamera(
            CameraUpdateFactory.newLatLngZoom(LatLng(camera.centre.lat, camera.centre.lon), camera.zoom),
            MOVE_MS,
        )
    }

    companion object {
        const val SOURCE = "search-hits"
        const val DOTS = "search-hits-dots"
        const val CHOSEN = "search-hits-chosen"
        private const val INDEX = "index"
        private const val SELECTED = "selected"

        /** The red of the dots, and the sizes of the iPhone's: radius and white rim, in dp. */
        private val RED = Color.parseColor("#b3261e")
        private const val RADIUS = 7f
        private const val RIM = 2f
        private const val CHOSEN_RADIUS = 11f
        private const val CHOSEN_RIM = 3f

        /** How far from a dot, in dp, a finger still counts as on it. */
        private const val TAP_TOLERANCE = 24f

        /** A camera move of the search takes this long. */
        private const val MOVE_MS = 800
        private const val FALLBACK_RADIUS_M = 5_000.0
    }
}
