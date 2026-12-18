package de.zeibig.zerogrid.trail.settings

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.sp
import de.zeibig.zerogrid.trail.design.LocalZG
import de.zeibig.zerogrid.trail.design.ZG
import de.zeibig.zerogrid.trail.design.ZGButton
import de.zeibig.zerogrid.trail.design.ZGButtonKind
import de.zeibig.zerogrid.trail.design.tileBackground

/** How a connection stands, for its card. */
enum class ConnectionState(val text: String) {
    CONNECTED("● verbunden"),
    NONE("○ nicht verbunden"),
    UNREACHABLE("○ gerade nicht erreichbar"),
    ;

    companion object {
        /** [address] is what is stored, [error] why the last reading of its catalog failed. */
        fun of(address: String, error: String?): ConnectionState = when {
            address.isEmpty() -> NONE
            error != null -> UNREACHABLE
            else -> CONNECTED
        }
    }
}

/**
 * "Verbindungen": the server for on the way, and Base at home, each with its address. The one
 * button on top scans the code Base shows; it sets the address that the code names. Trail does
 * not pair here: the key of a pairing code is never read.
 */
@Composable
fun ConnectionsPage(sources: MapSources) {
    val zg = LocalZG.current
    val source by sources.source.collectAsState()
    val serverSource by sources.serverSource.collectAsState()
    val sourceError by sources.sourceError.collectAsState()
    val serverError by sources.serverError.collectAsState()
    val error by sources.errors.collectAsState()
    val reading by sources.reading.collectAsState()
    var scanning by remember { mutableStateOf(false) }
    var typing by remember { mutableStateOf<Which?>(null) }
    // The state is as of the opening of the page.
    LaunchedEffect(Unit) { sources.refresh() }

    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(ZG.Space.s3)) {
        error?.let {
            Text(
                it,
                color = zg.danger,
                fontSize = 14.sp,
                modifier = Modifier.fillMaxWidth().clickable { sources.clearError() }.testTag("connections-error"),
            )
        }
        ZGButton(
            onClick = { scanning = true },
            kind = ZGButtonKind.PRIMARY,
            modifier = Modifier.fillMaxWidth().testTag("scan-open"),
        ) { Text("QR-Code in Base scannen") }
        Text(
            "In Base unter Einstellungen → Verbindungen „Gerät verbinden“ wählen.",
            color = zg.muted,
            fontSize = 13.sp,
        )
        ConnectionCard(
            title = "Server",
            text = "Bietet Karten zum Laden an, auch unterwegs.",
            state = ConnectionState.of(serverSource, serverError),
            address = serverSource,
            reading = reading,
            tag = "server",
        ) { typing = Which.SERVER }
        ConnectionCard(
            title = "Base zu Hause",
            text = "Im selben WLAN: lädt Karten direkt vom Rechner, ohne Server.",
            state = ConnectionState.of(source, sourceError),
            address = source,
            reading = reading,
            tag = "base",
        ) { typing = Which.BASE }
    }

    typing?.let { which ->
        AddressDialog(
            which,
            initial = if (which == Which.BASE) source else serverSource,
            onDone = { text ->
                if (which == Which.BASE) sources.setSource(text) else sources.setServerSource(text)
                typing = null
            },
            onCancel = { typing = null },
        )
    }
    if (scanning) {
        ScanPage(
            accept = sources::foundAddress,
            onFound = { found ->
                scanning = false
                when (found) {
                    is FoundAddress.Base -> sources.setSource(found.address)
                    is FoundAddress.Server -> sources.setServerSource(found.address)
                }
            },
            onClose = { scanning = false },
        )
    }
}

private enum class Which { SERVER, BASE }

@Composable
private fun ConnectionCard(
    title: String,
    text: String,
    state: ConnectionState,
    address: String,
    reading: Boolean,
    tag: String,
    onType: () -> Unit,
) {
    val zg = LocalZG.current
    Column(
        Modifier.fillMaxWidth().tileBackground(RoundedCornerShape(ZG.Radius.tile)).padding(ZG.Space.s3),
        verticalArrangement = Arrangement.spacedBy(ZG.Space.s2),
    ) {
        Text(title, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
        Text(text, color = zg.muted, fontSize = 13.sp)
        Text(
            state.text,
            color = if (state == ConnectionState.CONNECTED) zg.accent else zg.muted,
            fontSize = 14.sp,
            modifier = Modifier.testTag("$tag-state"),
        )
        if (address.isNotEmpty()) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                Text(
                    address,
                    fontFamily = FontFamily.Monospace,
                    fontSize = 14.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f).testTag("$tag-address"),
                )
                if (reading) Text("…", color = zg.muted)
            }
        }
        ZGButton(onClick = onType, modifier = Modifier.testTag("$tag-type")) {
            Text(if (address.isEmpty()) "Adresse eingeben" else "Adresse ändern")
        }
    }
}

@Composable
private fun AddressDialog(which: Which, initial: String, onDone: (String) -> Unit, onCancel: () -> Unit) {
    var text by remember { mutableStateOf(initial) }
    val base = which == Which.BASE
    AlertDialog(
        onDismissRequest = onCancel,
        title = { Text(if (base) "Adresse von Base" else "Adresse des Servers") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(ZG.Space.s2)) {
                Text(
                    if (base) "Nur für Karten. Sie steht in Base unter Einstellungen → Verbindungen."
                    else "Die Adresse des ZeroGrid-Servers, etwa im VPN. Leer lassen, um sie zu entfernen.",
                    fontSize = 14.sp,
                )
                OutlinedTextField(
                    value = text,
                    onValueChange = { text = it },
                    placeholder = { Text(if (base) "192.0.2.20:8765" else "10.8.0.1:8770") },
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(
                        keyboardType = KeyboardType.Uri,
                        capitalization = KeyboardCapitalization.None,
                        autoCorrectEnabled = false,
                    ),
                    modifier = Modifier.fillMaxWidth().testTag("address-field"),
                )
            }
        },
        confirmButton = { TextButton({ onDone(text) }, Modifier.testTag("address-accept")) { Text("Übernehmen") } },
        dismissButton = { TextButton(onCancel, Modifier.testTag("address-cancel")) { Text("Abbrechen") } },
    )
}
