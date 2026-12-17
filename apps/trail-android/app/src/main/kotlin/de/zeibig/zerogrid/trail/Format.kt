package de.zeibig.zerogrid.trail

import java.math.RoundingMode
import java.text.DecimalFormat
import java.text.DecimalFormatSymbols
import java.util.Locale
import kotlin.math.roundToInt

/** Numbers as the iPhone app and the desktop show them (`Plan/Format.swift`), in German. */
object Format {
    private val GERMAN = DecimalFormatSymbols(Locale.GERMANY)

    /** A number with exactly [digits] decimals: "1.234,6". */
    fun number(value: Double, digits: Int): String =
        DecimalFormat("#,##0" + if (digits > 0) "." + "0".repeat(digits) else "", GERMAN)
            .apply { roundingMode = RoundingMode.HALF_EVEN }
            .format(value)

    /** "850 m" below a kilometre, "12,35 km" from there on. */
    fun distance(metres: Double): String =
        if (metres < 1000) "${number(metres, 0)} m" else "${number(metres / 1000, 2)} km"

    /** A travel time such as "2:05 h". */
    fun hours(seconds: Double): String {
        val minutes = (seconds / 60).roundToInt()
        return "${minutes / 60}:${(minutes % 60).toString().padStart(2, '0')} h"
    }

    /**
     * The size of a region, such as "1,2 GB": decimal units like the iPhone's file sizes, with as
     * many decimals as the unit carries there (none up to KB, one for MB, two from GB on) and
     * no trailing zeros.
     */
    fun bytes(count: ULong): String {
        val units = listOf("KB", "MB", "GB", "TB")
        if (count < 1000uL) return "$count Byte"
        var value = count.toDouble()
        var unit = -1
        while (value >= 1000 && unit < units.lastIndex) {
            value /= 1000
            unit++
        }
        val digits = when (unit) { 0 -> 0; 1 -> 1; else -> 2 }
        val text = DecimalFormat("#,##0" + if (digits > 0) "." + "#".repeat(digits) else "", GERMAN)
            .apply { roundingMode = RoundingMode.HALF_EVEN }
            .format(value)
        return "$text ${units[unit]}"
    }

    /** The version of a region ("202611130000", the time it was built) as a date, "13.11.2026"; anything else as it is. */
    fun regionVersion(version: String): String {
        if (version.length != 12 || !version.all { it in '0'..'9' }) return version
        return "${version.substring(6, 8)}.${version.substring(4, 6)}.${version.substring(0, 4)}"
    }
}
