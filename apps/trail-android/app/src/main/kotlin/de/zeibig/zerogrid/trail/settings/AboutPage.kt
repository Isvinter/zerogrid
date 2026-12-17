package de.zeibig.zerogrid.trail.settings

import android.content.Context
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.sp
import de.zeibig.zerogrid.trail.TrialRow
import de.zeibig.zerogrid.trail.design.LocalZG
import de.zeibig.zerogrid.trail.design.ZG

/** "Version 0.1 (34)", from the package. */
fun appVersion(context: Context): String {
    val info = context.packageManager.getPackageInfo(context.packageName, 0)
    return "Version ${info.versionName ?: "–"} (${info.longVersionCode})"
}

/** What the page says of the map data: the lines of the active regions, else the source of all of them. */
fun mapDataLines(attribution: List<String>): List<String> =
    attribution.ifEmpty { listOf("© OpenStreetMap-Mitwirkende (ODbL)") }

/** "Über ZeroGrid": the version and where the map data come from. */
@Composable
fun AboutPage(attribution: List<String>, onTrial: () -> Unit) {
    val zg = LocalZG.current
    val context = LocalContext.current
    val version = remember { appVersion(context) }
    Column(Modifier.fillMaxWidth()) {
        Text(version, fontSize = 16.sp, modifier = Modifier.testTag("about-version"))
        SectionTitle("Kartendaten")
        for (line in mapDataLines(attribution)) {
            Text(line, color = zg.muted, fontSize = 14.sp, modifier = Modifier.padding(bottom = ZG.Space.s2))
        }
        // Trial page: remove after the trial on the S23
        TrialRow(onTrial)
    }
}
