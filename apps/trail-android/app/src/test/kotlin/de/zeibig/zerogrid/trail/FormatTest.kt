package de.zeibig.zerogrid.trail

import org.junit.Assert.assertEquals
import org.junit.Test

/** The same texts as `FormatTests.swift` gives. */
class FormatTest {
    @Test fun distance() {
        assertEquals("850 m", Format.distance(850.0))
        assertEquals("0 m", Format.distance(0.0))
        assertEquals("1,00 km", Format.distance(1000.0))
        assertEquals("12,35 km", Format.distance(12353.0))
        assertEquals("1.234,57 km", Format.distance(1234567.0))
    }

    @Test fun number() {
        assertEquals("1.234,6", Format.number(1234.56, 1))
        assertEquals("3", Format.number(2.6, 0))
        assertEquals("10.000", Format.number(10000.0, 0))
        assertEquals("0,0", Format.number(0.0, 1))
    }

    @Test fun hours() {
        assertEquals("3:36 h", Format.hours(3.6 * 3600))
        assertEquals("2:05 h", Format.hours(7500.0))
        assertEquals("0:00 h", Format.hours(29.0))
        assertEquals("1:00 h", Format.hours(3599.0))
    }

    @Test fun bytesAreDecimal() {
        assertEquals("1,2 GB", Format.bytes(1_200_000_000uL))
        assertEquals("12,3 MB", Format.bytes(12_340_000uL))
        assertEquals("500 KB", Format.bytes(500_000uL))
        assertEquals("1,23 GB", Format.bytes(1_234_000_000uL))
        assertEquals("12 Byte", Format.bytes(12uL))
    }

    @Test fun regionVersionIsADate() {
        assertEquals("13.11.2026", Format.regionVersion("202611130000"))
        assertEquals("v2", Format.regionVersion("v2"))
        assertEquals("", Format.regionVersion(""))
    }
}
