package de.zeibig.zerogrid.trail.regions

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.zeibig.zerogrid.core.RegionSummary
import de.zeibig.zerogrid.trail.Format
import de.zeibig.zerogrid.trail.design.ExpandableRow
import de.zeibig.zerogrid.trail.design.LocalZG
import de.zeibig.zerogrid.trail.design.MarkLabel
import de.zeibig.zerogrid.trail.design.ZG
import de.zeibig.zerogrid.trail.design.ZGButton
import de.zeibig.zerogrid.trail.design.ZGButtonKind
import de.zeibig.zerogrid.trail.settings.SectionTitle
import de.zeibig.zerogrid.trail.sheet.SettingsPage
import de.zeibig.zerogrid.trail.sheet.SheetModel

/** Whether the question for the notifications was put already; Android stops asking after two refusals anyway. */
private fun notificationsAsked(context: Context) =
    context.getSharedPreferences("regions", Context.MODE_PRIVATE).getBoolean("notificationsAsked", false)

/**
 * "Karten": the regions on the phone (update, hide, delete) and those Base in the home network or
 * the server offers (load). Where they come from is set under Optionen → Verbindungen. What a
 * row shows and offers comes from [RegionRow].
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MapsTab(regions: RegionsController, sheet: SheetModel) {
    val zg = LocalZG.current
    val context = LocalContext.current
    val installed by regions.installed.collectAsState()
    val offered by regions.offered.collectAsState()
    val downloads by regions.downloads.collectAsState()
    val list by regions.list.collectAsState()
    val source by regions.source.collectAsState()
    val serverSource by regions.serverSource.collectAsState()
    val reading by regions.reading.collectAsState()
    val error by regions.error.collectAsState()
    // The row that is open, by the id of its region.
    var expanded by remember { mutableStateOf<String?>(null) }
    var deleting by remember { mutableStateOf<RegionSummary?>(null) }
    var pulled by remember { mutableStateOf(false) }
    // Only this and opening the tab read the catalogs.
    LaunchedEffect(Unit) { regions.refresh() }
    LaunchedEffect(reading) { if (!reading) pulled = false }
    // A region that went from both lists leaves no row open.
    LaunchedEffect(installed, offered) {
        val ids = installed.map { it.id } + offered.map { it.id }
        if (expanded != null && expanded !in ids) expanded = null
    }
    val notifications = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { }

    fun install(id: String) {
        expanded = null
        // Registered first: the service stops when nothing is loading.
        regions.install(id)
        DownloadService.start(context)
        // Loading goes on without the permission; the notification only shows the progress.
        if (context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED &&
            !notificationsAsked(context)
        ) {
            context.getSharedPreferences("regions", Context.MODE_PRIVATE).edit().putBoolean("notificationsAsked", true).apply()
            notifications.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
    }

    PullToRefreshBox(
        isRefreshing = pulled && reading,
        onRefresh = { pulled = true; regions.refresh() },
        modifier = Modifier.fillMaxSize().testTag("maps-tab"),
    ) {
        Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(ZG.Space.s2),
        ) {
            error?.let {
                Text(
                    it,
                    color = zg.danger,
                    fontSize = 14.sp,
                    modifier = Modifier.fillMaxWidth().clickable { regions.clearError() }.testTag("regions-error"),
                )
            }
            SectionTitle("Auf dem Handy")
            if (installed.isEmpty()) {
                Text("Noch keine Region geladen", color = zg.muted, fontSize = 14.sp, modifier = Modifier.testTag("regions-none"))
            }
            for (region in installed) {
                val view = RegionRow.installed(region.enabled, regions.updateAvailable(region.id), region.id in downloads)
                RegionRowItem(
                    id = region.id, name = region.name, facts = facts(region.bytes, region.version), view = view,
                    download = downloads[region.id], expanded = expanded == region.id,
                    onToggle = { expanded = if (expanded == region.id) null else region.id },
                    onAction = { action ->
                        when (action) {
                            RegionAction.UPDATE -> install(region.id)
                            RegionAction.HIDE, RegionAction.UNHIDE -> regions.setEnabled(region.id, action == RegionAction.UNHIDE)
                            RegionAction.DELETE -> deleting = region
                            else -> Unit
                        }
                    },
                    onCancel = { regions.cancel(region.id) },
                )
            }
            SectionTitle("Karte laden")
            if (source.isEmpty() && serverSource.isEmpty()) {
                NoConnection(sheet)
            } else if (reading) {
                LinearProgressIndicator(Modifier.fillMaxWidth().testTag("regions-reading"), color = zg.accent, trackColor = zg.line)
            }
            list?.catalogError?.let { Unreachable(it, reading, regions::refresh) { sheet.openSettings(SettingsPage.CONNECTIONS) } }
            list?.serverError?.let { ServerUnreachable(it, reading, regions::refresh) { sheet.openSettings(SettingsPage.CONNECTIONS) } }
            for (entry in offered) {
                RegionRowItem(
                    id = entry.id, name = entry.name, facts = facts(entry.size, entry.version),
                    view = RegionRow.offered(entry.id in downloads),
                    download = downloads[entry.id], expanded = expanded == entry.id,
                    onToggle = { expanded = if (expanded == entry.id) null else entry.id },
                    onAction = { if (it == RegionAction.LOAD) install(entry.id) },
                    onCancel = { regions.cancel(entry.id) },
                )
            }
        }
    }

    deleting?.let { region ->
        AlertDialog(
            onDismissRequest = { deleting = null },
            title = { Text("Region löschen?") },
            text = {
                Text(
                    "„${region.name}“ wird vom Handy entfernt (${Format.bytes(region.bytes)}). " +
                        "Vom Desktop oder vom Server lässt sie sich wieder laden.",
                )
            },
            confirmButton = {
                TextButton({ regions.delete(region.id); deleting = null }, Modifier.testTag("region-delete-confirm")) {
                    Text("Löschen", color = zg.danger)
                }
            },
            dismissButton = { TextButton({ deleting = null }, Modifier.testTag("region-delete-cancel")) { Text("Abbrechen") } },
        )
    }
}

/** "Größe · Stand" */
private fun facts(bytes: ULong, version: String) = "${Format.bytes(bytes)} · Stand ${Format.regionVersion(version)}"

/**
 * One region: a tap opens its actions; while it loads, the bar, the bytes and "Abbrechen" stand
 * in the row without opening it.
 */
@Composable
private fun RegionRowItem(
    id: String,
    name: String,
    facts: String,
    view: RegionRowView,
    download: Download?,
    expanded: Boolean,
    onToggle: () -> Unit,
    onAction: (RegionAction) -> Unit,
    onCancel: () -> Unit,
) {
    val zg = LocalZG.current
    Column(verticalArrangement = Arrangement.spacedBy(ZG.Space.s2)) {
        ExpandableRow(
            // A row without actions (while it loads) does not open, not even unseen.
            expanded = expanded && view.actions.isNotEmpty(),
            onToggle = { if (view.actions.isNotEmpty()) onToggle() },
            modifier = Modifier.testTag("region-row-$id"),
            actions = {
                for (action in view.actions) {
                    when (action) {
                        RegionAction.UPDATE -> ZGButton({ onAction(action) }, kind = ZGButtonKind.PRIMARY, compact = true, modifier = Modifier.testTag("region-update-$id")) { Text("Aktualisieren") }
                        RegionAction.LOAD -> ZGButton({ onAction(action) }, kind = ZGButtonKind.PRIMARY, compact = true, modifier = Modifier.testTag("region-load-$id")) { Text("Laden") }
                        RegionAction.HIDE, RegionAction.UNHIDE ->
                            ZGButton({ onAction(action) }, compact = true, modifier = Modifier.testTag("region-hide-$id")) {
                                Text(if (action == RegionAction.HIDE) "Ausblenden" else "Einblenden")
                            }
                        RegionAction.DELETE -> ZGButton({ onAction(action) }, kind = ZGButtonKind.DANGER, compact = true, modifier = Modifier.testTag("region-delete-$id")) { Text("Löschen") }
                        // Stands in the row itself, see below.
                        RegionAction.CANCEL -> Unit
                    }
                }
            },
        ) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(ZG.Space.s2)) {
                Column(Modifier.weight(1f)) {
                    Text(name)
                    Text(facts, color = zg.muted, fontSize = 13.sp)
                }
                view.mark?.let { MarkLabel(it.text) }
            }
        }
        if (view.inRow == RegionAction.CANCEL && download != null) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(ZG.Space.s3)) {
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    if (download.total > 0uL) {
                        LinearProgressIndicator(
                            progress = { download.done.toFloat() / download.total.toFloat() },
                            modifier = Modifier.fillMaxWidth().testTag("region-progress-$id"),
                            color = zg.accent,
                            trackColor = zg.line,
                        )
                        Text("${Format.bytes(download.done)} von ${Format.bytes(download.total)}", color = zg.muted, fontSize = 13.sp)
                    } else {
                        LinearProgressIndicator(Modifier.fillMaxWidth(), color = zg.accent, trackColor = zg.line)
                    }
                }
                ZGButton(onCancel, compact = true, modifier = Modifier.testTag("region-cancel-$id")) { Text("Abbrechen") }
            }
        }
    }
}

@Composable
private fun NoConnection(sheet: SheetModel) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(
            "Noch keine Verbindung. Einstellungen → Verbindungen.",
            color = LocalZG.current.muted,
            fontSize = 14.sp,
            modifier = Modifier.testTag("regions-no-connection"),
        )
        OpenConnections { sheet.openSettings(SettingsPage.CONNECTIONS) }
    }
}

@Composable
private fun OpenConnections(onClick: () -> Unit) {
    ZGButton(onClick, modifier = Modifier.testTag("open-connections")) { Text("Verbindungen öffnen") }
}

@Composable
private fun Unreachable(failure: String, reading: Boolean, retry: () -> Unit, openConnections: () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("Desktop nicht erreichbar: $failure", fontSize = 14.sp, modifier = Modifier.testTag("catalog-error"))
        Text(
            "Ist die Freigabe in Base eingeschaltet (Einstellungen → Verbindungen), und sind beide Geräte im selben WLAN?",
            color = LocalZG.current.muted,
            fontSize = 13.sp,
        )
        Row(horizontalArrangement = Arrangement.spacedBy(ZG.Space.s2)) {
            ZGButton(retry, enabled = !reading, modifier = Modifier.testTag("catalog-retry")) { Text("Erneut versuchen") }
            OpenConnections(openConnections)
        }
    }
}

@Composable
private fun ServerUnreachable(failure: String, reading: Boolean, retry: () -> Unit, openConnections: () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("Server nicht erreichbar.", fontSize = 14.sp, modifier = Modifier.testTag("server-error"))
        Text(failure, color = LocalZG.current.muted, fontSize = 13.sp)
        Row(horizontalArrangement = Arrangement.spacedBy(ZG.Space.s2)) {
            ZGButton(retry, enabled = !reading, modifier = Modifier.testTag("server-retry")) { Text("Erneut versuchen") }
            OpenConnections(openConnections)
        }
    }
}
