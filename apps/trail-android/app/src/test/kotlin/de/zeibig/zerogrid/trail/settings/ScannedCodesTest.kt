package de.zeibig.zerogrid.trail.settings

import com.google.zxing.BarcodeFormat
import com.google.zxing.EncodeHintType
import com.google.zxing.qrcode.QRCodeWriter
import de.zeibig.zerogrid.core.ScannedCode
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ScannedCodesTest {
    private val pairCode = "zerogrid://pair?v=1&a=http://192.0.2.1:8080/&b=x&d=y&k=00"
    private val pair = { text: String -> if (text == pairCode) "http://192.0.2.1:8080/" else null }
    private val account = { text: String ->
        when {
            text.startsWith("zerogrid://login?") -> ScannedCode.Login("CODE", "http://10.8.0.1:8770/")
            text == "zerogrid://invite?with" -> ScannedCode.Invite("CODE", "http://10.8.0.1:8770/")
            text.startsWith("zerogrid://invite?") -> ScannedCode.Invite("CODE", null)
            else -> ScannedCode.Other
        }
    }

    private fun found(text: String) = foundAddress(text, pair, account)

    @Test fun aPairingCodeGivesOnlyTheAddressOfBase() {
        assertEquals(FoundAddress.Base("http://192.0.2.1:8080/"), found(pairCode))
        // A line break around the code is none of its content.
        assertEquals(FoundAddress.Base("http://192.0.2.1:8080/"), found(" $pairCode\n"))
    }

    @Test fun aPlainAddressIsBase() {
        assertEquals(FoundAddress.Base("http://192.0.2.20:8765/"), found("http://192.0.2.20:8765/"))
        assertEquals(FoundAddress.Base("https://karten.example/catalog.json"), found("https://karten.example/catalog.json"))
        assertEquals(FoundAddress.Base("http://10.0.0.5:8765/"), found(" http://10.0.0.5:8765/\n"))
    }

    @Test fun anAccountCodeGivesOnlyTheServer() {
        assertEquals(FoundAddress.Server("http://10.8.0.1:8770/"), found("zerogrid://login?s=x&c=y"))
        assertEquals(FoundAddress.Server("http://10.8.0.1:8770/"), found("zerogrid://invite?with"))
        // The result holds no trace of the code itself.
        assertEquals("Server(address=http://10.8.0.1:8770/)", found("zerogrid://login?s=x&c=y").toString())
    }

    @Test fun otherCodesAreForeign() {
        assertNull(found("zerogrid://invite?without"))
        assertNull(found("WIFI:S:x;;"))
        assertNull(found(""))
        assertNull(found("hello"))
        assertNull(found("ftp://h/"))
        assertNull(found("http://"))
        assertNull(found("http://192.168.1.5:8765/ und mehr"))
        assertNull(found("192.168.1.5:8765"))
        // A pairing code of another form is not one.
        assertNull(found("zerogrid://pair?v=2"))
    }

    @Test fun readsAGeneratedQrCodeThroughTheAnalyzersFunction() {
        for (text in listOf(pairCode, "http://192.0.2.20:8765/")) {
            val matrix = QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, 300, 300, mapOf(EncodeHintType.MARGIN to 2))
            val luma = ByteArray(300 * 300) { if (matrix[it % 300, it / 300]) 0 else 255.toByte() }
            assertEquals(text, readQr(luma, 300, 300, 300))
            // Camera rows are often padded: the row stride is wider than the picture.
            val padded = ByteArray(320 * 300) { 255.toByte() }
            for (y in 0 until 300) System.arraycopy(luma, y * 300, padded, y * 320, 300)
            assertEquals(text, readQr(padded, 320, 300, 300))
        }
    }

    @Test fun anImageWithoutACodeGivesNothing() {
        assertNull(readQr(ByteArray(200 * 200) { 128.toByte() }, 200, 200, 200))
    }
}
