package de.zeibig.zerogrid.trail.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.zeibig.zerogrid.trail.design.LocalZG
import de.zeibig.zerogrid.trail.design.SettingsRow
import de.zeibig.zerogrid.trail.design.ZG
import de.zeibig.zerogrid.trail.design.ZGButton
import de.zeibig.zerogrid.trail.map.MapBase
import de.zeibig.zerogrid.trail.map.MapController
import de.zeibig.zerogrid.trail.sheet.SettingsPage
import de.zeibig.zerogrid.trail.sheet.SheetModel

@Composable
fun SectionTitle(text: String) {
    Text(
        text,
        color = LocalZG.current.muted,
        fontSize = ZG.FontSize.body,
        fontWeight = FontWeight.SemiBold,
        modifier = Modifier.padding(top = ZG.Space.s3, bottom = ZG.Space.s1),
    )
}

/** "‹ Einstellungen" and the title of the page. */
@Composable
private fun PageHeader(title: String, onBack: () -> Unit) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(ZG.Space.s3)) {
        ZGButton(onClick = onBack, compact = true, modifier = Modifier.testTag("settings-back")) { Text("‹ Einstellungen") }
        Text(title, fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
    }
}

/**
 * The tab "Optionen": an overview of rows, each with what stands there now; a tap opens its
 * page, "‹ Einstellungen" leads back. The path lives in [SheetModel], so that a way from
 * elsewhere lands on its page.
 */
@Composable
fun SettingsTab(sheet: SheetModel, map: MapController, attribution: List<String>, sources: MapSources, onTrial: () -> Unit) {
    val path by sheet.settingsPath.collectAsState()
    val page = path.lastOrNull()
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(ZG.Space.s2)) {
        if (page == null) {
            Overview(sheet, map)
        } else {
            PageHeader(page.title) { sheet.back() }
            when (page) {
                SettingsPage.CONNECTIONS -> ConnectionsPage(sources)
                SettingsPage.MAP_LOOK -> MapLookPage(map)
                SettingsPage.ABOUT -> AboutPage(attribution, onTrial)
            }
        }
    }
}

@Composable
private fun Overview(sheet: SheetModel, map: MapController) {
    val base by map.base.collectAsState()
    val dark by map.dark.collectAsState()
    val context = LocalContext.current
    Text("Einstellungen", fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
    SettingsRow("Verbindungen", "", { sheet.push(SettingsPage.CONNECTIONS) }, Modifier.testTag("settings-connections"), icon = { Text("⇄") })
    SectionTitle("Diese App")
    SettingsRow(
        "Darstellung",
        "${if (base == MapBase.WINTER) "Winter" else "Sommer"} · ${if (dark) "Dunkel" else "Hell"}",
        { sheet.push(SettingsPage.MAP_LOOK) },
        Modifier.testTag("settings-mapLook"),
        icon = { Text("◐") },
    )
    androidx.compose.foundation.layout.Spacer(Modifier.padding(top = ZG.Space.s2))
    SettingsRow("Über ZeroGrid", appVersion(context), { sheet.push(SettingsPage.ABOUT) }, Modifier.testTag("settings-about"), icon = { Text("ⓘ") })
}
