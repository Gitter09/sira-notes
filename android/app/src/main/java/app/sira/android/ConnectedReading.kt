package app.sira.android

import android.content.Context
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.SheetValue
import androidx.compose.material3.rememberBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import uniffi.learning_bridge.BridgeException
import uniffi.learning_bridge.ReadingConnection
import uniffi.learning_bridge.ReadingConnectionKind
import uniffi.learning_bridge.ReadingConnections
import uniffi.learning_bridge.ReadingPage

@Composable
internal fun ReaderConnections(
    context: Context, peer: Peer, id: String, page: ReadingPage,
    onBack: () -> Unit, onOpen: (ReadingConnection) -> Unit,
) {
    var cursor by rememberSaveable { mutableStateOf<String?>(null) }
    var attempt by remember { mutableIntStateOf(0) }
    val result = key(cursor, attempt) {
        produceState<Result<ReadingConnections>?>(null, context, peer, id) {
            value = readerAttempt { LibraryMirror.connections(context, peer, id, cursor) }
        }.value
    }
    val connections = result?.getOrNull()
    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
        Surface(color = MaterialTheme.colorScheme.surfaceVariant) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                TextButton(onClick = onBack, modifier = Modifier.heightIn(min = 48.dp)) { Text("Back") }
                Text("Connections", Modifier.semantics { heading() }, style = MaterialTheme.typography.titleMedium)
            }
        }
        HorizontalDivider()
        LazyColumn(
            modifier = Modifier.widthIn(max = 640.dp).fillMaxWidth(),
            contentPadding = PaddingValues(16.dp),
        ) {
            item {
                Text(page.title, Modifier.semantics { heading() },
                    style = MaterialTheme.typography.headlineMedium, fontFamily = FontFamily.Serif)
                Text("Reading revision ${page.revision.takeLast(8)}", color = MaterialTheme.colorScheme.onSurfaceVariant,
                    style = MaterialTheme.typography.bodySmall)
            }
            when {
                result == null -> item { ConnectionStatus("Loading connections…") }
                connections == null -> item {
                    val stale = result.exceptionOrNull() is BridgeException.StaleCursor
                    ConnectionStatus(if (stale) "The offline library changed." else "Could not load offline connections.")
                    TextButton(onClick = { if (stale) cursor = null else attempt++ }) { Text(if (stale) "First page" else "Retry") }
                }
                else -> {
                    val groups = connections.rows.groupBy { it.kind }
                    for ((kind, label) in connectionHeadings) {
                        val rows = groups[kind] ?: continue
                        item {
                            Text(label, Modifier.padding(top = 20.dp, bottom = 4.dp).semantics { heading() },
                                style = MaterialTheme.typography.titleSmall)
                        }
                        items(rows) { link ->
                            HorizontalDivider()
                            Column(
                                Modifier.fillMaxWidth().heightIn(min = 48.dp)
                                    .clickable(role = Role.Button) { onOpen(link) }.padding(vertical = 8.dp),
                                verticalArrangement = Arrangement.Center,
                            ) {
                                Text(link.title, style = MaterialTheme.typography.bodyLarge)
                                val detail = if (link.revision == null) link.detail else "${link.detail} · Saved revision"
                                Text(detail, style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant)
                            }
                        }
                    }
                    if (connections.rows.isEmpty()) item { ConnectionStatus("No connections on this page.") }
                    if (connections.truncated) item { ConnectionStatus("Some connections are not shown.") }
                    if (cursor != null || connections.next != null) item {
                        Row {
                            if (cursor != null) TextButton(onClick = { cursor = null }) { Text("First page") }
                            connections.next?.let { next ->
                                TextButton(onClick = { cursor = next }) { Text("More connections") }
                            }
                        }
                    }
                }
            }
        }
    }
}

private val connectionHeadings = listOf(
    ReadingConnectionKind.EVIDENCE to "Original evidence",
    ReadingConnectionKind.BACKLINK to "Backlinks",
    ReadingConnectionKind.EXCHANGE to "Saved exchanges",
    ReadingConnectionKind.RELATED to "Related reading",
)

@Composable
private fun ConnectionStatus(message: String) {
    Text(message, Modifier.padding(top = 12.dp).semantics { liveRegion = LiveRegionMode.Polite })
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ThoughtSheet(
    context: Context, peer: Peer, id: String, page: ReadingPage, anchor: String, locator: String, quote: String,
    onDismiss: () -> Unit, onSaved: () -> Unit,
) {
    var observation by rememberSaveable { mutableStateOf("") }
    var saving by remember { mutableStateOf(false) }
    var failed by rememberSaveable { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val state = rememberBottomSheetState(SheetValue.Hidden, setOf(SheetValue.Hidden, SheetValue.Expanded)) { !saving }
    val corners = RoundedCornerShape(4.dp)
    ModalBottomSheet(onDismissRequest = { if (!saving) onDismiss() }, sheetState = state, shape = corners) {
        Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 16.dp, end = 16.dp, bottom = 16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text("Capture a thought", Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineSmall,
                fontFamily = FontFamily.Serif)
            if (quote.isNotBlank()) {
                Surface(shape = corners, color = MaterialTheme.colorScheme.surfaceVariant) {
                    Text(quote, Modifier.fillMaxWidth().padding(12.dp), fontFamily = FontFamily.Serif)
                }
            }
            Text(listOf(page.title, locator).filter { it.isNotBlank() }.joinToString(" · "),
                style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            OutlinedTextField(
                value = observation, onValueChange = { observation = it }, enabled = !saving,
                modifier = Modifier.fillMaxWidth(), label = { Text("My observation") }, minLines = 3, shape = corners,
            )
            Text("Destination · My Mac", style = MaterialTheme.typography.labelLarge)
            Text("Saved to Inbox on this phone first.", style = MaterialTheme.typography.bodySmall)
            if (failed) ConnectionStatus("Could not save this thought. Your observation is still here; try again.")
            Button(
                onClick = {
                    saving = true
                    failed = false
                    scope.launch {
                        val saved = readerAttempt { saveThought(context, peer, id, page.revision, anchor, locator, quote, observation) }
                        saving = false
                        if (saved.isSuccess) onSaved() else failed = true
                    }
                },
                enabled = observation.isNotBlank() && !saving,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp), shape = corners,
            ) { Text(if (saving) "Saving…" else "Save to Inbox") }
            TextButton(onClick = onDismiss, enabled = !saving, modifier = Modifier.align(Alignment.CenterHorizontally)) {
                Text("Back to reading")
            }
        }
    }
}
