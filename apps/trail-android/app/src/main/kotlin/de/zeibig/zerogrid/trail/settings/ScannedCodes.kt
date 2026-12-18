package de.zeibig.zerogrid.trail.settings

import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.BarcodeFormat
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.ReaderException
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import de.zeibig.zerogrid.core.ScannedCode

/** What a scanned code gives the maps: the address of Base at home or of the server. Never a key or a code. */
sealed interface FoundAddress {
    data class Base(val address: String) : FoundAddress
    data class Server(val address: String) : FoundAddress
}

/**
 * The address that [text] leads to, or null for a foreign code. [pairAddress] is the core's
 * reading of the pairing code of Base; [account] its reading of an account code. Trail on
 * Android does not pair and has no account yet, so the key of the pairing code and the code of
 * an account are dropped here, and only the address is kept.
 */
fun foundAddress(text: String, pairAddress: (String) -> String?, account: (String) -> ScannedCode): FoundAddress? {
    val code = text.trim()
    pairAddress(code)?.let { return FoundAddress.Base(it) }
    if (looksLikeAccountCode(code)) {
        val server = when (val scanned = account(code)) {
            is ScannedCode.Login -> scanned.server
            is ScannedCode.Invite -> scanned.server
            ScannedCode.Other -> null
        }
        return server?.let { FoundAddress.Server(it) }
    }
    return acceptShareAddress(code)?.let { FoundAddress.Base(it) }
}

/** Only the beginning counts, as on the iPhone; the core reads the code itself. */
private fun looksLikeAccountCode(text: String): Boolean {
    val lower = text.lowercase()
    return lower.startsWith("zerogrid://invite?") || lower.startsWith("zerogrid://login?")
}

private val ADDRESS = Regex("^(https?)://([^/?#]*)", RegexOption.IGNORE_CASE)

/**
 * [scanned] if it is the address of the desktop's share: only `http://` and `https://`, with a
 * host, without spaces. This only sorts out foreign codes; the core puts the address into shape.
 */
internal fun acceptShareAddress(scanned: String): String? {
    val text = scanned.trim()
    if (text.isEmpty() || text.any { it.isWhitespace() }) return null
    val authority = ADDRESS.find(text)?.groupValues?.get(2) ?: return null
    val hostPart = authority.substringAfterLast('@')
    val host = if (hostPart.startsWith("[")) hostPart.substringBefore(']') + "]" else hostPart.substringBefore(':')
    return if (host.isEmpty() || host == "[]") null else text
}

private val reader = ThreadLocal.withInitial { QRCodeReader() }
private val hints = mapOf(
    DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE),
    DecodeHintType.TRY_HARDER to true,
)

/**
 * The text of the QR code in a grey picture, or null if there is none. [luma] holds one byte per
 * pixel with rows [rowStride] apart, as the camera's first plane does. Runs on the analyzer's
 * thread; the readers are not shared between threads.
 */
fun readQr(luma: ByteArray, rowStride: Int, width: Int, height: Int): String? {
    val source = PlanarYUVLuminanceSource(luma, rowStride, height, 0, 0, width, height, false)
    val reader = reader.get()!!
    return try {
        reader.decode(BinaryBitmap(HybridBinarizer(source)), hints).text
    } catch (_: ReaderException) {
        null
    } finally {
        reader.reset()
    }
}
