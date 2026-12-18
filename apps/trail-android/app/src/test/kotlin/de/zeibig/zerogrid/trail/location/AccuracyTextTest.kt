package de.zeibig.zerogrid.trail.location

import org.junit.Assert.assertEquals
import org.junit.Test

class AccuracyTextTest {
    @Test fun metresBelowAKilometre() {
        assertEquals("± 12 m", accuracyText(12.0))
        assertEquals("± 12 m", accuracyText(11.6))
        assertEquals("± 1 m", accuracyText(0.2))
        assertEquals("± 999 m", accuracyText(999.0))
    }

    @Test fun kilometresFromAThousand() {
        assertEquals("± 1,0 km", accuracyText(1000.0))
        assertEquals("± 1,2 km", accuracyText(1234.0))
        assertEquals("± 12,5 km", accuracyText(12500.0))
    }
}
