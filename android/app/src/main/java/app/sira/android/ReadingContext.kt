package app.sira.android

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

@Composable
fun ReadingContext(reading: Reading, recent: Reading?, onChange: (Reading) -> Unit, enabled: Boolean = true) {
    val hasContext = reading.title.isNotBlank() || reading.chapter.isNotBlank() || reading.location.isNotBlank()
    var expanded by rememberSaveable { mutableStateOf(hasContext) }
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(
            onClick = { expanded = !expanded },
            modifier = Modifier.heightIn(min = 48.dp),
            contentPadding = PaddingValues(horizontal = 0.dp),
        ) {
            Text(
                when {
                    expanded -> "Hide reading context"
                    hasContext -> "Edit reading context"
                    else -> "Add reading context (optional)"
                },
            )
        }
        if (expanded) {
            if (!hasContext && recent != null) {
                val lastUsed = listOf(recent.title, recent.chapter, recent.location)
                    .filter { it.isNotBlank() }.joinToString(" · ")
                if (lastUsed.isNotEmpty()) {
                    Text(
                        "Last used: $lastUsed",
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        style = MaterialTheme.typography.bodyMedium,
                    )
                    TextButton(
                        onClick = { onChange(recent) },
                        enabled = enabled,
                        modifier = Modifier.heightIn(min = 48.dp),
                        contentPadding = PaddingValues(horizontal = 0.dp),
                    ) { Text("Use last reading context") }
                }
            }
            OutlinedTextField(
                value = reading.title,
                onValueChange = { onChange(reading.copy(title = it)) },
                modifier = Modifier.fillMaxWidth(),
                label = { Text("Book or article") },
                singleLine = true,
                readOnly = !enabled,
            )
            OutlinedTextField(
                value = reading.chapter,
                onValueChange = { onChange(reading.copy(chapter = it)) },
                modifier = Modifier.fillMaxWidth(),
                label = { Text("Chapter") },
                singleLine = true,
                readOnly = !enabled,
            )
            OutlinedTextField(
                value = reading.location,
                onValueChange = { onChange(reading.copy(location = it)) },
                modifier = Modifier.fillMaxWidth().padding(bottom = 4.dp),
                label = { Text("Page or location") },
                singleLine = true,
                readOnly = !enabled,
            )
        }
    }
}
