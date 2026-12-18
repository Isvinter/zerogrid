package de.zeibig.zerogrid.trail.map

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path

/**
 * Small pictograms for the points of interest: the shapes and colours of `drawIcon`
 * in apps/base/ui/src/map.ts, which the styles ask for by name.
 */
object Icons {
    val names = listOf("peak", "saddle", "hut", "shelter", "viewpoint", "spring")

    /** The desktop draws 32 × 32 pixels at pixel ratio 2, so 16 dp on the map. */
    private const val SIZE_DP = 16
    /** More pixels than the display needs, for the sharper ones. */
    private const val SHARPNESS = 3
    private val house = listOf(16 to 5, 28 to 15, 25 to 15, 25 to 26, 7 to 26, 7 to 15, 4 to 15)

    /** The picture for the map; its density tells MapLibre how many pixels make a dp. Null for an unknown name. */
    fun bitmap(name: String, density: Float): Bitmap? {
        val colour: Int
        val path: Path
        when (name) {
            "peak" -> { colour = 0x4a3b28; path = polygon(listOf(16 to 6, 27 to 25, 5 to 25)) }
            "saddle" -> { colour = 0x6d5a43; path = polygon(listOf(5 to 9, 16 to 16, 27 to 9, 27 to 14, 16 to 22, 5 to 14)) }
            "hut" -> { colour = 0xa3261f; path = polygon(house) }
            "shelter" -> { colour = 0x6d5a43; path = polygon(house) }
            "viewpoint" -> { colour = 0x6d5a43; path = polygon(listOf(16 to 24, 4 to 10, 28 to 10)) }
            "spring" -> { colour = 0x2f7fc4; path = Path().apply { addCircle(16f, 16f, 7f, Path.Direction.CW) } }
            else -> return null
        }
        val pixels = Math.round(SIZE_DP * density * SHARPNESS)
        val bitmap = Bitmap.createBitmap(pixels, pixels, Bitmap.Config.ARGB_8888)
        // MapLibre reads the pixel ratio from the density.
        bitmap.density = Math.round(160 * density * SHARPNESS)
        val canvas = Canvas(bitmap)
        // The shapes are given in the desktop's 32 × 32 grid.
        canvas.scale(pixels / 32f, pixels / 32f)
        // The white outline first, the fill over its inner half.
        val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        paint.style = Paint.Style.STROKE
        paint.strokeJoin = Paint.Join.ROUND
        paint.strokeWidth = 3f
        paint.color = Color.WHITE
        canvas.drawPath(path, paint)
        paint.style = Paint.Style.FILL
        paint.color = Color.rgb(colour shr 16 and 0xff, colour shr 8 and 0xff, colour and 0xff)
        canvas.drawPath(path, paint)
        return bitmap
    }

    private fun polygon(points: List<Pair<Int, Int>>): Path = Path().apply {
        points.forEachIndexed { index, (x, y) -> if (index == 0) moveTo(x.toFloat(), y.toFloat()) else lineTo(x.toFloat(), y.toFloat()) }
        close()
    }
}
