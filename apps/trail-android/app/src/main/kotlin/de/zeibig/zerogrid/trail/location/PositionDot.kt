package de.zeibig.zerogrid.trail.location

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import org.maplibre.android.style.expressions.Expression
import org.maplibre.android.style.layers.CircleLayer
import org.maplibre.android.style.layers.Property
import org.maplibre.android.style.layers.PropertyFactory
import org.maplibre.android.style.layers.SymbolLayer
import org.maplibre.android.style.sources.GeoJsonSource
import org.maplibre.android.maps.Style
import org.maplibre.geojson.Feature
import org.maplibre.geojson.FeatureCollection
import org.maplibre.geojson.Point

/**
 * The own position on the map: a dot in the accent with a white rim and, while the compass is
 * reliable, a cone towards where the phone points; the sizes of `HeadingDotView` on the iPhone.
 * An own source and layers in the style, added again to every style that is loaded. What it is to
 * show is kept here, so that a style loaded later (Sommer/Winter, Hell/Dunkel) or a new map shows it too.
 */
class PositionDot(private val density: Float, private val accent: () -> Int) {
    private var style: Style? = null
    private var location: Location? = null
    private var heading: Double? = null

    /** Where the dot is to be, null if it is not shown. */
    val place: Location? get() = location

    /** The dot is in the style of the map now and has a place. For the device tests. */
    val onMap: Boolean get() = usable()?.getLayer(DOT) != null && location != null

    /** The map's style is loaded: put the source and the layers into it. */
    fun attach(style: Style) {
        this.style = style
        style.addImage(CONE_IMAGE, cone(accent()))
        style.addSource(GeoJsonSource(SOURCE, FeatureCollection.fromFeatures(emptyList())))
        // A soft shadow under the rim, as the iPhone's dot has.
        style.addLayer(
            CircleLayer(SHADOW, SOURCE).withProperties(
                PropertyFactory.circleRadius(RADIUS + RIM),
                PropertyFactory.circleColor(Color.BLACK),
                PropertyFactory.circleOpacity(0.3f),
                PropertyFactory.circleBlur(0.6f),
                PropertyFactory.circleTranslate(arrayOf(0f, 1f)),
                PropertyFactory.circlePitchAlignment(Property.CIRCLE_PITCH_ALIGNMENT_MAP),
            ),
        )
        // Rotating with the map is the symbol layer's own work; the cone only knows true north.
        style.addLayer(
            SymbolLayer(CONE, SOURCE).withFilter(Expression.has(HEADING)).withProperties(
                PropertyFactory.iconImage(CONE_IMAGE),
                PropertyFactory.iconRotate(Expression.get(HEADING)),
                PropertyFactory.iconRotationAlignment(Property.ICON_ROTATION_ALIGNMENT_MAP),
                PropertyFactory.iconAllowOverlap(true),
                PropertyFactory.iconIgnorePlacement(true),
            ),
        )
        // The stroke is centred on the edge, so the white rim lies half under the accent's disc.
        style.addLayer(
            CircleLayer(DOT, SOURCE).withProperties(
                PropertyFactory.circleRadius(RADIUS + RIM / 2),
                PropertyFactory.circleColor(accent()),
                PropertyFactory.circleStrokeWidth(RIM),
                PropertyFactory.circleStrokeColor(Color.WHITE),
            ),
        )
        render()
    }

    /**
     * The map is gone, or its style is being replaced; nothing touches the old style any more. What the dot
     * is to show stays, so that the next [attach] draws it.
     */
    fun detach() {
        style = null
    }

    /** Shows [location] with a cone towards [heading]; null removes them. */
    fun show(location: Location?, heading: Double?) {
        this.location = location
        this.heading = heading
        render()
    }

    /**
     * The style, if it may be touched: `setStyle` clears the old one at once, and a cleared style throws
     * on every access until the new one's callback has run [attach].
     */
    private fun usable(): Style? = style?.takeIf { it.isFullyLoaded }

    private fun render() {
        val style = usable() ?: return
        val source = style.getSourceAs<GeoJsonSource>(SOURCE) ?: return
        val place = location
        if (place == null) {
            source.setGeoJson(FeatureCollection.fromFeatures(emptyList()))
            return
        }
        val feature = Feature.fromGeometry(Point.fromLngLat(place.lon, place.lat))
        heading?.let { feature.addNumberProperty(HEADING, it) }
        source.setGeoJson(feature)
    }

    /** The cone as a picture with the dot's place in its middle, pointing up (north). */
    private fun cone(colour: Int): Bitmap {
        val side = Math.round(2 * LENGTH * density * SHARPNESS)
        val bitmap = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888)
        // MapLibre reads the pixel ratio from the density.
        bitmap.density = Math.round(160 * density * SHARPNESS)
        val middle = side / 2f
        val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        paint.color = Color.argb((OPACITY * 255).toInt(), Color.red(colour), Color.green(colour), Color.blue(colour))
        val reach = side / 2f
        val fan = Path().apply {
            moveTo(middle, middle)
            arcTo(RectF(middle - reach, middle - reach, middle + reach, middle + reach), -90f - ANGLE / 2, ANGLE.toFloat())
            close()
        }
        Canvas(bitmap).drawPath(fan, paint)
        return bitmap
    }

    companion object {
        const val SOURCE = "position"
        const val SHADOW = "position-shadow"
        const val CONE = "position-cone"
        const val DOT = "position-dot"
        private const val CONE_IMAGE = "position-cone-image"
        private const val HEADING = "heading"

        /** The disc in the accent and the white rim around it, in dp; the rim's width is added to the disc's radius. */
        private const val RADIUS = 9f
        private const val RIM = 3f

        /** The opening of the cone in degrees, its length from the middle in dp, and its opacity. */
        private const val ANGLE = 60
        private const val LENGTH = 46f
        private const val OPACITY = 0.35f

        /** More pixels than the display needs, for a sharper picture. */
        private const val SHARPNESS = 3
    }
}
