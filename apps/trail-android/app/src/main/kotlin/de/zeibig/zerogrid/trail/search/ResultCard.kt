package de.zeibig.zerogrid.trail.search

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.zeibig.zerogrid.core.SearchHit
import de.zeibig.zerogrid.trail.design.LocalZG
import de.zeibig.zerogrid.trail.design.MIN_TOUCH

/** The chosen hit: what it is and the way back to the list. Planning and sending come with their stage. */
@Composable
fun ResultCard(hit: SearchHit, onBack: () -> Unit, modifier: Modifier = Modifier) {
    val zg = LocalZG.current
    Column(modifier, verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(
            Modifier
                .defaultMinSize(minHeight = MIN_TOUCH)
                .clickable(role = Role.Button, onClick = onBack)
                .padding(end = 12.dp)
                .testTag("search-back"),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Text("‹", color = zg.accent, fontSize = 24.sp)
            Text("Zurück", color = zg.accent, fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
        }
        Text(
            SearchTexts.title(hit),
            color = zg.text,
            fontSize = 17.sp,
            fontWeight = FontWeight.SemiBold,
            modifier = Modifier.testTag("search-card-title"),
        )
        Text(SearchTexts.details(hit), color = zg.muted, fontSize = 13.sp, modifier = Modifier.testTag("search-card-details"))
    }
}
