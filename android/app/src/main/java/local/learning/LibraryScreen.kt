package local.learning

import android.content.Context
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import org.json.JSONObject

@Composable
internal fun LibraryScreen(onSettings: () -> Unit) {
    val context = LocalContext.current.applicationContext
    var attempt by remember { mutableIntStateOf(0) }
    var pairing by remember(context, attempt) { mutableStateOf<Result<Peer?>?>(null) }
    LaunchedEffect(context, attempt) {
        pairing = libraryAttempt { withContext(Dispatchers.IO) { PairDevice.load(context) } }
    }
    val state = pairing
    val peer = state?.getOrNull()
    when {
        state == null -> Column(Modifier.padding(20.dp)) { LibraryStatus("Opening offline library…") }
        state.isFailure -> Column(Modifier.padding(20.dp)) {
            LibraryStatus("Could not open pairing settings.")
            TextButton(onClick = { attempt++ }) { Text("Retry") }
        }
        peer == null -> Column(Modifier.padding(20.dp)) {
            LibraryStatus("Pair with your Mac in Settings to start using the offline library.")
            TextButton(onClick = onSettings) { Text("Open Settings") }
        }
        else -> key(peer.alias) { OfflineLibrary(context, peer) }
    }
}

@Composable
private fun OfflineLibrary(context: Context, peer: Peer) {
    var query by rememberSaveable { mutableStateOf("") }
    var selected by rememberSaveable { mutableStateOf<String?>(null) }
    val text = query.trim()
    val scroll = key(text) { rememberLazyListState() }
    var attempt by remember { mutableIntStateOf(0) }
    var page by remember(text, attempt) { mutableStateOf<Result<JSONObject>?>(null) }
    LaunchedEffect(context, peer.alias, text, attempt) {
        if (text.isNotEmpty()) delay(250)
        page = libraryAttempt {
            libraryQuery(context, peer, "search", JSONObject().put("inbox", false).put("limit", 40).apply {
                if (text.isNotEmpty()) put("text", text)
            }).also { it.getJSONArray("items") }
        }
    }
    val result = page?.getOrNull()
    val rows = remember(result) {
        result?.getJSONArray("items")?.let { array -> List(array.length()) { array.getJSONObject(it) } }.orEmpty()
    }
    Column(Modifier.fillMaxSize()) {
        OutlinedTextField(
            value = query,
            onValueChange = { value ->
                if (value.trim() != text) selected = null
                query = value
            },
            label = { Text("Search offline library") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 8.dp),
        )
        when {
            page == null -> Column(Modifier.padding(20.dp)) { LibraryStatus("Loading library…") }
            result == null -> Column(Modifier.padding(20.dp)) {
                LibraryStatus("Could not read the offline library.")
                TextButton(onClick = { attempt++ }) { Text("Retry") }
            }
            rows.isEmpty() -> Column(Modifier.padding(20.dp)) {
                LibraryStatus(if (text.isEmpty()) "Nothing saved in this offline library yet." else "No matches in the offline library.")
            }
            else -> LazyColumn(
                state = scroll,
                modifier = Modifier.fillMaxSize(),
                contentPadding = PaddingValues(horizontal = 20.dp, vertical = 8.dp),
            ) {
                items(rows, key = { it.getString("id") }) { row ->
                    val id = row.getString("id")
                    val expanded = selected == id
                    val kind = row.getString("kind").replaceFirstChar { it.uppercase() }
                    Column(
                        Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(
                            role = Role.Button,
                            onClickLabel = if (expanded) "Close preview" else "Read preview",
                        ) { selected = if (expanded) null else id }.padding(vertical = 12.dp),
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        Text(row.libraryText("title") ?: kind, style = MaterialTheme.typography.titleLarge, fontFamily = FontFamily.Serif)
                        if (!expanded) row.libraryText("snippet")?.let {
                            Text(it, maxLines = 2, overflow = TextOverflow.Ellipsis, fontFamily = FontFamily.Serif)
                        }
                    }
                    if (expanded) LibraryPreview(context, peer, id, row.getString("revision_id"), row.getString("kind"))
                    HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                }
                if (result.optBoolean("truncated")) item {
                    Text("Showing the first 40 results. Narrow your search to find more.", Modifier.padding(vertical = 12.dp))
                }
            }
        }
    }
}

@Composable
private fun LibraryPreview(context: Context, peer: Peer, id: String, revision: String, kind: String) {
    var attempt by remember(id, revision) { mutableIntStateOf(0) }
    var detail by remember(id, revision, attempt) { mutableStateOf<Result<JSONObject>?>(null) }
    LaunchedEffect(context, peer.alias, id, revision, attempt) {
        detail = libraryAttempt {
            val arguments = JSONObject().put("id", id).put("revision_id", revision)
                .put("limit", if (kind == "note" || kind == "conversation") 20 else 100)
            libraryQuery(context, peer, "read", arguments)
        }
    }
    val result = detail?.getOrNull()
    Column(Modifier.fillMaxWidth().padding(bottom = 16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        when {
            detail == null -> LibraryStatus("Loading preview…")
            result == null -> {
                LibraryStatus("Could not read this preview.")
                TextButton(onClick = { attempt++ }) { Text("Retry preview") }
            }
            else -> {
                val passages = remember(result) {
                    buildList {
                        val blocks = result.optJSONArray("blocks") ?: result.optJSONArray("messages")
                        if (blocks != null) for (index in 0 until blocks.length()) {
                            blocks.getJSONObject(index).libraryText("content")?.let { add(it) }
                        }
                        if (isEmpty()) result.libraryText("content")?.let { add(it) }
                    }
                }
                if (passages.isEmpty()) LibraryStatus("No text preview available offline.")
                passages.forEach { Text(it, style = MaterialTheme.typography.bodyLarge, fontFamily = FontFamily.Serif) }
                if (!result.isNull("next_offset")) Text("More text exists beyond this preview.")
            }
        }
    }
}

@Composable
private fun LibraryStatus(message: String) {
    Text(message, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, style = MaterialTheme.typography.bodyLarge)
}

private fun JSONObject.libraryText(field: String): String? =
    if (isNull(field)) null else getString(field).takeIf { it.isNotBlank() }

private suspend fun libraryQuery(context: Context, peer: Peer, operation: String, arguments: JSONObject): JSONObject =
    withContext(Dispatchers.IO) {
        check(PairDevice.load(context)?.alias == peer.alias)
        val request = JSONObject().put("operation", operation).put("arguments", arguments)
        val reply = JSONObject(LibraryMirror.query(context, request.toString()))
        check(PairDevice.load(context)?.alias == peer.alias && reply.getString("library_id") == peer.libraryId)
        reply.getJSONObject("result")
    }

private inline fun <T> libraryAttempt(block: () -> T): Result<T> = try {
    Result.success(block())
} catch (error: CancellationException) {
    throw error
} catch (error: Exception) {
    Result.failure(error)
}
